/**
 * PSFE — reduced-order circumplanetary disk supply and satellite formation.
 *
 * Uses the live circumstellar gas/solid profiles at disk dispersal. Material is
 * allocated once across overlapping planetary feeding zones, then a Hill-flow
 * capture/drag closure estimates the part circularized into each CPD.
 *
 * This is not radiation-hydrodynamics or a resolved pebble trajectory solver.
 */
import { DISK_G } from "./disk-model";
import type { DiskEvolutionSnapshot } from "./disk-evolution";
import {
  formSatellitesFromCircumplanetaryDisk,
  type SatelliteFormationSnapshot
} from "./satellite-formation";

const BOLTZMANN = 1.380649e-23;
const PROTON_MASS = 1.67262192369e-27;
const SQRT_TWO_PI = Math.sqrt(2 * Math.PI);

export interface CircumplanetaryParent {
  id: string;
  massKg: number;
  radiusM: number;
  semiMajorAxisM: number;
  eccentricity: number;
  satelliteBulkDensityKgM3?: number;
}

export interface CircumplanetarySatelliteSystemInput {
  stellarMassKg: number;
  meanMolecularWeight?: number;
  feedingZoneHillRadii?: number;
  radialEdgesM: readonly number[];
  gasSnapshot: DiskEvolutionSnapshot;
  planets: readonly CircumplanetaryParent[];
  diskLifetimeSeconds: number;
  minimumSatelliteMassKg?: number;
  /** Optional explicit sensitivity override. By default a bounded Stokes-coupling closure is used; it is not a substitute for resolved CPD hydrodynamics. */
  solidCaptureEfficiency?: number;
}

export interface CircumplanetarySatelliteSystem {
  parentId: string;
  status: "modeled" | "no-stable-circumplanetary-region" | "no-captured-solids";
  feedingZoneGasMassKg: number;
  feedingZoneSolidMassKg: number;
  meanIncomingStokesNumber: number;
  hillCaptureGeometryFraction: number;
  aerodynamicCaptureFraction: number;
  capturedGasMassKg: number;
  capturedSolidMassKg: number;
  circularizedSolidMassKg: number;
  uncircularizedSolidMassKg: number;
  satelliteCount: number;
  satellites: SatelliteFormationSnapshot["satellites"];
  formation: SatelliteFormationSnapshot | null;
  assumptions: readonly string[];
}

export interface CircumplanetarySatelliteSystemResult {
  status: "reduced-order-formation-not-long-term-survival";
  totalFeedingZoneSolidMassKg: number;
  totalCapturedSolidMassKg: number;
  totalSatelliteMassKg: number;
  satelliteCount: number;
  planets: readonly CircumplanetarySatelliteSystem[];
  caveats: readonly string[];
}

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(name + " must be finite and positive.");
  }
}

function aerodynamicCaptureEfficiency(stokesNumber: number): number {
  if (!(stokesNumber > 0)) return 0;
  // Bounded coupling window: tightly gas-locked grains follow the bypassing flow,
  // while weakly coupled particles receive too little drag during Hill passage.
  // This is a reduced-order closure, not a calibrated trajectory probability.
  return Math.min(1, 4 * stokesNumber / ((1 + stokesNumber) ** 2));
}

function annularMass(surfaceDensity: number, inner: number, outer: number): number {
  return outer > inner
    ? Math.PI * surfaceDensity * (outer * outer - inner * inner)
    : 0;
}

function nearestCell(edges: readonly number[], radiusM: number): number {
  if (radiusM <= edges[0]) return 0;
  if (radiusM >= edges[edges.length - 1]) return edges.length - 2;
  let low = 0;
  let high = edges.length - 1;
  while (low + 1 < high) {
    const middle = (low + high) >>> 1;
    if (edges[middle] <= radiusM) low = middle;
    else high = middle;
  }
  return low;
}

