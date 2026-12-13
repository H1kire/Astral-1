/**
 * PSFE — Stage 8C: parent-satellite tidal orbital evolution.
 * Constant-Q equilibrium tide raised on the parent; circular satellite orbit.
 * Deterministic, SI-based and bounded.
 */
import { DISK_G } from "./disk-model";

export interface SatelliteTidalEvolutionInput {
  id: string;
  parentMassKg: number;
  parentRadiusM: number;
  parentSemiMajorAxisM: number;
  stellarMassKg: number;
  parentSpinAngularVelocityRadPerSecond: number;
  parentMomentOfInertiaFactor?: number;
  satelliteMassKg: number;
  satelliteRadiusM: number;
  satelliteSemiMajorAxisM: number;
  satelliteBulkDensityKgM3: number;
  loveNumberK2: number;
  tidalQualityFactorQ: number;
  evolutionDurationSeconds: number;
  integrationSteps?: number;
}

export interface SatelliteTidalHistoryFrame {
  elapsedTimeSeconds: number;
  semiMajorAxisM: number;
  parentSpinAngularVelocityRadPerSecond: number;
  meanMotionRadPerSecond: number;
  tidalTorqueNm: number;
  orbitalAngularMomentumKgM2PerSecond: number;
  parentSpinAngularMomentumKgM2PerSecond: number;
  totalAngularMomentumKgM2PerSecond: number;
  totalMechanicalEnergyJ: number;
}
export type TidalEvolutionTerminalEvent =
  | "synchronized"
  | "roche-limit"
  | "hill-stability-limit"
  | "completed";
export interface SatelliteTidalEvolutionSnapshot {
  id: string;
  initialSemiMajorAxisM: number;
  finalSemiMajorAxisM: number;
  initialParentSpinAngularVelocityRadPerSecond: number;
  finalParentSpinAngularVelocityRadPerSecond: number;
  initialOrbitalAngularMomentumKgM2PerSecond: number;
  finalOrbitalAngularMomentumKgM2PerSecond: number;
  initialTotalAngularMomentumKgM2PerSecond: number;
  finalTotalAngularMomentumKgM2PerSecond: number;
  angularMomentumConservationErrorKgM2PerSecond: number;
  initialMechanicalEnergyJ: number;
  finalMechanicalEnergyJ: number;
  dissipatedMechanicalEnergyJ: number;
  fluidRocheLimitM: number;
  stableOuterRadiusM: number;
  finalOrbitalPeriodSeconds: number;
  terminalEvent: TidalEvolutionTerminalEvent;
  integrationStepCount: number;
  history: readonly SatelliteTidalHistoryFrame[];
  caveats: readonly string[];
}

