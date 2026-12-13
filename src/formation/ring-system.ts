/**
 * PSFE — Stage 8D: viscous spreading of a particulate planetary ring.
 * One-zone diffusion timescale; transferred material can accrete into a moon.
 */
import { DISK_G } from "./disk-model";

export interface RingEvolutionInput {
  id: string;
  parentMassKg: number;
  parentRadiusM: number;
  parentSemiMajorAxisM: number;
  stellarMassKg: number;
  satelliteBulkDensityKgM3: number;
  initialRingMassKg: number;
  ringInnerRadiusM: number;
  ringOuterRadiusM: number;
  particleBulkDensityKgM3: number;
  characteristicParticleRadiusM: number;
  particleVelocityDispersionMPerSecond: number;
  effectiveViscosityAlpha: number;
  evolutionDurationSeconds: number;
  satelliteAccretionEfficiency?: number;
  minimumSatelliteMassKg?: number;
}

export interface RingFormedSatellite {
  id: string;
  massKg: number;
  physicalRadiusM: number;
  semiMajorAxisM: number;
  orbitalPeriodSeconds: number;
  origin: "ring-accretion";
}
export interface RingEvolutionSnapshot {
  id: string;
  fluidRocheLimitM: number;
  hillRadiusM: number;
  stableOuterRadiusM: number;
  initialRingMassKg: number;
  finalRingMassKg: number;
  massTransferredBeyondRocheKg: number;
  satelliteMassFormedKg: number;
  residualDebrisMassKg: number;
  ringSurfaceDensityKgM2: number;
  initialVerticalOpticalDepth: number;
  finalVerticalOpticalDepth: number;
  particleScaleHeightM: number;
  effectiveKinematicViscosityM2PerSecond: number;
  viscousSpreadingTimescaleSeconds: number;
  finalOuterRingRadiusM: number;
  massConservationErrorKg: number;
  satellite: RingFormedSatellite | null;
  caveats: readonly string[];
}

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
  if (!Number.isFinite(value) || value < 0 || value > 1) {
    throw new RangeError(`${name} must be between 0 and 1.`);
  }
}