function makeAngularMomentumProfile(
  parentMassKg: number,
  hillRadiusM: number,
  innerRadiusM: number,
  outerRadiusM: number,
  solidMassKg: number,
  orbitalFrequencyPerSecond: number,
  cells = 96
): { radialEdgesM: number[]; solidSurfaceDensityKgM2: number[]; circularizedMassKg: number } {
  const radialEdgesM = Array.from({ length: cells + 1 }, (_, index) =>
    innerRadiusM * Math.pow(outerRadiusM / innerRadiusM, index / cells)
  );
  const annularMasses = new Array<number>(cells).fill(0);
  const samples = 4096;
  let circularizedMassKg = 0;
  for (let sample = 0; sample < samples; sample += 1) {
    // Uniform area sampling in the Hill cross-section: b = sqrt(u) R_H.
    const impactParameterM = hillRadiusM * Math.sqrt((sample + 0.5) / samples);
    const specificAngularMomentum = orbitalFrequencyPerSecond * impactParameterM ** 2;
    const circularizationRadiusM = specificAngularMomentum ** 2 /
      (DISK_G * parentMassKg);
    if (circularizationRadiusM < innerRadiusM || circularizationRadiusM >= outerRadiusM) continue;
    let low = 0;
    let high = cells;
    while (low + 1 < high) {
      const middle = (low + high) >>> 1;
      if (radialEdgesM[middle] <= circularizationRadiusM) low = middle;
      else high = middle;
    }
    annularMasses[low] += solidMassKg / samples;
    circularizedMassKg += solidMassKg / samples;
  }
  const solidSurfaceDensityKgM2 = annularMasses.map((mass, index) => {
    const area = Math.PI * (radialEdgesM[index + 1] ** 2 - radialEdgesM[index] ** 2);
    return mass / area;
  });
  return { radialEdgesM, solidSurfaceDensityKgM2, circularizedMassKg };
}

/**
 * Forms a CPD for every planet from the live nebular reservoir. Overlapping
 * feeding zones share each circumstellar cell proportionally; no cell is
 * counted twice. The angular-momentum profile is generated from Hill-shear
 * impact parameters rather than prescribed Gaussian moon-forming peaks.
 */
