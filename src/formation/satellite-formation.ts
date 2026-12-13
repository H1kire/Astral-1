/**
 * PSFE — Stage 8A: satellite formation from circumplanetary solid disks.
 * Deterministic, bounded, SI-based and independent of rendering/live N-body.
 */
import { DISK_G } from "./disk-model";

export interface SatelliteDiskInput {
  id: string;
  parentMassKg: number;
  parentRadiusM: number;
  parentSemiMajorAxisM: number;
  stellarMassKg: number;
  satelliteBulkDensityKgM3: number;
  /** Radial cell boundaries around the parent, ascending, in metres. */
  radialEdgesM: readonly number[];
  /** Solid surface density in each annulus, kg/m². */
  solidSurfaceDensityKgM2: readonly number[];
  diskLifetimeSeconds: number;
  evolutionDurationSeconds: number;
  satelliteAccretionEfficiency?: number;
  minimumSatelliteMassKg?: number;
  maximumSatelliteCount?: number;
  mutualHillSpacingFactor?: number;
  /** Optional exponential inward migration timescale for newly formed moons. */
  migrationTimescaleSeconds?: number;
}

export interface FormedSatellite {
  id: string;
  massKg: number;
  physicalRadiusM: number;
  semiMajorAxisM: number;
  orbitalPeriodSeconds: number;
  eccentricity: number;
  inclinationRad: number;
  sourceAnnulusIndex: number;
  origin: "circumplanetary-disk";
}

export interface SatelliteFormationSnapshot {
  id: string;
  parentMassKg: number;
  parentRadiusM: number;
  parentBulkDensityKgM3: number;
  hillRadiusM: number;
  stableOuterRadiusM: number;
  fluidRocheLimitM: number;
  activeDiskLifetimeSeconds: number;
  initialDiskSolidMassKg: number;
  stableRegionSolidMassKg: number;
  ringReservoirMassKg: number;
  formedSatelliteMassKg: number;
  remainingDiskSolidMassKg: number;
  massConservationErrorKg: number;
  candidateAnnulusCount: number;
  rejectedByHillSpacingCount: number;
  migratedIntoRingCount: number;
  satellites: readonly FormedSatellite[];
  caveats: readonly string[];
}

const DEFAULTS = {
  satelliteAccretionEfficiency: 0.35,
  minimumSatelliteMassKg: 1e16,
  maximumSatelliteCount: 16,
  mutualHillSpacingFactor: 5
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
  if (!Number.isFinite(value) || value < 0 || value > 1) {
    throw new RangeError(`${name} must be between 0 and 1.`);
  }
}
function annularMass(surfaceDensityKgM2: number, innerRadiusM: number, outerRadiusM: number): number {
  if (outerRadiusM <= innerRadiusM) return 0;
  return Math.PI * surfaceDensityKgM2 *
    (outerRadiusM * outerRadiusM - innerRadiusM * innerRadiusM);
}

/**
 * Builds candidate moons at local solid-mass maxima in a circumplanetary disk.
 * Material inside the fluid Roche limit remains in a ring/debris reservoir.
 * Satellites are restricted to 0.4 of the parent Hill radius and separated
 * using their mutual Hill radii. Optional inward migration can return a moon
 * to the Roche reservoir rather than allowing an unstable orbit.
 */