export function evolvePlanetaryRing(
  input: RingEvolutionInput
): RingEvolutionSnapshot {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  positive(input.parentMassKg, "parentMassKg");
  positive(input.parentRadiusM, "parentRadiusM");
  positive(input.parentSemiMajorAxisM, "parentSemiMajorAxisM");
  positive(input.stellarMassKg, "stellarMassKg");
  positive(input.satelliteBulkDensityKgM3, "satelliteBulkDensityKgM3");
  nonNegative(input.initialRingMassKg, "initialRingMassKg");
  positive(input.ringInnerRadiusM, "ringInnerRadiusM");
  positive(input.ringOuterRadiusM, "ringOuterRadiusM");
  positive(input.particleBulkDensityKgM3, "particleBulkDensityKgM3");
  positive(input.characteristicParticleRadiusM, "characteristicParticleRadiusM");
  positive(input.particleVelocityDispersionMPerSecond, "particleVelocityDispersionMPerSecond");
  positive(input.effectiveViscosityAlpha, "effectiveViscosityAlpha");
  positive(input.evolutionDurationSeconds, "evolutionDurationSeconds");
  if (input.ringInnerRadiusM < input.parentRadiusM ||
      input.ringOuterRadiusM <= input.ringInnerRadiusM) {
    throw new RangeError("Ring radii must satisfy parentRadiusM <= inner < outer.");
  }

  const satelliteAccretionEfficiency = input.satelliteAccretionEfficiency ?? 0.65;
  const minimumSatelliteMassKg = input.minimumSatelliteMassKg ?? 1e16;
  fraction(satelliteAccretionEfficiency, "satelliteAccretionEfficiency");
  positive(minimumSatelliteMassKg, "minimumSatelliteMassKg");

  const parentDensityKgM3 = input.parentMassKg /
    ((4 / 3) * Math.PI * input.parentRadiusM ** 3);
  const fluidRocheLimitM = 2.44 * input.parentRadiusM *
    Math.cbrt(parentDensityKgM3 / input.satelliteBulkDensityKgM3);
  const hillRadiusM = input.parentSemiMajorAxisM *
    Math.cbrt(input.parentMassKg / (3 * input.stellarMassKg));
  const stableOuterRadiusM = 0.4 * hillRadiusM;
  if (input.ringOuterRadiusM >= fluidRocheLimitM) {
    throw new RangeError("Initial ring outer edge must lie inside the fluid Roche limit.");
  }

  const ringAreaM2 = Math.PI *
    (input.ringOuterRadiusM ** 2 - input.ringInnerRadiusM ** 2);
  const ringSurfaceDensityKgM2 = input.initialRingMassKg / ringAreaM2;
  const opticalDepth = 3 * ringSurfaceDensityKgM2 /
    (4 * input.particleBulkDensityKgM3 * input.characteristicParticleRadiusM);
  const meanMotionAtOuterEdge = Math.sqrt(
    DISK_G * input.parentMassKg / input.ringOuterRadiusM ** 3
  );
  const particleScaleHeightM =
    input.particleVelocityDispersionMPerSecond / meanMotionAtOuterEdge;
  const effectiveKinematicViscosityM2PerSecond =
    input.effectiveViscosityAlpha *
    input.particleVelocityDispersionMPerSecond ** 2 / meanMotionAtOuterEdge;
  const gapM = fluidRocheLimitM - input.ringOuterRadiusM;
  const viscousSpreadingTimescaleSeconds =
    gapM ** 2 / (12 * effectiveKinematicViscosityM2PerSecond);
  const transferredFraction = 1 - Math.exp(
    -input.evolutionDurationSeconds / viscousSpreadingTimescaleSeconds
  );
  const massTransferredBeyondRocheKg = input.initialRingMassKg * transferredFraction;
  const finalRingMassKg = input.initialRingMassKg - massTransferredBeyondRocheKg;
  const finalOuterRingRadiusM = Math.min(
    fluidRocheLimitM,
    Math.sqrt(input.ringOuterRadiusM ** 2 +
      12 * effectiveKinematicViscosityM2PerSecond * input.evolutionDurationSeconds)
  );

  const proposedSatelliteMassKg =
    massTransferredBeyondRocheKg * satelliteAccretionEfficiency;
  let satelliteMassFormedKg = 0;
  let residualDebrisMassKg = massTransferredBeyondRocheKg;
  let satellite: RingFormedSatellite | null = null;
  const proposedSatelliteAxisM = 1.05 * fluidRocheLimitM;
  if (proposedSatelliteMassKg >= minimumSatelliteMassKg &&
      proposedSatelliteAxisM < stableOuterRadiusM) {
    satelliteMassFormedKg = proposedSatelliteMassKg;
    residualDebrisMassKg = massTransferredBeyondRocheKg - satelliteMassFormedKg;
    const physicalRadiusM = Math.cbrt(
      3 * satelliteMassFormedKg /
        (4 * Math.PI * input.satelliteBulkDensityKgM3)
    );
    satellite = Object.freeze({
      id: `${input.id}-ring-moon`,
      massKg: satelliteMassFormedKg,
      physicalRadiusM,
      semiMajorAxisM: proposedSatelliteAxisM,
      orbitalPeriodSeconds: 2 * Math.PI *
        Math.sqrt(proposedSatelliteAxisM ** 3 / (DISK_G * input.parentMassKg)),
      origin: "ring-accretion" as const
    });
  }

  const finalRingAreaM2 = Math.PI *
    (finalOuterRingRadiusM ** 2 - input.ringInnerRadiusM ** 2);
  const finalOpticalDepth = finalRingMassKg / finalRingAreaM2 *
    3 / (4 * input.particleBulkDensityKgM3 * input.characteristicParticleRadiusM);
  const accountedMassKg = finalRingMassKg + satelliteMassFormedKg + residualDebrisMassKg;
  const massConservationErrorKg = input.initialRingMassKg - accountedMassKg;

  return Object.freeze({
    id: input.id,
    fluidRocheLimitM,
    hillRadiusM,
    stableOuterRadiusM,
    initialRingMassKg: input.initialRingMassKg,
    finalRingMassKg,
    massTransferredBeyondRocheKg,
    satelliteMassFormedKg,
    residualDebrisMassKg,
    ringSurfaceDensityKgM2,
    initialVerticalOpticalDepth: opticalDepth,
    finalVerticalOpticalDepth: finalOpticalDepth,
    particleScaleHeightM,
    effectiveKinematicViscosityM2PerSecond,
    viscousSpreadingTimescaleSeconds,
    finalOuterRingRadiusM,
    massConservationErrorKg,
    satellite,
    caveats: Object.freeze([
      "Ring spreading is represented by a one-zone viscous diffusion timescale, not a resolved radial finite-volume ring solver.",
      "The effective viscosity parameter combines collisional and collective transport; self-gravity wakes, particle-size distributions and detailed collision physics are not resolved.",
      "The ring is treated as a monodisperse particulate layer for optical-depth and scale-height diagnostics.",
      "Material crossing the Roche limit is partitioned by a prescribed accretion efficiency into one representative moon and residual debris; moonlet aggregation and shepherding are omitted.",
      "The Roche and Hill limits are first-order circular-orbit criteria; parent oblateness, eccentricity, inclination and stellar perturbations are omitted."
    ])
  });
}