export function formCircumplanetarySatelliteSystems(
  input: CircumplanetarySatelliteSystemInput
): CircumplanetarySatelliteSystemResult {
  positive(input.stellarMassKg, "stellarMassKg");
  positive(input.diskLifetimeSeconds, "diskLifetimeSeconds");
  const meanMolecularWeight = input.meanMolecularWeight ?? 2.34;
  const feedingZoneHillRadii = input.feedingZoneHillRadii ?? 2.5;
  const solidCaptureEfficiency = input.solidCaptureEfficiency;
  if (solidCaptureEfficiency !== undefined &&
      (!Number.isFinite(solidCaptureEfficiency) || solidCaptureEfficiency < 0 || solidCaptureEfficiency > 1)) {
    throw new RangeError("solidCaptureEfficiency must be between 0 and 1.");
  }
  positive(meanMolecularWeight, "meanMolecularWeight");
  positive(feedingZoneHillRadii, "feedingZoneHillRadii");
  const edges = input.radialEdgesM;
  const gas = input.gasSnapshot.gasSurfaceDensityKgM2;
  const dust = input.gasSnapshot.dustSurfaceDensityKgM2;
  const temperatures = input.gasSnapshot.temperatureK;
  const stokes = input.gasSnapshot.dustStokesNumber;
  stokes.forEach((value, index) => {
    if (!Number.isFinite(value) || value < 0) {
      throw new RangeError(`dustStokesNumber[${index}] must be finite and non-negative.`);
    }
  });
  if (edges.length < 2 || gas.length !== edges.length - 1 ||
      dust.length !== edges.length - 1 || temperatures.length !== gas.length ||
      stokes.length !== gas.length) {
    throw new RangeError("Circumstellar disk profiles must match the radial grid.");
  }

  const parents = input.planets.map(parent => {
    positive(parent.massKg, parent.id + ".massKg");
    positive(parent.radiusM, parent.id + ".radiusM");
    positive(parent.semiMajorAxisM, parent.id + ".semiMajorAxisM");
    if (!Number.isFinite(parent.eccentricity) || parent.eccentricity < 0 || parent.eccentricity >= 1) {
      throw new RangeError(parent.id + ".eccentricity must be in [0, 1).");
    }
    const hillRadiusM = parent.semiMajorAxisM *
      Math.cbrt(parent.massKg / (3 * input.stellarMassKg));
    const halfWidthM = feedingZoneHillRadii * hillRadiusM;
    return {
      ...parent,
      hillRadiusM,
      zoneInnerM: Math.max(edges[0], parent.semiMajorAxisM - halfWidthM),
      zoneOuterM: Math.min(edges[edges.length - 1], parent.semiMajorAxisM + halfWidthM),
      gasMassKg: 0,
      solidMassKg: 0,
      stokesWeightedMassKg: 0
    };
  });

  // Allocate each circumstellar annulus among all overlapping feeding zones.
  for (let cell = 0; cell < gas.length; cell += 1) {
    const cellInner = edges[cell];
    const cellOuter = edges[cell + 1];
    const contributors = parents.map((parent, index) => {
      const inner = Math.max(cellInner, parent.zoneInnerM);
      const outer = Math.min(cellOuter, parent.zoneOuterM);
      if (outer <= inner) return null;
      const centre = 0.5 * (inner + outer);
      const normalizedDistance = Math.abs(centre - parent.semiMajorAxisM) /
        Math.max(parent.hillRadiusM * feedingZoneHillRadii, 1);
      return { index, overlap: annularMass(1, inner, outer), weight: Math.max(0, 1 - normalizedDistance) };
    }).filter((value): value is { index: number; overlap: number; weight: number } =>
      value !== null && value.weight > 0
    );
    const weightedOverlapTotal = contributors.reduce((sum, item) => sum + item.overlap * item.weight, 0);
    if (weightedOverlapTotal <= 0) continue;
    const cellArea = annularMass(1, cellInner, cellOuter);
    for (const item of contributors) {
      // Shared feeding zones may overlap beyond one cell; normalize against the
      // larger of the physical cell area and total weighted overlap to conserve mass.
      const fraction = (item.overlap * item.weight) / Math.max(cellArea, weightedOverlapTotal);
      const parent = parents[item.index];
      parent.gasMassKg += annularMass(gas[cell], cellInner, cellOuter) *
        (item.overlap / annularMass(1, cellInner, cellOuter)) * fraction;
      const allocatedSolidMassKg = annularMass(dust[cell], cellInner, cellOuter) *
        (item.overlap / annularMass(1, cellInner, cellOuter)) * fraction;
      parent.solidMassKg += allocatedSolidMassKg;
      parent.stokesWeightedMassKg += allocatedSolidMassKg * stokes[cell];
    }
  }

  const systems = parents.map(parent => {
    const cell = nearestCell(edges, parent.semiMajorAxisM);
    const orbitalFrequency = Math.sqrt(
      DISK_G * input.stellarMassKg / parent.semiMajorAxisM ** 3
    );
    const soundSpeed = Math.sqrt(
      BOLTZMANN * temperatures[cell] / (meanMolecularWeight * PROTON_MASS)
    );
    const scaleHeight = soundSpeed / orbitalFrequency;
    const geometryFraction = Math.min(1, parent.hillRadiusM / (SQRT_TWO_PI * scaleHeight));
    const meanIncomingStokesNumber = parent.solidMassKg > 0
      ? parent.stokesWeightedMassKg / parent.solidMassKg
      : 0;
    // The incoming circumstellar Stokes number supplies a bounded first-order
    // coupling estimate. A future CPD flow/trajectory solver must replace this closure.
    const dragFraction = solidCaptureEfficiency ??
      aerodynamicCaptureEfficiency(meanIncomingStokesNumber);
    const capturedGasMassKg = parent.gasMassKg * geometryFraction;
    const capturedSolidMassKg = parent.solidMassKg * geometryFraction * dragFraction;
    const satelliteDensity = parent.satelliteBulkDensityKgM3 ??
      (input.gasSnapshot.waterSnowLineRadiusM !== null &&
       parent.semiMajorAxisM > input.gasSnapshot.waterSnowLineRadiusM ? 1_800 : 3_000);
    const parentDensity = parent.massKg / ((4 / 3) * Math.PI * parent.radiusM ** 3);
    const roche = 2.44 * parent.radiusM * Math.cbrt(parentDensity / satelliteDensity);
    const stableOuter = 0.35 * parent.hillRadiusM * (1 - parent.eccentricity);
    const inner = Math.max(1.05 * parent.radiusM, 1.02 * roche);
    const outer = Math.min(stableOuter, parent.hillRadiusM / 3);
    if (!(outer > inner) || capturedSolidMassKg <= 0) {
      return Object.freeze({
        parentId: parent.id,
        status: outer > inner ? "no-captured-solids" as const : "no-stable-circumplanetary-region" as const,
        feedingZoneGasMassKg: parent.gasMassKg,
        feedingZoneSolidMassKg: parent.solidMassKg,
        meanIncomingStokesNumber,
        hillCaptureGeometryFraction: geometryFraction,
        aerodynamicCaptureFraction: dragFraction,
        capturedGasMassKg,
        capturedSolidMassKg,
        circularizedSolidMassKg: 0,
        uncircularizedSolidMassKg: capturedSolidMassKg,
        satelliteCount: 0,
        satellites: Object.freeze([]),
        formation: null,
        assumptions: Object.freeze([
          "No satellite count is inferred when the stable CPD region or captured solid reservoir is absent.",
          "Aerodynamic capture uses a bounded Stokes-coupling closure; it is not a resolved CPD trajectory calculation."
        ])
      });
    }
    const profile = makeAngularMomentumProfile(
      parent.massKg, parent.hillRadiusM, inner, outer, capturedSolidMassKg, orbitalFrequency
    );
    if (profile.circularizedMassKg <= 0) {
      return Object.freeze({
        parentId: parent.id,
        status: "no-captured-solids" as const,
        feedingZoneGasMassKg: parent.gasMassKg,
        feedingZoneSolidMassKg: parent.solidMassKg,
        meanIncomingStokesNumber,
        hillCaptureGeometryFraction: geometryFraction,
        aerodynamicCaptureFraction: dragFraction,
        capturedGasMassKg,
        capturedSolidMassKg,
        circularizedSolidMassKg: 0,
        uncircularizedSolidMassKg: capturedSolidMassKg,
        satelliteCount: 0,
        satellites: Object.freeze([]),
        formation: null,
        assumptions: Object.freeze([
          "Captured solids circularize inside the Roche limit or outside the adopted stable CPD boundary.",
          "Aerodynamic capture uses a bounded Stokes-coupling closure; it is not a resolved CPD trajectory calculation."
        ])
      });
    }
    const formation = formSatellitesFromCircumplanetaryDisk({
      id: parent.id,
      parentMassKg: parent.massKg,
      parentRadiusM: parent.radiusM,
      parentSemiMajorAxisM: parent.semiMajorAxisM,
      stellarMassKg: input.stellarMassKg,
      satelliteBulkDensityKgM3: satelliteDensity,
      radialEdgesM: profile.radialEdgesM,
      solidSurfaceDensityKgM2: profile.solidSurfaceDensityKgM2,
      diskLifetimeSeconds: input.diskLifetimeSeconds,
      evolutionDurationSeconds: input.diskLifetimeSeconds,
      satelliteAccretionEfficiency: 0.35,
      minimumSatelliteMassKg: input.minimumSatelliteMassKg ?? 1e16,
      mutualHillSpacingFactor: 5
    });
    return Object.freeze({
      parentId: parent.id,
      status: formation.satellites.length > 0 ? "modeled" as const : "no-captured-solids" as const,
      feedingZoneGasMassKg: parent.gasMassKg,
      feedingZoneSolidMassKg: parent.solidMassKg,
      meanIncomingStokesNumber,
      hillCaptureGeometryFraction: geometryFraction,
      aerodynamicCaptureFraction: dragFraction,
      capturedGasMassKg,
      capturedSolidMassKg,
      circularizedSolidMassKg: profile.circularizedMassKg,
      uncircularizedSolidMassKg: capturedSolidMassKg - profile.circularizedMassKg,
      satelliteCount: formation.satellites.length,
      satellites: formation.satellites,
      formation,
      assumptions: Object.freeze([
        "Hill-cross-section geometry and a bounded Stokes-coupling capture closure are used; the closure is provisional until CPD gas flow and particle trajectories are resolved.",
        "Circularization radii are derived from Hill-shear specific angular momentum, not from prescribed radial peaks.",
        "Satellite embryos use the existing annular oligarchic proxy; mutual collisions, resonances, tides and long-term survival are not yet integrated."
      ])
    });
  });

  const totalFeedingZoneSolidMassKg = systems.reduce((sum, item) => sum + item.feedingZoneSolidMassKg, 0);
  const totalCapturedSolidMassKg = systems.reduce((sum, item) => sum + item.capturedSolidMassKg, 0);
  const totalSatelliteMassKg = systems.reduce((sum, item) =>
    sum + item.satellites.reduce((mass, moon) => mass + moon.massKg, 0), 0);
  return Object.freeze({
    status: "reduced-order-formation-not-long-term-survival",
    totalFeedingZoneSolidMassKg,
    totalCapturedSolidMassKg,
    totalSatelliteMassKg,
    satelliteCount: systems.reduce((sum, item) => sum + item.satelliteCount, 0),
    planets: Object.freeze(systems),
    caveats: Object.freeze([
      "This is a reduced-order satellite-formation calculation, not a measured real-world moon count or a full hydrodynamic/N-body simulation.",
      "The CPD supply is limited to residual circumstellar gas and solids at the end of the modeled nebular evolution; solids already accreted by planets/planetesimals are excluded.",
      "The Hill-cross-section and drag closure is an approximation. The model does not yet resolve pebble trajectories, CPD viscosity, dust fragmentation, moon-moon collisions, tidal evolution or billion-year stability."
    ])
  });
}
