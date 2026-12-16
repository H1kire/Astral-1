/**
 * PSFE — system-wide optimistic satellite capacity bound.
 *
 * This is deliberately NOT a moon-formation prediction. It estimates the
 * maximum number of resolved bodies that could fit in stable circumplanetary
 * orbital zones if every remaining circumstellar solid in each planet's
 * feeding zone were captured and converted into satellites.
 */
import { DISK_G } from "./disk-model";

export interface SatelliteCapacityPlanetInput {
  id: string;
  massKg: number;
  radiusM: number;
  semiMajorAxisM: number;
  eccentricity: number;
}

export interface SatelliteCapacityInput {
  stellarMassKg: number;
  satelliteBulkDensityKgM3: number;
  radialEdgesM: readonly number[];
  residualDustSurfaceDensityKgM2: readonly number[];
  planets: readonly SatelliteCapacityPlanetInput[];
  feedingZoneHillRadii?: number;
  mutualHillSpacingFactor?: number;
  minimumSatelliteMassesKg?: readonly number[];
}

export interface SatelliteCapacityThresholdResult {
  minimumSatelliteMassKg: number;
  minimumSatelliteRadiusM: number;
  perPlanetCounts: Readonly<Record<string, number>>;
  systemMaximumCount: number;
}

export interface PlanetSatelliteCapacity {
  planetId: string;
  hillRadiusM: number;
  fluidRocheLimitM: number;
  stableOuterRadiusM: number;
  feedingZoneInnerRadiusM: number;
  feedingZoneOuterRadiusM: number;
  optimisticLocalSolidReservoirKg: number;
  stableOrbitalWidthM: number;
  packingCapacityByThreshold: readonly {
    minimumSatelliteMassKg: number;
    massBudgetCount: number;
    orbitalPackingCount: number;
    maximumCount: number;
  }[];
}

export interface SatelliteSystemCapacityResult {
  status: "upper-bound-only";
  residualDiskSolidMassKg: number;
  allocatedFeedingZoneSolidMassKg: number;
  unallocatedResidualSolidMassKg: number;
  planets: readonly PlanetSatelliteCapacity[];
  thresholds: readonly SatelliteCapacityThresholdResult[];
  assumptions: readonly string[];
}

const DEFAULT_THRESHOLDS = Object.freeze([1e16, 1e18, 1e20, 1e22]);

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(name + " must be finite and positive.");
}
function nonNegative(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0) throw new RangeError(name + " must be finite and non-negative.");
}
function annularMass(sigma: number, inner: number, outer: number): number {
  return outer > inner ? Math.PI * sigma * (outer * outer - inner * inner) : 0;
}

function orbitalPackingCount(
  innerRadiusM: number,
  outerRadiusM: number,
  parentMassKg: number,
  satelliteMassKg: number,
  mutualHillSpacingFactor: number
): number {
  if (outerRadiusM <= innerRadiusM) return 0;
  const mutualHillRatio = Math.cbrt(2 * satelliteMassKg / (3 * parentMassKg));
  const halfGap = 0.5 * mutualHillSpacingFactor * mutualHillRatio;
  if (halfGap >= 1) return 1;
  const radialRatio = (1 + halfGap) / (1 - halfGap);
  if (radialRatio <= 1) return 1;
  return Math.max(0, Math.floor(Math.log(outerRadiusM / innerRadiusM) / Math.log(radialRatio)) + 1);
}

/**
 * Treats the remaining solids in a planet's +/- feedingZoneHillRadii zone as
 * an absolute optimistic reservoir. Overlapping zones share each annulus'
 * available mass proportionally, so the system-wide ledger cannot double count.
 */
