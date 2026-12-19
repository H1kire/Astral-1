/**
 * PSFE — Stage 6A: gas-driven orbital migration and first-order resonance capture.
 * Deterministic, renderer-independent and SI-based.
 *
 * This is a secular orbital-element model, not a close-encounter N-body solver.
 */
import { DISK_G, ProtoplanetaryDisk } from "./disk-model";
import type { EmbryoBody } from "./embryo-collisions";

export type MigrationRegime = "type-I" | "type-II";

export interface MigrationTrap {
  radiusM: number;
  widthM: number;
  /** Dimensionless restoring-torque strength of a pressure maximum. */
  strength: number;
}

export interface MigrationOptions {
  migrationTraps?: readonly MigrationTrap[];
  maximumTimeStepSeconds?: number;
  maximumSubsteps?: number;
  gasDepletionTimescaleSeconds?: number;
  initialGasFraction?: number;
  gapOpeningThreshold?: number;
  resonanceCaptureWindow?: number;
  enableResonanceCapture?: boolean;
  gasFractionAtRadius?: (radiusM: number) => number;
  /** Dimensionless restoring strength of the magnetospheric inner-edge pressure maximum. */
  innerEdgeTrapStrength?: number;
  initialResonances?: readonly ActiveMigrationResonance[];
  timeOffsetSeconds?: number;
}

export interface MigratingBody extends EmbryoBody {
  migrationRegime: MigrationRegime;
  migrationTimescaleSeconds: number;
  migrationRateMPerSecond: number;
  gapOpeningParameter: number;
}

export interface ActiveMigrationResonance {
  innerBodyId: string;
  outerBodyId: string;
  periodRatio: number;
}

export interface ResonanceCapture {
  innerBodyId: string;
  outerBodyId: string;
  periodRatio: number;
  resonance: string;
  capturedAtSeconds: number;
}

export interface OrbitalEncounterCandidate {
  innerBodyId: string;
  outerBodyId: string;
  mutualHillSeparation: number;
  radialOrbitsOverlap: boolean;
}

export interface MigrationFrame {
  elapsedTimeSeconds: number;
  semiMajorAxesM: readonly number[];
  gasFraction: number;
}

export interface MigrationSnapshot {
  elapsedTimeSeconds: number;
  bodies: readonly MigratingBody[];
  history: readonly MigrationFrame[];
  resonanceCaptures: readonly ResonanceCapture[];
  activeResonances: readonly ActiveMigrationResonance[];
  encounterCandidates: readonly OrbitalEncounterCandidate[];
  initialOrbitalAngularMomentumKgM2PerSecond: number;
  finalOrbitalAngularMomentumKgM2PerSecond: number;
  resonanceProjectionAngularMomentumErrorKgM2PerSecond: number;
  substepCount: number;
  gasFractionRemaining: number;
}

const DEFAULTS = {
  maximumTimeStepSeconds: 1e10,
  maximumSubsteps: 20_000,
  initialGasFraction: 1,
  gapOpeningThreshold: 1,
  resonanceCaptureWindow: 0.02,
  enableResonanceCapture: true
} as const;
const FIRST_ORDER_RESONANCES = [
  { ratio: 2, label: "2:1" },
  { ratio: 1.5, label: "3:2" },
  { ratio: 4 / 3, label: "4:3" },
  { ratio: 1.25, label: "5:4" }
] as const;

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
function freezeNumbers(values: readonly number[]): readonly number[] {
  return Object.freeze([...values]);
}
function totalAngularMomentum(bodies: readonly EmbryoBody[], stellarMassKg: number): number {
  return bodies.reduce((sum, body) =>
    sum + body.massKg * Math.sqrt(DISK_G * stellarMassKg * body.semiMajorAxisM) *
      Math.sqrt(1 - body.eccentricity ** 2) * Math.cos(body.inclinationRad), 0);
}
function periodRatio(innerA: number, outerA: number): number {
  return Math.pow(outerA / innerA, 1.5);
}
function resonanceLabel(ratio: number): string {
  return FIRST_ORDER_RESONANCES.find(item => Math.abs(item.ratio - ratio) < 1e-8)?.label ?? "unknown";
}

