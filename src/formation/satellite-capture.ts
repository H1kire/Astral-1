/**
 * PSFE — Stage 8B: dissipative gravitational capture of a passing body.
 * Capture is only accepted when explicit energy loss makes the orbit bound.
 */
import { DISK_G } from "./disk-model";

export interface SatelliteCaptureInput {
  id: string;
  parentMassKg: number;
  parentRadiusM: number;
  parentSemiMajorAxisM: number;
  stellarMassKg: number;
  satelliteBulkDensityKgM3: number;
  incomingMassKg: number;
  incomingPericenterM: number;
  hyperbolicExcessSpeedMPerSecond: number;
  dissipatedEnergyJ: number;
}
export type SatelliteCaptureFailure =
  | "insufficient-energy-loss"
  | "parent-impact"
  | "inside-roche-limit"
  | "outside-stable-region";
export interface CapturedSatellite {
  id: string;
  massKg: number;
  physicalRadiusM: number;
  semiMajorAxisM: number;
  eccentricity: number;
  pericenterM: number;
  apocenterM: number;
  orbitalPeriodSeconds: number;
  specificOrbitalEnergyJPerKg: number;
  specificAngularMomentumM2PerSecond: number;
  origin: "gravitational-capture";
}
export interface SatelliteCaptureSnapshot {
  id: string;
  captured: boolean;
  failureReason: SatelliteCaptureFailure | null;
  hillRadiusM: number;
  stableOuterRadiusM: number;
  fluidRocheLimitM: number;
  initialSpecificOrbitalEnergyJPerKg: number;
  finalSpecificOrbitalEnergyJPerKg: number;
  minimumDissipationForCaptureJ: number;
  satellite: CapturedSatellite | null;
  caveats: readonly string[];
}

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be finite and positive.`);
}
function nonNegative(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0) throw new RangeError(`${name} must be finite and non-negative.`);
}

/**
 * Applies an explicit dissipated-energy budget to an incoming hyperbolic orbit.
 * Specific angular momentum is conserved during the capture impulse. The
 * resulting Kepler orbit must fit outside the parent/Roche limits and inside
 * the first-order prograde Hill stability boundary.
 */
export function captureSatelliteWithDissipation(
  input: SatelliteCaptureInput
): SatelliteCaptureSnapshot {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  positive(input.parentMassKg, "parentMassKg");
  positive(input.parentRadiusM, "parentRadiusM");
  positive(input.parentSemiMajorAxisM, "parentSemiMajorAxisM");
  positive(input.stellarMassKg, "stellarMassKg");
  positive(input.satelliteBulkDensityKgM3, "satelliteBulkDensityKgM3");
  positive(input.incomingMassKg, "incomingMassKg");
  positive(input.incomingPericenterM, "incomingPericenterM");
  nonNegative(input.hyperbolicExcessSpeedMPerSecond, "hyperbolicExcessSpeedMPerSecond");
  nonNegative(input.dissipatedEnergyJ, "dissipatedEnergyJ");

  const mu = DISK_G * input.parentMassKg;
  const hillRadiusM = input.parentSemiMajorAxisM *
    Math.cbrt(input.parentMassKg / (3 * input.stellarMassKg));
  const stableOuterRadiusM = 0.4 * hillRadiusM;
  const parentDensityKgM3 = input.parentMassKg /
    ((4 / 3) * Math.PI * input.parentRadiusM ** 3);
  const fluidRocheLimitM = 2.44 * input.parentRadiusM *
    Math.cbrt(parentDensityKgM3 / input.satelliteBulkDensityKgM3);
  const initialSpecificOrbitalEnergyJPerKg =
    0.5 * input.hyperbolicExcessSpeedMPerSecond ** 2;
  const minimumDissipationForCaptureJ =
    input.incomingMassKg * initialSpecificOrbitalEnergyJPerKg;
  const pericenterSpeedMPerSecond = Math.sqrt(
    input.hyperbolicExcessSpeedMPerSecond ** 2 +
      2 * mu / input.incomingPericenterM
  );
  const specificAngularMomentumM2PerSecond =
    input.incomingPericenterM * pericenterSpeedMPerSecond;
  const finalSpecificOrbitalEnergyJPerKg =
    initialSpecificOrbitalEnergyJPerKg -
      input.dissipatedEnergyJ / input.incomingMassKg;

  let failureReason: SatelliteCaptureFailure | null = null;
  let satellite: CapturedSatellite | null = null;
  if (input.incomingPericenterM <= input.parentRadiusM) {
    failureReason = "parent-impact";
  } else if (finalSpecificOrbitalEnergyJPerKg >= 0) {
    failureReason = "insufficient-energy-loss";
  } else {
    const minimumKeplerEnergy = -(mu * mu) /
      (2 * specificAngularMomentumM2PerSecond ** 2);
    if (finalSpecificOrbitalEnergyJPerKg < minimumKeplerEnergy) {
      throw new RangeError("dissipatedEnergyJ exceeds the fixed-angular-momentum circularization limit.");
    }
    const semiMajorAxisM = -mu / (2 * finalSpecificOrbitalEnergyJPerKg);
    const eccentricitySquared = Math.max(0, 1 +
      2 * finalSpecificOrbitalEnergyJPerKg *
      specificAngularMomentumM2PerSecond ** 2 / (mu * mu));
    const eccentricity = Math.sqrt(eccentricitySquared);
    const pericenterM = semiMajorAxisM * (1 - eccentricity);
    const apocenterM = semiMajorAxisM * (1 + eccentricity);
    if (pericenterM <= fluidRocheLimitM) {
      failureReason = "inside-roche-limit";
    } else if (apocenterM >= stableOuterRadiusM) {
      failureReason = "outside-stable-region";
    } else {
      const physicalRadiusM = Math.cbrt(
        3 * input.incomingMassKg /
          (4 * Math.PI * input.satelliteBulkDensityKgM3)
      );
      satellite = Object.freeze({
        id: `${input.id}-captured-moon`,
        massKg: input.incomingMassKg,
        physicalRadiusM,
        semiMajorAxisM,
        eccentricity,
        pericenterM,
        apocenterM,
        orbitalPeriodSeconds: 2 * Math.PI * Math.sqrt(semiMajorAxisM ** 3 / mu),
        specificOrbitalEnergyJPerKg: finalSpecificOrbitalEnergyJPerKg,
        specificAngularMomentumM2PerSecond,
        origin: "gravitational-capture" as const
      });
    }
  }

  return Object.freeze({
    id: input.id,
    captured: satellite !== null,
    failureReason,
    hillRadiusM,
    stableOuterRadiusM,
    fluidRocheLimitM,
    initialSpecificOrbitalEnergyJPerKg,
    finalSpecificOrbitalEnergyJPerKg,
    minimumDissipationForCaptureJ,
    satellite,
    caveats: Object.freeze([
      "This is a two-body impulsive energy-loss model; the dissipative mechanism (gas drag, tides or a third-body interaction) is supplied as an explicit energy budget and is not simulated.",
      "Specific angular momentum is held fixed during energy loss. The model does not resolve capture trajectories, temporary three-body capture or subsequent resonant interactions.",
      "The fluid Roche limit and 0.4-Hill prograde stability boundary are first-order criteria; eccentric parent orbits, inclination, oblateness and stellar perturbations are omitted.",
      "Capture is rejected if the post-dissipation orbit intersects the parent, crosses the Roche limit or extends beyond the stable satellite region."
    ])
  });
}