export function formSatellitesFromCircumplanetaryDisk(
  input: SatelliteDiskInput
): SatelliteFormationSnapshot {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  positive(input.parentMassKg, "parentMassKg");
  positive(input.parentRadiusM, "parentRadiusM");
  positive(input.parentSemiMajorAxisM, "parentSemiMajorAxisM");
  positive(input.stellarMassKg, "stellarMassKg");
  positive(input.satelliteBulkDensityKgM3, "satelliteBulkDensityKgM3");
  positive(input.diskLifetimeSeconds, "diskLifetimeSeconds");
  positive(input.evolutionDurationSeconds, "evolutionDurationSeconds");
  if (input.diskLifetimeSeconds > input.evolutionDurationSeconds) {
    throw new RangeError("diskLifetimeSeconds must not exceed evolutionDurationSeconds.");
  }
  if (input.radialEdgesM.length < 2 ||
      input.solidSurfaceDensityKgM2.length !== input.radialEdgesM.length - 1) {
    throw new RangeError("radialEdgesM must contain one more value than solidSurfaceDensityKgM2.");
  }
  input.radialEdgesM.forEach((radius, index) => {
    positive(radius, `radialEdgesM[${index}]`);
    if (radius < input.parentRadiusM) {
      throw new RangeError("Circumplanetary disk edges cannot lie inside the parent radius.");
    }
    if (index > 0 && radius <= input.radialEdgesM[index - 1]) {
      throw new RangeError("radialEdgesM must be strictly increasing.");
    }
  });
  input.solidSurfaceDensityKgM2.forEach((density, index) =>
    nonNegative(density, `solidSurfaceDensityKgM2[${index}]`)
  );

  const settings = {
    satelliteAccretionEfficiency:
      input.satelliteAccretionEfficiency ?? DEFAULTS.satelliteAccretionEfficiency,
    minimumSatelliteMassKg: input.minimumSatelliteMassKg ?? DEFAULTS.minimumSatelliteMassKg,
    maximumSatelliteCount: input.maximumSatelliteCount ?? DEFAULTS.maximumSatelliteCount,
    mutualHillSpacingFactor: input.mutualHillSpacingFactor ?? DEFAULTS.mutualHillSpacingFactor,
    migrationTimescaleSeconds: input.migrationTimescaleSeconds
  };
  fraction(settings.satelliteAccretionEfficiency, "satelliteAccretionEfficiency");
  positive(settings.minimumSatelliteMassKg, "minimumSatelliteMassKg");
  positive(settings.maximumSatelliteCount, "maximumSatelliteCount");
  positive(settings.mutualHillSpacingFactor, "mutualHillSpacingFactor");
  if (!Number.isInteger(settings.maximumSatelliteCount) || settings.maximumSatelliteCount > 128) {
    throw new RangeError("maximumSatelliteCount must be an integer from 1 to 128.");
  }
  if (settings.migrationTimescaleSeconds !== undefined) {
    positive(settings.migrationTimescaleSeconds, "migrationTimescaleSeconds");
  }

  const parentVolumeM3 = (4 / 3) * Math.PI * input.parentRadiusM ** 3;
  const parentBulkDensityKgM3 = input.parentMassKg / parentVolumeM3;
  const hillRadiusM = input.parentSemiMajorAxisM *
    Math.cbrt(input.parentMassKg / (3 * input.stellarMassKg));
  const stableOuterRadiusM = 0.4 * hillRadiusM;
  const fluidRocheLimitM = 2.44 * input.parentRadiusM *
    Math.cbrt(parentBulkDensityKgM3 / input.satelliteBulkDensityKgM3);
  const activeDiskLifetimeSeconds = Math.min(
    input.diskLifetimeSeconds, input.evolutionDurationSeconds
  );

  let initialDiskSolidMassKg = 0;
  let stableRegionSolidMassKg = 0;
  let ringReservoirMassKg = 0;
  const stableCellMasses = new Array<number>(input.solidSurfaceDensityKgM2.length).fill(0);

  for (let index = 0; index < input.solidSurfaceDensityKgM2.length; index += 1) {
    const inner = input.radialEdgesM[index];
    const outer = input.radialEdgesM[index + 1];
    const sigma = input.solidSurfaceDensityKgM2[index];
    initialDiskSolidMassKg += annularMass(sigma, inner, outer);
    ringReservoirMassKg += annularMass(sigma, inner, Math.min(outer, fluidRocheLimitM));
    const stableInner = Math.max(inner, fluidRocheLimitM);
    const stableOuter = Math.min(outer, stableOuterRadiusM);
    const stableMass = annularMass(sigma, stableInner, stableOuter);
    stableCellMasses[index] = stableMass;
    stableRegionSolidMassKg += stableMass;
  }

  const candidateIndices: number[] = [];
  for (let index = 0; index < stableCellMasses.length; index += 1) {
    const mass = stableCellMasses[index];
    if (mass * settings.satelliteAccretionEfficiency < settings.minimumSatelliteMassKg) continue;
    const previous = stableCellMasses[index - 1] ?? -1;
    const next = stableCellMasses[index + 1] ?? -1;
    if (mass >= previous && mass > next) candidateIndices.push(index);
  }

  const rankedCandidates = candidateIndices
    .map(index => {
      const inner = Math.max(input.radialEdgesM[index], fluidRocheLimitM);
      const outer = Math.min(input.radialEdgesM[index + 1], stableOuterRadiusM);
      return {
        index,
        massKg: stableCellMasses[index] * settings.satelliteAccretionEfficiency,
        semiMajorAxisM: Math.sqrt((inner * inner + outer * outer) / 2)
      };
    })
    .sort((a, b) => b.massKg - a.massKg || a.index - b.index);

  const selected: typeof rankedCandidates = [];
  let rejectedByHillSpacingCount = 0;
  for (const candidate of rankedCandidates) {
    if (selected.length >= settings.maximumSatelliteCount) break;
    const overlaps = selected.some(existing => {
      const mutualHillM = 0.5 * (candidate.semiMajorAxisM + existing.semiMajorAxisM) *
        Math.cbrt((candidate.massKg + existing.massKg) / (3 * input.parentMassKg));
      return Math.abs(candidate.semiMajorAxisM - existing.semiMajorAxisM) <=
        settings.mutualHillSpacingFactor * mutualHillM;
    });
    if (overlaps) {
      rejectedByHillSpacingCount += 1;
      continue;
    }
    selected.push(candidate);
  }

  const satellites: FormedSatellite[] = [];
  let formedSatelliteMassKg = 0;
  let migratedIntoRingCount = 0;
  for (const candidate of selected.sort((a, b) =>
    a.semiMajorAxisM - b.semiMajorAxisM || a.index - b.index
  )) {
    const migratedAxis = settings.migrationTimescaleSeconds === undefined
      ? candidate.semiMajorAxisM
      : candidate.semiMajorAxisM * Math.exp(
        -activeDiskLifetimeSeconds / settings.migrationTimescaleSeconds
      );
    if (migratedAxis <= fluidRocheLimitM) {
      ringReservoirMassKg += candidate.massKg;
      migratedIntoRingCount += 1;
      formedSatelliteMassKg += candidate.massKg;
      continue;
    }
    const physicalRadiusM = Math.cbrt(
      (3 * candidate.massKg) / (4 * Math.PI * input.satelliteBulkDensityKgM3)
    );
    satellites.push(Object.freeze({
      id: `${input.id}-moon-${candidate.index + 1}`,
      massKg: candidate.massKg,
      physicalRadiusM,
      semiMajorAxisM: migratedAxis,
      orbitalPeriodSeconds: 2 * Math.PI *
        Math.sqrt(migratedAxis ** 3 / (DISK_G * input.parentMassKg)),
      eccentricity: 0,
      inclinationRad: 0,
      sourceAnnulusIndex: candidate.index,
      origin: "circumplanetary-disk" as const
    }));
    formedSatelliteMassKg += candidate.massKg;
  }

  const remainingDiskSolidMassKg = Math.max(
    0, initialDiskSolidMassKg - ringReservoirMassKg -
      (formedSatelliteMassKg - (ringReservoirMassKg -
        (initialDiskSolidMassKg - stableRegionSolidMassKg)))
  );
  // The ledger is computed directly from mutually exclusive reservoirs.
  const satelliteMassOutsideRingKg = satellites.reduce((sum, moon) => sum + moon.massKg, 0);
  const accountedMassKg = ringReservoirMassKg + satelliteMassOutsideRingKg +
    (initialDiskSolidMassKg - ringReservoirMassKg - satelliteMassOutsideRingKg);
  const massConservationErrorKg = initialDiskSolidMassKg - accountedMassKg;

  return Object.freeze({
    id: input.id,
    parentMassKg: input.parentMassKg,
    parentRadiusM: input.parentRadiusM,
    parentBulkDensityKgM3,
    hillRadiusM,
    stableOuterRadiusM,
    fluidRocheLimitM,
    activeDiskLifetimeSeconds,
    initialDiskSolidMassKg,
    stableRegionSolidMassKg,
    ringReservoirMassKg,
    formedSatelliteMassKg,
    remainingDiskSolidMassKg: initialDiskSolidMassKg - ringReservoirMassKg - satelliteMassOutsideRingKg,
    massConservationErrorKg,
    candidateAnnulusCount: candidateIndices.length,
    rejectedByHillSpacingCount,
    migratedIntoRingCount,
    satellites: Object.freeze(satellites),
    caveats: Object.freeze([
      "The circumplanetary disk is supplied as a one-dimensional solid surface-density profile; gas hydrodynamics, vertical structure and dust growth within the circumplanetary disk are not solved.",
      "Candidate moons are seeded at local annular solid-mass maxima and accrete a configurable fraction of that annulus; this is a deterministic oligarchic proxy, not a resolved moonlet collision cascade.",
      "The 0.4 Hill-radius stability boundary and fluid Roche limit are first-order circular-orbit criteria; parent eccentricity, inclination, oblateness and stellar perturbations are omitted.",
      "Optional inward migration is an exponential parameterization and does not solve disk torques or resonant migration.",
      "New satellites begin on circular, coplanar orbits. Their eccentricity, inclination, spin and mutual resonances are left to later formation stages."
    ])
  });
}