/** Computes the dimensionless gap-opening parameter using the Crida criterion. */
export function calculateGapOpeningParameter(
  bodyMassKg: number,
  stellarMassKg: number,
  semiMajorAxisM: number,
  disk: ProtoplanetaryDisk
): number {
  positive(bodyMassKg, "bodyMassKg");
  positive(stellarMassKg, "stellarMassKg");
  positive(semiMajorAxisM, "semiMajorAxisM");
  const state = disk.stateAt(semiMajorAxisM);
  const hillRadius = semiMajorAxisM * Math.cbrt(bodyMassKg / (3 * stellarMassKg));
  const aspectRatio = state.gasScaleHeightM / semiMajorAxisM;
  const viscosityAlpha = disk.input.alphaViscosity;
  const massRatio = bodyMassKg / stellarMassKg;
  return 0.75 * state.gasScaleHeightM / hillRadius +
    50 * viscosityAlpha * aspectRatio * aspectRatio / massRatio;
}

function migrationTimescale(radiusM: number, rateMPerSecond: number, fallback: number): number {
  return Math.abs(rateMPerSecond) > 0 ? radiusM / Math.abs(rateMPerSecond) : fallback;
}

/**
 * Reduced-order inner-cavity trap. The disk's inner radius is its gas
 * truncation edge, not the stellar photosphere. A pressure maximum forms just
 * outside that edge; its width is tied to the local gas scale height.
 *
 * The restoring strength is an effective 1-D torque parameter, not a
 * substitute for a resolved magnetospheric MHD calculation.
 */
function deriveInnerEdgeTrap(
  disk: ProtoplanetaryDisk,
  strength: number
): MigrationTrap {
  const edgeRadius = disk.input.innerRadiusM;
  const scaleHeight = disk.stateAt(edgeRadius).gasScaleHeightM;
  const widthM = Math.max(scaleHeight, edgeRadius * 1e-4);
  return Object.freeze({
    radiusM: Math.min(disk.input.outerRadiusM, edgeRadius + 2 * widthM),
    widthM,
    strength
  });
}

/**
 * A pressure maximum creates a restoring torque: bodies interior to the trap
 * drift outward and bodies exterior to it drift inward. Type-II response is
 * deliberately weaker because a gap-opening planet is less tightly coupled.
 */
function applyMigrationTraps(
  radiusM: number,
  baseRateMPerSecond: number,
  baseTimescaleSeconds: number,
  traps: readonly MigrationTrap[],
  regimeScale: number
): number {
  let rate = baseRateMPerSecond;
  for (const trap of traps) {
    const offset = (radiusM - trap.radiusM) / trap.widthM;
    if (Math.abs(offset) > 4) continue;
    const restoringShape = -offset * Math.exp(-0.5 * offset * offset);
    rate += restoringShape * trap.strength * regimeScale *
      radiusM / baseTimescaleSeconds;
  }
  return rate;
}