const DEFAULTS = {
  parentMomentOfInertiaFactor: 0.25,
  integrationSteps: 512
} as const;

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${name} must be finite and positive.`);
  }
}
function nonNegative(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0) {
    throw new RangeError(`${name} must be finite and non-negative.`);
  }
}
function fraction(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0 || value > 0.5) {
    throw new RangeError(`${name} must be greater than 0 and no more than 0.5.`);
  }
}

function orbitalAngularMomentum(
  satelliteMassKg: number,
  parentMassKg: number,
  semiMajorAxisM: number
): number {
  return satelliteMassKg * Math.sqrt(DISK_G * parentMassKg * semiMajorAxisM);
}
function meanMotion(parentMassKg: number, semiMajorAxisM: number): number {
  return Math.sqrt(DISK_G * parentMassKg / semiMajorAxisM ** 3);
}
function orbitalEnergy(
  satelliteMassKg: number,
  parentMassKg: number,
  semiMajorAxisM: number
): number {
  return -DISK_G * parentMassKg * satelliteMassKg / (2 * semiMajorAxisM);
}
function totalMechanicalEnergy(
  satelliteMassKg: number,
  parentMassKg: number,
  semiMajorAxisM: number,
  momentOfInertiaKgM2: number,
  spinRadPerSecond: number
): number {
  return orbitalEnergy(satelliteMassKg, parentMassKg, semiMajorAxisM) +
    0.5 * momentOfInertiaKgM2 * spinRadPerSecond ** 2;
}
function solveSynchronizingTorqueStep(
  requestedDeltaAngularMomentum: number,
  orbitalAngularMomentumInitial: number,
  spinAngularMomentumInitial: number,
  satelliteMassKg: number,
  parentMassKg: number,
  momentOfInertiaKgM2: number
): number {
  const sign = Math.sign(requestedDeltaAngularMomentum);
  let low = 0;
  let high = Math.abs(requestedDeltaAngularMomentum);
  const differenceAt = (magnitude: number): number => {
    const delta = sign * magnitude;
    const nextOrbitalL = orbitalAngularMomentumInitial + delta;
    const nextSpin = (spinAngularMomentumInitial - delta) / momentOfInertiaKgM2;
    const nextAxis = (nextOrbitalL / satelliteMassKg) ** 2 /
      (DISK_G * parentMassKg);
    return nextSpin - meanMotion(parentMassKg, nextAxis);
  };
  for (let iteration = 0; iteration < 64; iteration += 1) {
    const middle = 0.5 * (low + high);
    const difference = differenceAt(middle);
    if (Math.sign(difference) === sign) low = middle;
    else high = middle;
  }
  return sign * 0.5 * (low + high);
}

/**
 * Evolves the satellite orbit and parent spin by equal-and-opposite tidal
 * angular-momentum transfer. The integration stops at synchronization or
 * the Roche/Hill boundaries; angular momentum is conserved by construction.
 */
export function evolveSatelliteTides(
  input: SatelliteTidalEvolutionInput
): SatelliteTidalEvolutionSnapshot {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  positive(input.parentMassKg, "parentMassKg");
  positive(input.parentRadiusM, "parentRadiusM");
  positive(input.parentSemiMajorAxisM, "parentSemiMajorAxisM");
  positive(input.stellarMassKg, "stellarMassKg");
  nonNegative(input.parentSpinAngularVelocityRadPerSecond, "parentSpinAngularVelocityRadPerSecond");
  positive(input.satelliteMassKg, "satelliteMassKg");
  positive(input.satelliteRadiusM, "satelliteRadiusM");
  positive(input.satelliteSemiMajorAxisM, "satelliteSemiMajorAxisM");
  positive(input.satelliteBulkDensityKgM3, "satelliteBulkDensityKgM3");
  positive(input.loveNumberK2, "loveNumberK2");
  positive(input.tidalQualityFactorQ, "tidalQualityFactorQ");
  positive(input.evolutionDurationSeconds, "evolutionDurationSeconds");

  const settings = {
    parentMomentOfInertiaFactor:
      input.parentMomentOfInertiaFactor ?? DEFAULTS.parentMomentOfInertiaFactor,
    integrationSteps: input.integrationSteps ?? DEFAULTS.integrationSteps
  };
  fraction(settings.parentMomentOfInertiaFactor, "parentMomentOfInertiaFactor");
  if (input.loveNumberK2 > 1.5) throw new RangeError("loveNumberK2 must not exceed 1.5.");
  if (!Number.isInteger(settings.integrationSteps) || settings.integrationSteps < 32 ||
      settings.integrationSteps > 4096) {
    throw new RangeError("integrationSteps must be an integer from 32 to 4096.");
  }

  const parentDensityKgM3 = input.parentMassKg /
    ((4 / 3) * Math.PI * input.parentRadiusM ** 3);
  const fluidRocheLimitM = 2.44 * input.parentRadiusM *
    Math.cbrt(parentDensityKgM3 / input.satelliteBulkDensityKgM3);
  const hillRadiusM = input.parentSemiMajorAxisM *
    Math.cbrt(input.parentMassKg / (3 * input.stellarMassKg));
  const stableOuterRadiusM = 0.4 * hillRadiusM;
  if (input.satelliteSemiMajorAxisM <= fluidRocheLimitM) {
    throw new RangeError("satelliteSemiMajorAxisM must lie outside the fluid Roche limit.");
  }
  if (input.satelliteSemiMajorAxisM >= stableOuterRadiusM) {
    throw new RangeError("satelliteSemiMajorAxisM must lie inside the stable Hill region.");
  }

  const momentOfInertiaKgM2 = settings.parentMomentOfInertiaFactor *
    input.parentMassKg * input.parentRadiusM ** 2;
  const mu = DISK_G * input.parentMassKg;
  let semiMajorAxisM = input.satelliteSemiMajorAxisM;
  let spinRadPerSecond = input.parentSpinAngularVelocityRadPerSecond;
  let orbitalL = orbitalAngularMomentum(input.satelliteMassKg, input.parentMassKg, semiMajorAxisM);
  let spinL = momentOfInertiaKgM2 * spinRadPerSecond;
  const initialOrbitalL = orbitalL;
  const initialTotalL = orbitalL + spinL;
  const initialEnergy = totalMechanicalEnergy(
    input.satelliteMassKg, input.parentMassKg, semiMajorAxisM,
    momentOfInertiaKgM2, spinRadPerSecond
  );
  const dt = input.evolutionDurationSeconds / settings.integrationSteps;
  let terminalEvent: TidalEvolutionTerminalEvent = "completed";
  let completedSteps = 0;
  const history: SatelliteTidalHistoryFrame[] = [];

  const record = (elapsed: number, torque: number): void => {
    history.push(Object.freeze({
      elapsedTimeSeconds: elapsed,
      semiMajorAxisM,
      parentSpinAngularVelocityRadPerSecond: spinRadPerSecond,
      meanMotionRadPerSecond: meanMotion(input.parentMassKg, semiMajorAxisM),
      tidalTorqueNm: torque,
      orbitalAngularMomentumKgM2PerSecond: orbitalL,
      parentSpinAngularMomentumKgM2PerSecond: spinL,
      totalAngularMomentumKgM2PerSecond: orbitalL + spinL,
      totalMechanicalEnergyJ: totalMechanicalEnergy(
        input.satelliteMassKg, input.parentMassKg, semiMajorAxisM,
        momentOfInertiaKgM2, spinRadPerSecond
      )
    }));
  };
  record(0, 0);

  for (let step = 0; step < settings.integrationSteps; step += 1) {
    const n = meanMotion(input.parentMassKg, semiMajorAxisM);
    const spinDifference = spinRadPerSecond - n;
    if (Math.abs(spinDifference) <= Math.max(n, spinRadPerSecond, 1e-30) * 1e-12) {
      terminalEvent = "synchronized";
      break;
    }
    const torqueMagnitude = 1.5 * input.loveNumberK2 / input.tidalQualityFactorQ *
      DISK_G * input.satelliteMassKg ** 2 * input.parentRadiusM ** 5 /
      semiMajorAxisM ** 6;
    const torque = Math.sign(spinDifference) * torqueMagnitude;
    let deltaL = torque * dt;
    const requestedOrbitalL = orbitalL + deltaL;
    const requestedAxis = requestedOrbitalL > 0
      ? (requestedOrbitalL / input.satelliteMassKg) ** 2 / mu
      : 0;
    let hitBoundary = false;
    const nextSpin = (spinL - deltaL) / momentOfInertiaKgM2;
    const nextDifference = requestedOrbitalL > 0
      ? nextSpin - meanMotion(input.parentMassKg, requestedAxis)
      : -Math.sign(spinDifference) * Number.POSITIVE_INFINITY;
    if (Math.sign(nextDifference) !== Math.sign(spinDifference)) {
      deltaL = solveSynchronizingTorqueStep(
        deltaL, orbitalL, spinL, input.satelliteMassKg,
        input.parentMassKg, momentOfInertiaKgM2
      );
      terminalEvent = "synchronized";
    } else if (requestedOrbitalL <= 0 || requestedAxis <= fluidRocheLimitM) {
      deltaL = orbitalAngularMomentum(
        input.satelliteMassKg, input.parentMassKg, fluidRocheLimitM
      ) - orbitalL;
      terminalEvent = "roche-limit";
      hitBoundary = true;
    } else if (requestedAxis >= stableOuterRadiusM) {
      deltaL = orbitalAngularMomentum(
        input.satelliteMassKg, input.parentMassKg, stableOuterRadiusM
      ) - orbitalL;
      terminalEvent = "hill-stability-limit";
      hitBoundary = true;
    }

    orbitalL += deltaL;
    spinL -= deltaL;
    semiMajorAxisM = (orbitalL / input.satelliteMassKg) ** 2 / mu;
    spinRadPerSecond = spinL / momentOfInertiaKgM2;
    completedSteps += 1;
    record((step + 1) * dt, deltaL / dt);
    if (hitBoundary || terminalEvent === "synchronized") break;
  }

  const finalEnergy = totalMechanicalEnergy(
    input.satelliteMassKg, input.parentMassKg, semiMajorAxisM,
    momentOfInertiaKgM2, spinRadPerSecond
  );
  const finalOrbitalL = orbitalL;
  const finalTotalL = orbitalL + spinL;
  const finalMeanMotion = meanMotion(input.parentMassKg, semiMajorAxisM);

  return Object.freeze({
    id: input.id,
    initialSemiMajorAxisM: input.satelliteSemiMajorAxisM,
    finalSemiMajorAxisM: semiMajorAxisM,
    initialParentSpinAngularVelocityRadPerSecond: input.parentSpinAngularVelocityRadPerSecond,
    finalParentSpinAngularVelocityRadPerSecond: spinRadPerSecond,
    initialOrbitalAngularMomentumKgM2PerSecond: initialOrbitalL,
    finalOrbitalAngularMomentumKgM2PerSecond: finalOrbitalL,
    initialTotalAngularMomentumKgM2PerSecond: initialTotalL,
    finalTotalAngularMomentumKgM2PerSecond: finalTotalL,
    angularMomentumConservationErrorKgM2PerSecond: finalTotalL - initialTotalL,
    initialMechanicalEnergyJ: initialEnergy,
    finalMechanicalEnergyJ: finalEnergy,
    dissipatedMechanicalEnergyJ: initialEnergy - finalEnergy,
    fluidRocheLimitM,
    stableOuterRadiusM,
    finalOrbitalPeriodSeconds: 2 * Math.PI / finalMeanMotion,
    terminalEvent,
    integrationStepCount: completedSteps,
    history: Object.freeze(history),
    caveats: Object.freeze([
      "Only the tide raised on the parent is modeled, using a constant-Q equilibrium-tide torque; tides raised inside the satellite are omitted.",
      "The satellite orbit is assumed circular and coplanar. Eccentricity damping, obliquity tides, spin-axis precession and resonant multi-moon interactions are not solved.",
      "The parent moment of inertia is represented by a supplied dimensionless factor; its internal structure and time-dependent radius are not evolved.",
      "The stellar Hill boundary and fluid Roche limit are first-order circular-orbit limits. Stellar perturbations are not integrated in this secular module.",
      "The model conserves parent-spin plus satellite-orbit angular momentum, while mechanical energy is dissipated. It does not include stellar tides or external torques."
    ])
  });
}