export function estimateSatelliteSystemCapacity(
  input: SatelliteCapacityInput
): SatelliteSystemCapacityResult {
  positive(input.stellarMassKg, "stellarMassKg");
  positive(input.satelliteBulkDensityKgM3, "satelliteBulkDensityKgM3");
  const feedingZoneHillRadii = input.feedingZoneHillRadii ?? 2.5;
  const mutualHillSpacingFactor = input.mutualHillSpacingFactor ?? 5;
  positive(feedingZoneHillRadii, "feedingZoneHillRadii");
  positive(mutualHillSpacingFactor, "mutualHillSpacingFactor");
  if (input.radialEdgesM.length < 2 ||
      input.residualDustSurfaceDensityKgM2.length !== input.radialEdgesM.length - 1) {
    throw new RangeError("Radial edges must contain exactly one more value than dust surface-density cells.");
  }
  input.radialEdgesM.forEach((edge, index) => {
    positive(edge, `radialEdgesM[${index}]`);
    if (index > 0 && edge <= input.radialEdgesM[index - 1]) {
      throw new RangeError("radialEdgesM must be strictly increasing.");
    }
  });
  input.residualDustSurfaceDensityKgM2.forEach((sigma, index) =>
    nonNegative(sigma, `residualDustSurfaceDensityKgM2[${index}]`)
  );
  const thresholds = [...(input.minimumSatelliteMassesKg ?? DEFAULT_THRESHOLDS)];
  if (thresholds.length === 0) throw new RangeError("At least one satellite mass threshold is required.");
  thresholds.forEach((mass, index) => positive(mass, `minimumSatelliteMassesKg[${index}]`));
  if (new Set(thresholds).size !== thresholds.length) throw new RangeError("Satellite mass thresholds must be unique.");

  const planetGeometry = input.planets.map(planet => {
    if (!planet.id.trim()) throw new RangeError("Planet IDs must not be empty.");
    positive(planet.massKg, planet.id + ".massKg");
    positive(planet.radiusM, planet.id + ".radiusM");
    positive(planet.semiMajorAxisM, planet.id + ".semiMajorAxisM");
    if (!Number.isFinite(planet.eccentricity) || planet.eccentricity < 0 || planet.eccentricity >= 1) {
      throw new RangeError(planet.id + ".eccentricity must be in [0, 1).");
    }
    const hillRadiusM = planet.semiMajorAxisM *
      Math.cbrt(planet.massKg / (3 * input.stellarMassKg));
    const planetDensity = planet.massKg / ((4 / 3) * Math.PI * planet.radiusM ** 3);
    const fluidRocheLimitM = 2.44 * planet.radiusM *
      Math.cbrt(planetDensity / input.satelliteBulkDensityKgM3);
    const stableOuterRadiusM = 0.4 * hillRadiusM * (1 - planet.eccentricity);
    return {
      planet,
      hillRadiusM,
      fluidRocheLimitM,
      stableOuterRadiusM,
      feedingZoneInnerRadiusM: Math.max(input.radialEdgesM[0],
        planet.semiMajorAxisM - feedingZoneHillRadii * hillRadiusM),
      feedingZoneOuterRadiusM: Math.min(input.radialEdgesM[input.radialEdgesM.length - 1],
        planet.semiMajorAxisM + feedingZoneHillRadii * hillRadiusM)
    };
  });

  const allocatedMass = new Array<number>(planetGeometry.length).fill(0);
  let residualDiskSolidMassKg = 0;
  for (let cell = 0; cell < input.residualDustSurfaceDensityKgM2.length; cell += 1) {
    const inner = input.radialEdgesM[cell];
    const outer = input.radialEdgesM[cell + 1];
    const sigma = input.residualDustSurfaceDensityKgM2[cell];
    const cellMass = annularMass(sigma, inner, outer);
    residualDiskSolidMassKg += cellMass;
    if (cellMass === 0) continue;
    const weights = planetGeometry.map(geometry => {
      const overlapInner = Math.max(inner, geometry.feedingZoneInnerRadiusM);
      const overlapOuter = Math.min(outer, geometry.feedingZoneOuterRadiusM);
      return annularMass(sigma, overlapInner, overlapOuter);
    });
    const weightSum = weights.reduce((sum, value) => sum + value, 0);
    if (weightSum <= 0) continue;
    // Normalize overlapping feeding zones against the one physical cell reservoir.
    const allocationFraction = Math.min(1, cellMass / weightSum);
    for (let index = 0; index < weights.length; index += 1) {
      allocatedMass[index] += weights[index] * allocationFraction;
    }
  }

  const planets: PlanetSatelliteCapacity[] = planetGeometry.map((geometry, index) => {
    const { planet } = geometry;
    const stableInner = Math.max(planet.radiusM, geometry.fluidRocheLimitM);
    const stableWidth = Math.max(0, geometry.stableOuterRadiusM - stableInner);
    const packingCapacityByThreshold = thresholds.map(minimumSatelliteMassKg => {
      const massBudgetCount = Math.floor(allocatedMass[index] / minimumSatelliteMassKg);
      const orbitalPackingCount = orbitalPackingCountFn(
        stableInner, geometry.stableOuterRadiusM, planet.massKg,
        minimumSatelliteMassKg, mutualHillSpacingFactor
      );
      return Object.freeze({
        minimumSatelliteMassKg,
        massBudgetCount,
        orbitalPackingCount,
        maximumCount: Math.min(massBudgetCount, orbitalPackingCount)
      });
    });
    return Object.freeze({
      planetId: planet.id,
      hillRadiusM: geometry.hillRadiusM,
      fluidRocheLimitM: geometry.fluidRocheLimitM,
      stableOuterRadiusM: geometry.stableOuterRadiusM,
      feedingZoneInnerRadiusM: geometry.feedingZoneInnerRadiusM,
      feedingZoneOuterRadiusM: geometry.feedingZoneOuterRadiusM,
      optimisticLocalSolidReservoirKg: allocatedMass[index],
      stableOrbitalWidthM: stableWidth,
      packingCapacityByThreshold: Object.freeze(packingCapacityByThreshold)
    });
  });

  const thresholdResults = thresholds.map((minimumSatelliteMassKg, thresholdIndex) => {
    const perPlanetCounts: Record<string, number> = {};
    let systemMaximumCount = 0;
    for (const planet of planets) {
      const count = planet.packingCapacityByThreshold[thresholdIndex].maximumCount;
      perPlanetCounts[planet.planetId] = count;
      systemMaximumCount += count;
    }
    return Object.freeze({
      minimumSatelliteMassKg,
      minimumSatelliteRadiusM: Math.cbrt(
        (3 * minimumSatelliteMassKg) / (4 * Math.PI * input.satelliteBulkDensityKgM3)
      ),
      perPlanetCounts: Object.freeze(perPlanetCounts),
      systemMaximumCount
    });
  });
  const allocatedFeedingZoneSolidMassKg = allocatedMass.reduce((sum, mass) => sum + mass, 0);
  return Object.freeze({
    status: "upper-bound-only" as const,
    residualDiskSolidMassKg,
    allocatedFeedingZoneSolidMassKg,
    unallocatedResidualSolidMassKg: Math.max(0, residualDiskSolidMassKg - allocatedFeedingZoneSolidMassKg),
    planets: Object.freeze(planets),
    thresholds: Object.freeze(thresholdResults),
    assumptions: Object.freeze([
      "The feeding-zone solid reservoir is an optimistic upper bound: it assumes 100% capture of all remaining circumstellar solids in +/- the configured Hill-radius zone.",
      "This does not calculate gas drag, capture trajectories, circumplanetary disk formation, radial redistribution, dust growth, moonlet collisions or migration.",
      "Satellite counts are resolution-dependent and are reported at several explicit minimum satellite masses; they are not a prediction of the actual moon population.",
      "Orbital packing uses circular, coplanar mutual-Hill spacing and a first-order 0.4(1-e) Hill stability boundary; resonances, oblateness, tides and long-term N-body evolution are not integrated.",
      "Already accreted pebbles are excluded: only the final live circumstellar dust surface-density profile is used, preventing double counting of solids incorporated into planets."
    ])
  });
}

function orbitalPackingCountFn(
  innerRadiusM: number,
  outerRadiusM: number,
  parentMassKg: number,
  satelliteMassKg: number,
  mutualHillSpacingFactor: number
): number {
  return orbitalPackingCount(innerRadiusM, outerRadiusM, parentMassKg,
    satelliteMassKg, mutualHillSpacingFactor);
}