function migrationProperties(
  body: EmbryoBody,
  disk: ProtoplanetaryDisk,
  stellarMassKg: number,
  gasFraction: number,
  gapThreshold: number,
  migrationTraps: readonly MigrationTrap[],
  gasFractionAtRadius: (radiusM: number) => number
): Omit<MigratingBody, keyof EmbryoBody> {
  const radius = body.semiMajorAxisM;
  const state = disk.stateAt(radius);
  const sigma = state.gasSurfaceDensityKgM2 * gasFraction;
  const omega = state.angularFrequencyPerSecond;
  const aspectRatio = state.gasScaleHeightM / radius;
  const gapParameter = calculateGapOpeningParameter(body.massKg, stellarMassKg, radius, disk);
  const gapOpened = gapParameter < gapThreshold;
  if (gasFraction === 0) {
    return {
      migrationRegime: gapOpened ? "type-II" : "type-I",
      migrationTimescaleSeconds: Number.MAX_VALUE,
      migrationRateMPerSecond: 0,
      gapOpeningParameter: gapParameter
    };
  }
  const viscosity = disk.input.alphaViscosity *
    state.soundSpeedMPerSecond * state.gasScaleHeightM;
  if (gapOpened) {
    const viscousTime = radius * radius / viscosity;
    const localDiskMass = 4 * Math.PI * sigma * radius * radius;
    const planetInertiaFactor = Math.max(1, body.massKg / Math.max(localDiskMass, 1));
    const timescale = viscousTime * planetInertiaFactor;
    const baseRate = -radius / timescale;
    const migrationRateMPerSecond = applyMigrationTraps(
      radius, baseRate, timescale, migrationTraps, 0.75
    );
    return {
      migrationRegime: "type-II",
      migrationTimescaleSeconds: migrationTimescale(radius, migrationRateMPerSecond, timescale),
      migrationRateMPerSecond,
      gapOpeningParameter: gapParameter
    };
  }

  // The live gas profile is finite-volume and piecewise constant. Sampling
  // at ±0.1% usually stays inside one cell, hiding the actual depletion
  // gradient. Reconstruct the torque slope from neighboring cell centers.
  const radialGrid = disk.summary.radialGrid;
  let cellIndex = 0;
  let low = 0;
  let high = radialGrid.length - 1;
  while (low < high - 1) {
    const middle = Math.floor((low + high) / 2);
    if (radialGrid[middle] <= radius) low = middle;
    else high = middle;
  }
  cellIndex = low;
  const cellCount = radialGrid.length - 1;
  const innerCell = Math.max(0, cellIndex - 1);
  const outerCell = Math.min(cellCount - 1, cellIndex + 1);
  const cellCenter = (index: number): number =>
    Math.sqrt(radialGrid[index] * radialGrid[index + 1]);
  const innerSampleRadius = cellCenter(innerCell);
  const outerSampleRadius = cellCenter(outerCell);
  const referenceInnerSigma = disk.surfaceDensityAt(innerSampleRadius).gasKgM2;
  const referenceOuterSigma = disk.surfaceDensityAt(outerSampleRadius).gasKgM2;
  const innerGasFraction = gasFractionAtRadius(innerSampleRadius);
  const outerGasFraction = gasFractionAtRadius(outerSampleRadius);
  const innerSigma = referenceInnerSigma * innerGasFraction;
  const outerSigma = referenceOuterSigma * outerGasFraction;
  // A vacuum cell makes d(ln Sigma)/d(ln r) singular in this cell-centered
  // reconstruction. Do not silently substitute the undepleted reference
  // disk: use a neutral local slope until a dedicated disk-edge torque model
  // resolves the discontinuity. The local torque amplitude still uses the
  // actual gas fraction at the planet's radius above.
  const hasPositiveNeighborGas = innerSigma > 0 && outerSigma > 0;
  const densitySlope = hasPositiveNeighborGas && innerSampleRadius !== outerSampleRadius
    ? -Math.log(outerSigma / innerSigma) /
      Math.log(outerSampleRadius / innerSampleRadius)
    : 0;
  const torqueCoefficient = Math.max(0.5, 2.7 + 1.1 * densitySlope);
  const timescale = (stellarMassKg / body.massKg) *
    (stellarMassKg / Math.max(sigma * radius * radius, 1)) *
    aspectRatio * aspectRatio / (torqueCoefficient * omega);
  const baseRate = -radius / timescale;
  const migrationRateMPerSecond = applyMigrationTraps(
    radius, baseRate, timescale, migrationTraps, 1
  );
  return {
    migrationRegime: "type-I",
    migrationTimescaleSeconds: migrationTimescale(radius, migrationRateMPerSecond, timescale),
    migrationRateMPerSecond,
    gapOpeningParameter: gapParameter
  };
}

