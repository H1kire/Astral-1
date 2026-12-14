/**
 * PSFE — Stage 10D-1: pebble accretion onto planetary embryos.
 * Deterministic, finite-reservoir Hill accretion with a pebble-isolation barrier.
 */
import {
  BOLTZMANN,
  DISK_G,
  PROTON_MASS,
  ProtoplanetaryDisk
} from "./disk-model";
import {
  ProtoplanetaryDiskEvolution,
  type DiskDustAccretionRequest,
  type DiskEvolutionSnapshot
} from "./disk-evolution";
import type { DustGrowthSnapshot } from "./dust-growth";
import type { FormedEmbryo } from "./embryo-accretion";

const EARTH_MASS_KG = 5.9722e24;
const DEFAULT_MAXIMUM_SUBSTEPS = 256;

export interface PebbleAccretionOptions {
  maximumSubsteps?: number;
  feedingZoneHillRadii?: number;
  minimumStokesNumber?: number;
}
export interface PebbleAccretionBodyResult extends FormedEmbryo {
  initialMassKg: number;
  pebbleAccretedMassKg: number;
  pebbleIsolationMassKg: number;
  finalStokesNumber: number;
  finalPebbleAccretionRateKgPerSecond: number;
}
export interface PebbleAccretionResult {
  elapsedTimeSeconds: number;
  stepCount: number;
  initialPebbleMassKg: number;
  remainingPebbleMassKg: number;
  totalAccretedPebbleMassKg: number;
  massConservationErrorKg: number;
  diskDustMassConservationErrorKg: number;
  bodies: readonly PebbleAccretionBodyResult[];
  caveats: readonly string[];
}
interface MutableBody {
  source: FormedEmbryo;
  massKg: number;
  pebbleAccretedMassKg: number;
  pebbleIsolationMassKg: number;
  stokesNumber: number;
  accretionRateKgPerSecond: number;
  unperturbedPressureGradient: number;
}
function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${name} must be finite and positive.`);
  }
}
function cellForRadius(edges: readonly number[], radiusM: number): number {
  if (radiusM < edges[0] || radiusM > edges[edges.length - 1]) {
    throw new RangeError("Embryo orbit must lie inside the modeled disk.");
  }
  for (let i = 0; i < edges.length - 1; i += 1) {
    if (radiusM >= edges[i] && radiusM < edges[i + 1]) return i;
  }
  return edges.length - 2;
}
function cellArea(innerM: number, outerM: number): number {
  return Math.PI * (outerM * outerM - innerM * innerM);
}
function pebbleIsolationMassKg(
  aspectRatio: number,
  alphaViscosity: number,
  pressureGradient: number
): number {
  // Bitsch et al. fit is calibrated for alpha around 1e-4–1e-2.
  const alphaFit = Math.min(1e-2, Math.max(1e-4, alphaViscosity));
  const alphaLogRatio = Math.log10(1e-3) / Math.log10(alphaFit);
  const alphaFactor = 0.34 * alphaLogRatio ** 4 + 0.66;
  const pressureFactor = Math.min(1.5,
    Math.max(0.05, 1 - (pressureGradient + 2.5) / 6));
  return 25 * alphaFactor * pressureFactor *
    (aspectRatio / 0.05) ** 3 * EARTH_MASS_KG;
}
function accretionRateKgPerSecond(
  bodyMassKg: number,
  semiMajorAxisM: number,
  stokesNumber: number,
  pebbleSurfaceDensityKgM2: number,
  temperatureK: number,
  unperturbedPressureGradient: number,
  disk: ProtoplanetaryDisk
): { rateKgPerSecond: number; isolationMassKg: number; hillRadiusM: number } {
  const soundSpeed = Math.sqrt(BOLTZMANN * temperatureK /
    (disk.input.meanMolecularWeight * PROTON_MASS));
  const omega = Math.sqrt(DISK_G * disk.input.stellarMassKg / semiMajorAxisM ** 3);
  const scaleHeight = soundSpeed / omega;
  const aspectRatio = scaleHeight / semiMajorAxisM;
  const isolationMassKg = pebbleIsolationMassKg(
    aspectRatio, disk.input.alphaViscosity, unperturbedPressureGradient
  );
  const hillRadiusM = semiMajorAxisM *
    Math.cbrt(bodyMassKg / (3 * disk.input.stellarMassKg));
  if (pebbleSurfaceDensityKgM2 <= 0 || bodyMassKg >= isolationMassKg || stokesNumber <= 0) {
    return { rateKgPerSecond: 0, isolationMassKg, hillRadiusM };
  }
  const pebbleScaleHeight = scaleHeight * Math.sqrt(
    disk.input.alphaViscosity / (disk.input.alphaViscosity + stokesNumber)
  );
  const rate2D = 2 * (stokesNumber / 0.1) ** (2 / 3) *
    omega * hillRadiusM ** 2 * pebbleSurfaceDensityKgM2;
  const threeDimensionalFactor = Math.min(1,
    hillRadiusM / (Math.sqrt(2 * Math.PI) * pebbleScaleHeight));
  return {
    rateKgPerSecond: rate2D * threeDimensionalFactor,
    isolationMassKg,
    hillRadiusM
  };
}

export interface PebbleCouplingBodyState {
  id: string;
  semiMajorAxisM: number;
  coreMassKg: number;
}
export interface PebbleAccretionStepPlan {
  requests: readonly DiskDustAccretionRequest[];
  requestOwners: readonly { requestId: string; bodyId: string }[];
  diagnostics: readonly {
    bodyId: string;
    pebbleIsolationMassKg: number;
    stokesNumber: number;
    accretionRateKgPerSecond: number;
  }[];
}

/** Builds simultaneous per-annulus pebble demands for one disk/planet interval. */
export function createPebbleAccretionRequests(
  disk: ProtoplanetaryDisk,
  snapshot: DiskEvolutionSnapshot,
  growth: DustGrowthSnapshot,
  bodies: readonly PebbleCouplingBodyState[],
  durationSeconds: number,
  options: Pick<PebbleAccretionOptions, "feedingZoneHillRadii" | "minimumStokesNumber"> = {}
): PebbleAccretionStepPlan {
  positive(durationSeconds, "durationSeconds");
  const feedingZoneHillRadii = options.feedingZoneHillRadii ?? 2.5;
  const minimumStokesNumber = options.minimumStokesNumber ?? 1e-5;
  positive(feedingZoneHillRadii, "feedingZoneHillRadii");
  positive(minimumStokesNumber, "minimumStokesNumber");
  const edges = disk.summary.radialGrid;
  const n = edges.length - 1;
  if (growth.particleStokesNumber.length !== n ||
      snapshot.dustSurfaceDensityKgM2.length !== n ||
      snapshot.temperatureK.length !== n) {
    throw new RangeError("Pebble-coupling inputs must match the disk radial grid.");
  }
  const ids = new Set<string>();
  const requests: DiskDustAccretionRequest[] = [];
  const requestOwners: { requestId: string; bodyId: string }[] = [];
  const diagnostics: {
    bodyId: string;
    pebbleIsolationMassKg: number;
    stokesNumber: number;
    accretionRateKgPerSecond: number;
  }[] = [];

  for (const body of bodies) {
    if (!body.id.trim() || ids.has(body.id)) {
      throw new RangeError("Pebble-coupling body IDs must be non-empty and unique.");
    }
    ids.add(body.id);
    positive(body.coreMassKg, `${body.id}.coreMassKg`);
    positive(body.semiMajorAxisM, `${body.id}.semiMajorAxisM`);
    const cellIndex = cellForRadius(edges, body.semiMajorAxisM);
    const stokesNumber = growth.particleStokesNumber[cellIndex];
    const local = accretionRateKgPerSecond(
      body.coreMassKg,
      body.semiMajorAxisM,
      stokesNumber,
      snapshot.dustSurfaceDensityKgM2[cellIndex],
      snapshot.temperatureK[cellIndex],
      disk.stateAt(body.semiMajorAxisM).pressureGradient,
      disk
    );
    const rateKgPerSecond = stokesNumber >= minimumStokesNumber
      ? local.rateKgPerSecond
      : 0;
    diagnostics.push({
      bodyId: body.id,
      pebbleIsolationMassKg: local.isolationMassKg,
      stokesNumber,
      accretionRateKgPerSecond: rateKgPerSecond
    });
    const isolationRoomKg = Math.max(0, local.isolationMassKg - body.coreMassKg);
    const requestedMassKg = Math.min(isolationRoomKg, rateKgPerSecond * durationSeconds);
    if (requestedMassKg <= 0 || local.hillRadiusM <= 0) continue;

    const halfWidthM = Math.max(
      feedingZoneHillRadii * local.hillRadiusM,
      0.5 * (edges[cellIndex + 1] - edges[cellIndex])
    );
    const weights: { index: number; weight: number }[] = [];
    let weightSum = 0;
    for (let index = 0; index < n; index += 1) {
      const distance = Math.abs(Math.sqrt(edges[index] * edges[index + 1]) -
        body.semiMajorAxisM);
      if (distance > halfWidthM) continue;
      const sigma = Math.max(halfWidthM * 0.5, 1);
      const weight = Math.exp(-0.5 * (distance / sigma) ** 2) *
        cellArea(edges[index], edges[index + 1]);
      if (weight <= 0) continue;
      weights.push({ index, weight });
      weightSum += weight;
    }
    if (weights.length === 0 || weightSum <= 0) {
      weights.push({ index: cellIndex, weight: 1 });
      weightSum = 1;
    }
    for (const item of weights) {
      const requestId = `pebble:${body.id}:${item.index}`;
      requests.push({
        id: requestId,
        cellIndex: item.index,
        requestedMassKg: requestedMassKg * item.weight / weightSum
      });
      requestOwners.push({ requestId, bodyId: body.id });
    }
  }
  return Object.freeze({
    requests: Object.freeze(requests),
    requestOwners: Object.freeze(requestOwners.map(item => Object.freeze(item))),
    diagnostics: Object.freeze(diagnostics.map(item => Object.freeze(item)))
  });
}

/**
 * Standalone validation pass for the pebble kernel. The production engine
 * uses createPebbleAccretionRequests inside the concurrent gas/dust coupling loop.
 * Accretes pebbles from the live dust inventory over bounded intervals.
 * The gas/dust disk is not advanced here; the caller runs gas coupling over
 * the same remaining disk lifetime after this operator-split solid-growth pass.
 */
export function evolvePebbleAccretion(
  disk: ProtoplanetaryDisk,
  diskEvolution: ProtoplanetaryDiskEvolution,
  growth: DustGrowthSnapshot,
  embryos: readonly FormedEmbryo[],
  durationSeconds: number,
  options: PebbleAccretionOptions = {}
): PebbleAccretionResult {
  positive(durationSeconds, "durationSeconds");
  if (diskEvolution.disk !== disk) {
    throw new RangeError("Disk evolution instance must belong to the supplied disk.");
  }
  const maximumSubsteps = options.maximumSubsteps ?? DEFAULT_MAXIMUM_SUBSTEPS;
  const feedingZoneHillRadii = options.feedingZoneHillRadii ?? 2.5;
  const minimumStokesNumber = options.minimumStokesNumber ?? 1e-5;
  positive(maximumSubsteps, "maximumSubsteps");
  positive(feedingZoneHillRadii, "feedingZoneHillRadii");
  positive(minimumStokesNumber, "minimumStokesNumber");
  if (!Number.isInteger(maximumSubsteps)) {
    throw new RangeError("maximumSubsteps must be an integer.");
  }
  if (embryos.length === 0) throw new RangeError("At least one embryo is required.");
  const edges = disk.summary.radialGrid;
  const n = edges.length - 1;
  if (growth.particleStokesNumber.length !== n ||
      growth.gasSurfaceDensityKgM2.length !== n ||
      growth.pressureGradient.length !== n) {
    throw new RangeError("Dust growth snapshot must match the 128-cell disk grid.");
  }
  const ids = new Set<string>();
  const states: MutableBody[] = embryos.map(body => {
    if (!body.id.trim() || ids.has(body.id)) {
      throw new RangeError("Pebble-accretion embryo IDs must be non-empty and unique.");
    }
    ids.add(body.id);
    positive(body.massKg, `${body.id}.massKg`);
    positive(body.semiMajorAxisM, `${body.id}.semiMajorAxisM`);
    cellForRadius(edges, body.semiMajorAxisM);
    return {
      source: body,
      massKg: body.massKg,
      pebbleAccretedMassKg: 0,
      pebbleIsolationMassKg: 0,
      stokesNumber: 0,
      accretionRateKgPerSecond: 0,
      unperturbedPressureGradient: disk.stateAt(body.semiMajorAxisM).pressureGradient
    };
  });

  const initialSnapshot = diskEvolution.snapshot();
  const initialPebbleMassKg = initialSnapshot.dustMassKg;
  const stepCount = maximumSubsteps;
  const dt = durationSeconds / stepCount;

  for (let step = 0; step < stepCount; step += 1) {
    const snapshot: DiskEvolutionSnapshot = diskEvolution.snapshot();
    const requests: DiskDustAccretionRequest[] = [];
    const requestOwners = new Map<string, number>();

    for (let bodyIndex = 0; bodyIndex < states.length; bodyIndex += 1) {
      const state = states[bodyIndex];
      const cellIndex = cellForRadius(edges, state.source.semiMajorAxisM);
      const stokesNumber = growth.particleStokesNumber[cellIndex];
      state.stokesNumber = stokesNumber;
      const local = accretionRateKgPerSecond(
        state.massKg,
        state.source.semiMajorAxisM,
        stokesNumber,
        snapshot.dustSurfaceDensityKgM2[cellIndex],
        snapshot.temperatureK[cellIndex],
        state.unperturbedPressureGradient,
        disk
      );
      state.pebbleIsolationMassKg = local.isolationMassKg;
      state.accretionRateKgPerSecond = local.rateKgPerSecond;
      const isolationRoomKg = Math.max(0, local.isolationMassKg - state.massKg);
      const requestedMassKg = Math.min(isolationRoomKg, local.rateKgPerSecond * dt);
      if (requestedMassKg <= 0 || local.hillRadiusM <= 0) continue;

      const halfWidthM = Math.max(
        feedingZoneHillRadii * local.hillRadiusM,
        0.5 * (edges[cellIndex + 1] - edges[cellIndex])
      );
      const weights: { index: number; weight: number }[] = [];
      let weightSum = 0;
      for (let i = 0; i < n; i += 1) {
        const distance = Math.abs(Math.sqrt(edges[i] * edges[i + 1]) -
          state.source.semiMajorAxisM);
        if (distance > halfWidthM) continue;
        const sigma = Math.max(halfWidthM * 0.5, 1);
        const weight = Math.exp(-0.5 * (distance / sigma) ** 2) *
          cellArea(edges[i], edges[i + 1]);
        if (weight <= 0) continue;
        weights.push({ index: i, weight });
        weightSum += weight;
      }
      if (weights.length === 0 || weightSum <= 0) {
        weights.push({ index: cellIndex, weight: 1 });
        weightSum = 1;
      }
      for (const item of weights) {
        const id = `${state.source.id}@${item.index}`;
        requests.push({
          id,
          cellIndex: item.index,
          requestedMassKg: requestedMassKg * item.weight / weightSum
        });
        requestOwners.set(id, bodyIndex);
      }
    }

    const allocation = diskEvolution.accreteDustAtCells(requests);
    const gained = new Array<number>(states.length).fill(0);
    for (const item of allocation.allocations) {
      const owner = requestOwners.get(item.id);
      if (owner !== undefined) gained[owner] += item.accretedMassKg;
    }
    for (let index = 0; index < states.length; index += 1) {
      states[index].massKg += gained[index];
      states[index].pebbleAccretedMassKg += gained[index];
    }
  }

  const finalSnapshot = diskEvolution.snapshot();
  const totalAccretedPebbleMassKg = states.reduce((sum, state) =>
    sum + state.pebbleAccretedMassKg, 0);
  const massConservationErrorKg = initialPebbleMassKg -
    finalSnapshot.dustMassKg - totalAccretedPebbleMassKg;
  const bodies: PebbleAccretionBodyResult[] = states.map(state => {
    const radiusScale = Math.cbrt(state.massKg / state.source.massKg);
    return Object.freeze({
      ...state.source,
      initialMassKg: state.source.massKg,
      massKg: state.massKg,
      physicalRadiusM: state.source.physicalRadiusM * radiusScale,
      pebbleAccretedMassKg: state.pebbleAccretedMassKg,
      pebbleIsolationMassKg: state.pebbleIsolationMassKg,
      finalStokesNumber: state.stokesNumber,
      finalPebbleAccretionRateKgPerSecond: state.accretionRateKgPerSecond
    });
  });
  return Object.freeze({
    elapsedTimeSeconds: durationSeconds,
    stepCount,
    initialPebbleMassKg,
    remainingPebbleMassKg: finalSnapshot.dustMassKg,
    totalAccretedPebbleMassKg,
    massConservationErrorKg,
    diskDustMassConservationErrorKg: diskEvolution.summary.dustMassConservationErrorKg,
    bodies: Object.freeze(bodies),
    caveats: Object.freeze([
      "Pebble accretion uses local 3D Hill-regime capture with a Bitsch-style pebble-isolation barrier; it is an analytic prescription, not resolved particle trajectories.",
      "The representative Stokes number is inherited from the Stage 3 growth snapshot and is held fixed during this bounded accretion pass.",
      "The dust reservoir is removed conservatively from live annuli, but radial pebble drift is not re-integrated while embryos accrete; Stage 2 already supplied the preceding disk-drift state.",
      "Pebble isolation mass uses a calibrated fit with alpha clamped to its documented 1e-4–1e-2 range and a bounded local pressure-gradient factor.",
      "Pebble accretion and gas accretion are operator-split over the same remaining disk lifetime; this is not a simultaneous multi-fluid hydrodynamic solve."
    ])
  });
}