function projectResonantPair(
  inner: EmbryoBody,
  outer: EmbryoBody,
  periodRatioTarget: number,
  stellarMassKg: number
): { innerA: number; outerA: number; angularMomentumError: number } {
  const before = totalAngularMomentum([inner, outer], stellarMassKg);
  const ratioA = Math.pow(periodRatioTarget, 2 / 3);
  const angularFactor = Math.sqrt(DISK_G * stellarMassKg);
  const denominator = angularFactor * (
    inner.massKg * Math.sqrt(1 - inner.eccentricity ** 2) * Math.cos(inner.inclinationRad) +
    outer.massKg * Math.sqrt(ratioA) * Math.sqrt(1 - outer.eccentricity ** 2) * Math.cos(outer.inclinationRad)
  );
  if (denominator <= 0 || !Number.isFinite(denominator)) {
    throw new RangeError("Resonance projection has non-positive angular momentum.");
  }
  const innerA = (before / denominator) ** 2;
  const outerA = innerA * ratioA;
  const projected = totalAngularMomentum([
    { ...inner, semiMajorAxisM: innerA },
    { ...outer, semiMajorAxisM: outerA }
  ], stellarMassKg);
  return { innerA, outerA, angularMomentumError: projected - before };
}

function findEncounterCandidates(
  bodies: readonly EmbryoBody[],
  stellarMassKg: number
): OrbitalEncounterCandidate[] {
  const ordered = [...bodies].sort((a, b) => a.semiMajorAxisM - b.semiMajorAxisM);
  const candidates: OrbitalEncounterCandidate[] = [];
  for (let i = 0; i < ordered.length - 1; i += 1) {
    const inner = ordered[i], outer = ordered[i + 1];
    const mutualHill = 0.5 * (inner.semiMajorAxisM + outer.semiMajorAxisM) *
      Math.cbrt((inner.massKg + outer.massKg) / (3 * stellarMassKg));
    const separation = (outer.semiMajorAxisM - inner.semiMajorAxisM) / mutualHill;
    const innerApocentre = inner.semiMajorAxisM * (1 + inner.eccentricity);
    const outerPericentre = outer.semiMajorAxisM * (1 - outer.eccentricity);
    if (separation < 5 || innerApocentre >= outerPericentre) {
      candidates.push(Object.freeze({
        innerBodyId: inner.id,
        outerBodyId: outer.id,
        mutualHillSeparation: separation,
        radialOrbitsOverlap: innerApocentre >= outerPericentre
      }));
    }
  }
  return candidates;
}

/**
 * Evolves embryo semimajor axes under Type-I/Type-II gas torques.
 * First-order mean-motion resonance capture is a secular angular-momentum
 * projection, not a phase-resolved resonant-angle integration.
 */
export function evolveOrbitalMigration(
  disk: ProtoplanetaryDisk,
  source: readonly EmbryoBody[],
  durationSeconds: number,
  options: MigrationOptions = {}
): MigrationSnapshot {
  positive(durationSeconds, "durationSeconds");
  if (source.length === 0) throw new RangeError("At least one body is required.");
  const merged = { ...DEFAULTS, ...options };
  positive(merged.maximumTimeStepSeconds, "maximumTimeStepSeconds");
  const innerEdgeTrapStrength = options.innerEdgeTrapStrength ?? 4;
  positive(innerEdgeTrapStrength, "innerEdgeTrapStrength");
  if (innerEdgeTrapStrength > 10) {
    throw new RangeError("innerEdgeTrapStrength must not exceed 10.");
  }
  positive(merged.maximumSubsteps, "maximumSubsteps");
  positive(merged.gapOpeningThreshold, "gapOpeningThreshold");
  if (!Number.isInteger(merged.maximumSubsteps)) throw new RangeError("maximumSubsteps must be an integer.");
  if (merged.initialGasFraction > 1 || !Number.isFinite(merged.initialGasFraction) ||
      merged.initialGasFraction < 0) throw new RangeError("initialGasFraction must be in [0, 1].");
  if (!Number.isFinite(merged.resonanceCaptureWindow) ||
      merged.resonanceCaptureWindow <= 0 || merged.resonanceCaptureWindow > 0.2) {
    throw new RangeError("resonanceCaptureWindow must be in (0, 0.2].");
  }
  if (options.gasDepletionTimescaleSeconds !== undefined) {
    positive(options.gasDepletionTimescaleSeconds, "gasDepletionTimescaleSeconds");
  }
  const timeOffsetSeconds = options.timeOffsetSeconds ?? 0;
  nonNegative(timeOffsetSeconds, "timeOffsetSeconds");
  if (options.gasFractionAtRadius !== undefined &&
      typeof options.gasFractionAtRadius !== "function") {
    throw new RangeError("gasFractionAtRadius must be a function.");
  }
  const userMigrationTraps = (options.migrationTraps ?? []).map((trap, index) => {
    positive(trap.radiusM, `migrationTraps[${index}].radiusM`);
    positive(trap.widthM, `migrationTraps[${index}].widthM`);
    positive(trap.strength, `migrationTraps[${index}].strength`);
    if (trap.radiusM < disk.input.innerRadiusM || trap.radiusM > disk.input.outerRadiusM ||
        trap.strength > 10) {
      throw new RangeError(`migrationTraps[${index}] is outside the supported range.`);
    }
    return Object.freeze({ ...trap });
  });
  // The inner disk edge is a gas truncation/pressure maximum, not a hard
  // orbital wall. Apply its scale-height-sized restoring torque by default
  // so inward migrants do not numerically accumulate on the clamp boundary.
  const migrationTraps = [
    deriveInnerEdgeTrap(disk, innerEdgeTrapStrength),
    ...userMigrationTraps
  ];

  const ids = new Set<string>();
  const bodies: EmbryoBody[] = source.map((body, index) => {
    if (!body.id.trim() || ids.has(body.id)) throw new RangeError("Body IDs must be non-empty and unique.");
    ids.add(body.id);
    positive(body.massKg, `bodies[${index}].massKg`);
    positive(body.semiMajorAxisM, `bodies[${index}].semiMajorAxisM`);
    if (!Number.isFinite(body.eccentricity) || body.eccentricity < 0 || body.eccentricity >= 1) {
      throw new RangeError(`bodies[${index}].eccentricity must be in [0, 1).`);
    }
    if (!Number.isFinite(body.inclinationRad) || body.inclinationRad < 0 || body.inclinationRad >= Math.PI / 2) {
      throw new RangeError(`bodies[${index}].inclinationRad must be in [0, π/2).`);
    }
    if (body.semiMajorAxisM < disk.input.innerRadiusM || body.semiMajorAxisM > disk.input.outerRadiusM) {
      throw new RangeError(`bodies[${index}] must start inside the modeled disk.`);
    }
    return { ...body };
  });

  const stellarMassKg = disk.input.stellarMassKg;
  const initialAngularMomentum = totalAngularMomentum(bodies, stellarMassKg);
  const history: MigrationFrame[] = [];
  const captures: ResonanceCapture[] = [];
  const capturedPairs = new Set<string>();
  const lockedBodyIds = new Set<string>();
  const activeResonances: ActiveMigrationResonance[] = [];
  for (const resonance of options.initialResonances ?? []) {
    const inner = bodies.find(body => body.id === resonance.innerBodyId);
    const outer = bodies.find(body => body.id === resonance.outerBodyId);
    if (!inner || !outer || inner.id === outer.id ||
        !Number.isFinite(resonance.periodRatio) || resonance.periodRatio <= 1 ||
        inner.semiMajorAxisM >= outer.semiMajorAxisM) {
      throw new RangeError("Initial resonance locks must reference ordered, distinct bodies and a period ratio greater than one.");
    }
    const pairKey = `${inner.id}|${outer.id}`;
    if (capturedPairs.has(pairKey) || lockedBodyIds.has(inner.id) || lockedBodyIds.has(outer.id)) {
      throw new RangeError("Initial resonance locks must not duplicate or share bodies.");
    }
    capturedPairs.add(pairKey);
    lockedBodyIds.add(inner.id);
    lockedBodyIds.add(outer.id);
    activeResonances.push(Object.freeze({ ...resonance }));
  }
  let elapsed = 0;
  let steps = 0;
  let projectionError = 0;
  // maximumTimeStepSeconds is an upper bound. Stable migration equilibria
  // are located by event detection below, so the integrator does not need to
  // take thousands of tiny steps while asymptotically approaching a trap.
  const maximumTimeStepSeconds = merged.maximumTimeStepSeconds;

  const getGasFractionAtRadius = (radiusM: number, elapsedSeconds: number): number => {
    const value = options.gasFractionAtRadius
      ? options.gasFractionAtRadius(radiusM)
      : options.gasDepletionTimescaleSeconds === undefined
        ? merged.initialGasFraction
        : merged.initialGasFraction * Math.exp(-elapsedSeconds / options.gasDepletionTimescaleSeconds);
    if (!Number.isFinite(value) || value < 0 || value > 1) {
      throw new RangeError("Gas fraction at each orbital radius must be in [0, 1].");
    }
    return value;
  };
  const meanGasFraction = (elapsedSeconds: number): number =>
    bodies.reduce((sum, body) => sum + getGasFractionAtRadius(body.semiMajorAxisM, elapsedSeconds), 0) /
    bodies.length;

  history.push(Object.freeze({
    elapsedTimeSeconds: 0,
    semiMajorAxesM: freezeNumbers(bodies.map(body => body.semiMajorAxisM)),
    gasFraction: meanGasFraction(0)
  }));

  // With no gas profile and an exactly cleared disk, all gas torques are zero
  // for the entire interval. Avoid integrating thousands of empty timesteps.
  // Keep the normal path when initial resonance locks need projection.
  if (!options.gasFractionAtRadius && merged.initialGasFraction === 0 &&
      activeResonances.length === 0) {
    const finalBodies: MigratingBody[] = bodies.map(body => Object.freeze({
      ...body,
      ...migrationProperties(
        body, disk, stellarMassKg, 0,
        merged.gapOpeningThreshold, migrationTraps, () => 0
      )
    }));
    history.push(Object.freeze({
      elapsedTimeSeconds: durationSeconds,
      semiMajorAxesM: freezeNumbers(bodies.map(body => body.semiMajorAxisM)),
      gasFraction: 0
    }));
    return Object.freeze({
      elapsedTimeSeconds: durationSeconds,
      bodies: Object.freeze(finalBodies),
      history: Object.freeze(history),
      resonanceCaptures: Object.freeze(captures),
      activeResonances: Object.freeze([]),
      encounterCandidates: Object.freeze(findEncounterCandidates(bodies, stellarMassKg)),
      initialOrbitalAngularMomentumKgM2PerSecond: initialAngularMomentum,
      finalOrbitalAngularMomentumKgM2PerSecond: initialAngularMomentum,
      resonanceProjectionAngularMomentumErrorKgM2PerSecond: projectionError,
      substepCount: 0,
      gasFractionRemaining: 0
    });
  }

  while (elapsed < durationSeconds) {
    if (++steps > merged.maximumSubsteps) throw new RangeError("Migration exceeded maximumSubsteps.");
    const before = bodies.map(body => ({ ...body }));
    const gasFractions = before.map(body => getGasFractionAtRadius(body.semiMajorAxisM, elapsed));
    const properties = before.map((body, index) =>
      migrationProperties(
        body, disk, stellarMassKg, gasFractions[index],
        merged.gapOpeningThreshold, migrationTraps,
        (radiusM) => getGasFractionAtRadius(radiusM, elapsed)
      ));

    const stepDt = Math.min(maximumTimeStepSeconds, durationSeconds - elapsed);
    if (!Number.isFinite(stepDt) || stepDt <= 0) {
      throw new RangeError("Migration timestep became non-positive or non-finite.");
    }

    for (let index = 0; index < bodies.length; index += 1) {
      const currentBody = before[index];
      const currentAxis = currentBody.semiMajorAxisM;
      const currentRate = properties[index].migrationRateMPerSecond;
      const exponent = currentRate * stepDt / currentAxis;
      const predictedAxis = Math.max(
        disk.input.innerRadiusM,
        Math.min(
          disk.input.outerRadiusM,
          currentAxis * Math.exp(Math.max(-20, Math.min(20, exponent)))
        )
      );
      let nextAxis = predictedAxis;

      // Detect a stable zero of the total migration torque inside this step.
      // The lower-radius side must drift outward and the higher-radius side
      // inward. Bracketing that equilibrium prevents a coarse step from
      // crossing a pressure trap or falling through the truncated inner edge.
      if (predictedAxis !== currentAxis && currentRate !== 0) {
        const predictedBody = { ...currentBody, semiMajorAxisM: predictedAxis };
        const predictedRate = migrationProperties(
          predictedBody,
          disk,
          stellarMassKg,
          getGasFractionAtRadius(predictedAxis, elapsed),
          merged.gapOpeningThreshold,
          migrationTraps,
          radiusM => getGasFractionAtRadius(radiusM, elapsed)
        ).migrationRateMPerSecond;
        const lowerAxis = Math.min(currentAxis, predictedAxis);
        const upperAxis = Math.max(currentAxis, predictedAxis);
        const lowerRate = currentAxis < predictedAxis ? currentRate : predictedRate;
        const upperRate = currentAxis < predictedAxis ? predictedRate : currentRate;

        if (lowerRate > 0 && upperRate < 0) {
          let low = lowerAxis;
          let high = upperAxis;
          for (let iteration = 0; iteration < 40; iteration += 1) {
            const middle = Math.sqrt(low * high);
            const middleBody = { ...currentBody, semiMajorAxisM: middle };
            const middleRate = migrationProperties(
              middleBody,
              disk,
              stellarMassKg,
              getGasFractionAtRadius(middle, elapsed),
              merged.gapOpeningThreshold,
              migrationTraps,
              radiusM => getGasFractionAtRadius(radiusM, elapsed)
            ).migrationRateMPerSecond;
            if (middleRate > 0) low = middle;
            else high = middle;
          }
          nextAxis = Math.sqrt(low * high);
        }
      }

      bodies[index].semiMajorAxisM = nextAxis;
    }

    if (merged.enableResonanceCapture) {
      const orderedIndices = bodies.map((_, index) => index)
        .sort((a, b) => bodies[a].semiMajorAxisM - bodies[b].semiMajorAxisM);
      for (let pair = 0; pair < orderedIndices.length - 1; pair += 1) {
        const innerIndex = orderedIndices[pair], outerIndex = orderedIndices[pair + 1];
        const inner = bodies[innerIndex], outer = bodies[outerIndex];
        const pairKey = `${inner.id}|${outer.id}`;
        if (capturedPairs.has(pairKey) || lockedBodyIds.has(inner.id) || lockedBodyIds.has(outer.id)) continue;
        const oldInner = before.find(body => body.id === inner.id)!;
        const oldOuter = before.find(body => body.id === outer.id)!;
        const previousRatio = periodRatio(oldInner.semiMajorAxisM, oldOuter.semiMajorAxisM);
        const currentRatio = periodRatio(inner.semiMajorAxisM, outer.semiMajorAxisM);
        const innerRate = properties[innerIndex].migrationRateMPerSecond / inner.semiMajorAxisM;
        const outerRate = properties[outerIndex].migrationRateMPerSecond / outer.semiMajorAxisM;
        const convergent = outerRate < innerRate;
        if (!convergent || currentRatio > previousRatio) continue;
        const target = FIRST_ORDER_RESONANCES.find(item =>
          previousRatio > item.ratio &&
          currentRatio <= item.ratio * (1 + merged.resonanceCaptureWindow) &&
          currentRatio >= item.ratio * (1 - merged.resonanceCaptureWindow));
        if (!target) continue;
        const projection = projectResonantPair(inner, outer, target.ratio, stellarMassKg);
        if (projection.innerA < disk.input.innerRadiusM) continue;
        capturedPairs.add(pairKey);
        lockedBodyIds.add(inner.id);
        lockedBodyIds.add(outer.id);
        activeResonances.push({
          innerBodyId: inner.id,
          outerBodyId: outer.id,
          periodRatio: target.ratio
        });
        captures.push(Object.freeze({
          innerBodyId: inner.id,
          outerBodyId: outer.id,
          periodRatio: target.ratio,
          resonance: target.label,
          capturedAtSeconds: timeOffsetSeconds + elapsed + stepDt
        }));
      }

      // Keep captured pairs resonantly locked while disk torques continue to
      // change their shared orbital angular momentum.
      for (const resonance of activeResonances) {
        const inner = bodies.find(body => body.id === resonance.innerBodyId)!;
        const outer = bodies.find(body => body.id === resonance.outerBodyId)!;
        const projection = projectResonantPair(inner, outer, resonance.periodRatio, stellarMassKg);
        if (projection.innerA >= disk.input.innerRadiusM &&
            projection.outerA <= disk.input.outerRadiusM) {
          inner.semiMajorAxisM = projection.innerA;
          outer.semiMajorAxisM = projection.outerA;
          projectionError += projection.angularMomentumError;
        } else {
          // Не дозволяємо резонансній проєкції винести планету за межі диска.
          // Такий lock втрачає фізичну підтримку диском і має бути відпущений.
          const lockIndex = activeResonances.indexOf(resonance);
          if (lockIndex >= 0) {
            activeResonances.splice(lockIndex, 1);
          }
        }
      }
    }

    elapsed = Math.min(durationSeconds, elapsed + stepDt);
    history.push(Object.freeze({
      elapsedTimeSeconds: elapsed,
      semiMajorAxesM: freezeNumbers(bodies.map(body => body.semiMajorAxisM)),
      gasFraction: meanGasFraction(elapsed)
    }));
  }

  const finalGasFraction = meanGasFraction(durationSeconds);
  const finalBodies: MigratingBody[] = bodies.map(body => {
    const localGasFraction = getGasFractionAtRadius(body.semiMajorAxisM, durationSeconds);
    const properties = migrationProperties(
      body, disk, stellarMassKg, localGasFraction,
      merged.gapOpeningThreshold, migrationTraps,
      (radiusM) => getGasFractionAtRadius(radiusM, durationSeconds)
    );
    return Object.freeze({ ...body, ...properties });
  });
  const finalAngularMomentum = totalAngularMomentum(bodies, stellarMassKg);
  return Object.freeze({
    elapsedTimeSeconds: durationSeconds,
    bodies: Object.freeze(finalBodies),
    history: Object.freeze(history),
    resonanceCaptures: Object.freeze(captures),
    activeResonances: Object.freeze(activeResonances.map(item => Object.freeze({ ...item }))),
    encounterCandidates: Object.freeze(findEncounterCandidates(bodies, stellarMassKg)),
    initialOrbitalAngularMomentumKgM2PerSecond: initialAngularMomentum,
    finalOrbitalAngularMomentumKgM2PerSecond: finalAngularMomentum,
    resonanceProjectionAngularMomentumErrorKgM2PerSecond: projectionError,
    substepCount: steps,
    gasFractionRemaining: finalGasFraction
  });
}
