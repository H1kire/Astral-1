/**
 * PSFE — Stage 10C-2: time-resolved disk/planet gas coupling.
 * Deterministic operator-split coupling; SI units throughout.
 */
import {
  BOLTZMANN,
  DISK_G,
  PROTON_MASS,
  ProtoplanetaryDisk
} from "./disk-model";
import {
  ProtoplanetaryDiskEvolution,
  type DiskEvolutionSnapshot
} from "./disk-evolution";
import type { DustGrowthSnapshot } from "./dust-growth";
import { createPebbleAccretionRequests } from "./pebble-accretion";
import {
  evolveOrbitalMigration,
  type ActiveMigrationResonance,
  type MigrationTrap,
  type MigrationRegime,
  type ResonanceCapture
} from "./migration-engine";

export interface CoupledGasAccretionBody {
  id: string;
  semiMajorAxisM: number;
  coreMassKg: number;
  initialEnvelopeMassKg?: number;
  kelvinHelmholtzTimescaleSeconds: number;
  maximumEnvelopeToCoreMassRatio?: number;
  eccentricity?: number;
  inclinationRad?: number;
}
export interface DiskPlanetGasCouplingOptions {
  durationSeconds: number;
  couplingStepSeconds: number;
  maximumCouplingSteps?: number;
  globalFlowBudgetFraction?: number;
  gasSupplyMode?: "local-annulus" | "shared-throughput";
  runawayAccretionExponent?: number;
  pebbleGrowthSnapshot?: DustGrowthSnapshot;
  pebbleFeedingZoneHillRadii?: number;
  minimumPebbleStokesNumber?: number;
  enableOrbitalMigration?: boolean;
  migrationTraps?: readonly MigrationTrap[];
  enableResonanceCapture?: boolean;
  resonanceCaptureWindow?: number;
}
export interface CoupledGasAccretionBodyResult {
  id: string;
  initialCoreMassKg: number;
  coreMassKg: number;
  pebbleAccretedMassKg: number;
  pebbleIsolationMassKg: number;
  finalStokesNumber: number;
  finalPebbleAccretionRateKgPerSecond: number;
  initialEnvelopeMassKg: number;
  finalEnvelopeMassKg: number;
  capturedGasMassKg: number;
  maximumEnvelopeMassKg: number;
  finalGapSupplyReductionFactor: number;
  finalMachida3DRateKgPerSecond: number;
  finalMachida2DRateKgPerSecond: number;
  finalDiskSupplyLimitKgPerSecond: number;
  finalAccretionRateKgPerSecond: number;
  initialSemiMajorAxisM: number;
  finalSemiMajorAxisM: number;
  netMigrationM: number;
  finalMigrationRegime: MigrationRegime;
  finalMigrationRateMPerSecond: number;
  finalMigrationTimescaleSeconds: number;
  finalLocalGasFraction: number;
  finalKelvinHelmholtzTimescaleSeconds: number;
  finalRunawayAccretionFactor: number;
}
export interface DiskPlanetGasCouplingResult {
  elapsedTimeSeconds: number;
  stepCount: number;
  initialDiskGasMassKg: number;
  finalDiskGasMassKg: number;
  capturedGasMassKg: number;
  globalDiskFlowBudgetKg: number;
  globalFlowRequestedMassKg: number;
  globalFlowRejectedDemandKg: number;
  globalFlowLimitedStepCount: number;
  gasSupplyMode: "local-annulus" | "shared-throughput";
  initialDiskDustMassKg: number;
  finalDiskDustMassKg: number;
  capturedPebbleMassKg: number;
  dustMassConservationErrorKg: number;
  gasMassConservationErrorKg: number;
  peakInwardDiskFlowRateKgPerSecond: number;
  releasedResonanceLockCount: number;
  migrationSubstepCount: number;
  migrationAngularMomentumChangeKgM2PerSecond: number;
  migrationResonanceCaptures: readonly ResonanceCapture[];
  activeMigrationResonances: readonly ActiveMigrationResonance[];
  migrationHistory: readonly {
    elapsedTimeSeconds: number;
    semiMajorAxesM: readonly number[];
    localGasFractions: readonly number[];
    activeResonances: readonly ActiveMigrationResonance[];
  }[];
  bodies: readonly CoupledGasAccretionBodyResult[];
  finalDiskSnapshot: DiskEvolutionSnapshot;
  caveats: readonly string[];
}

export function retainRadiallyOrderedResonances(
  resonances: readonly ActiveMigrationResonance[],
  bodies: readonly { id: string; semiMajorAxisM: number }[]
): { resonances: readonly ActiveMigrationResonance[]; releasedCount: number } {
  const axes = new Map(bodies.map(body => [body.id, body.semiMajorAxisM] as const));
  const retained: ActiveMigrationResonance[] = [];
  let releasedCount = 0;
  for (const resonance of resonances) {
    const innerAxis = axes.get(resonance.innerBodyId);
    const outerAxis = axes.get(resonance.outerBodyId);
    if (innerAxis !== undefined && outerAxis !== undefined && innerAxis < outerAxis) {
      retained.push(resonance);
    } else {
      releasedCount += 1;
    }
  }
  return { resonances: Object.freeze(retained), releasedCount };
}

const DEFAULT_MAXIMUM_STEPS = 20_000;

/** Shared envelope ceiling used by disk capture and post-disk atmosphere evolution. */
export const MAXIMUM_ENVELOPE_TO_CORE_MASS_RATIO = 20;

export const MINIMUM_KELVIN_HELMHOLTZ_TIMESCALE_SECONDS =
  1e4 * 365.25 * 24 * 60 * 60;

/**
 * Envelope self-gravity accelerates Kelvin–Helmholtz contraction as the
 * envelope approaches and exceeds the core mass.
 */
export function calculateRunawayAccretionFactor(
  envelopeMassKg: number,
  coreMassKg: number,
  exponent = 2
): number {
  positive(coreMassKg, "coreMassKg");
  nonNegative(envelopeMassKg, "envelopeMassKg");
  nonNegative(exponent, "exponent");
  return 1 / Math.pow(1 + envelopeMassKg / coreMassKg, exponent);
}

export function calculateKelvinHelmholtzTimescaleSeconds(
  baseTimescaleSeconds: number,
  initialCoreMassKg: number,
  currentCoreMassKg: number,
  envelopeMassKg: number,
  runawayExponent = 2
): number {
  positive(baseTimescaleSeconds, "baseTimescaleSeconds");
  positive(initialCoreMassKg, "initialCoreMassKg");
  positive(currentCoreMassKg, "currentCoreMassKg");
  const coreGrowthFactor = Math.pow(initialCoreMassKg / currentCoreMassKg, 3);
  const runawayFactor = calculateRunawayAccretionFactor(envelopeMassKg, currentCoreMassKg, runawayExponent);
  return Math.max(
    MINIMUM_KELVIN_HELMHOLTZ_TIMESCALE_SECONDS,
    baseTimescaleSeconds * coreGrowthFactor * runawayFactor
  );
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
function locateCell(edges: readonly number[], radiusM: number): number {
  if (radiusM < edges[0] || radiusM > edges[edges.length - 1]) {
    throw new RangeError("Planetary orbit must lie inside the modeled disk.");
  }
  for (let index = 0; index < edges.length - 1; index += 1) {
    if (radiusM >= edges[index] && radiusM < edges[index + 1]) return index;
  }
  return edges.length - 2;
}

function localSupplyRate(
  disk: ProtoplanetaryDisk,
  snapshot: DiskEvolutionSnapshot,
  body: CoupledGasAccretionBody,
  currentCoreMassKg: number,
  currentEnvelopeMassKg: number
): {
  rateKgPerSecond: number;
  gapReduction: number;
  machida3DRateKgPerSecond: number;
  machida2DRateKgPerSecond: number;
  diskSupplyLimitKgPerSecond: number;
} {
  const cell = locateCell(disk.summary.radialGrid, body.semiMajorAxisM);
  const temperatureK = snapshot.temperatureK[cell];
  const gasSurfaceDensityKgM2 = snapshot.gasSurfaceDensityKgM2[cell];
  if (gasSurfaceDensityKgM2 <= 0) {
    return {
      rateKgPerSecond: 0,
      gapReduction: 0,
      machida3DRateKgPerSecond: 0,
      machida2DRateKgPerSecond: 0,
      diskSupplyLimitKgPerSecond: 0
    };
  }

  const meanMolecularMassKg = disk.input.meanMolecularWeight * PROTON_MASS;
  const soundSpeedMPerSecond = Math.sqrt(BOLTZMANN * temperatureK / meanMolecularMassKg);
  const omegaPerSecond = Math.sqrt(
    DISK_G * disk.input.stellarMassKg / body.semiMajorAxisM ** 3
  );
  const scaleHeightM = soundSpeedMPerSecond / omegaPerSecond;
  const aspectRatio = scaleHeightM / body.semiMajorAxisM;
  const radialInwardFluxKgPerSecond = Math.max(0,
    0.5 * (
      snapshot.gasRadialFluxKgPerSecond[cell] +
      snapshot.gasRadialFluxKgPerSecond[cell + 1]
    )
  );

  const planetMassKg = currentCoreMassKg + currentEnvelopeMassKg;
  const massRatio = planetMassKg / disk.input.stellarMassKg;
  const gapParameter = massRatio ** 2 /
    (disk.input.alphaViscosity * Math.max(aspectRatio, 1e-6) ** 5);
  const gapReduction = 1 / (1 + 0.04 * gapParameter);
  const gapSurfaceDensityKgM2 = gasSurfaceDensityKgM2 * gapReduction;

  // Machida et al. (2010) 3D/2D accretion branches, using the depleted
  // surface density in the gap. The smaller branch is selected.
  const hillRadiusM = body.semiMajorAxisM * Math.cbrt(massRatio / 3);
  const hillToScaleHeight = hillRadiusM / scaleHeightM;
  const machida3DRateKgPerSecond = 0.83 * omegaPerSecond *
    gapSurfaceDensityKgM2 * scaleHeightM ** 2 *
    hillToScaleHeight ** 4.5;
  const machida2DRateKgPerSecond = 0.14 * omegaPerSecond *
    gapSurfaceDensityKgM2 * scaleHeightM ** 2;

  // Use the finite-volume inward mass flux through this annulus, not a
  // reconstructed 3πνΣ estimate. This is the same flux that advances the
  // disk cells and removes mass at the stellar boundary.
  const diskSupplyLimitKgPerSecond = radialInwardFluxKgPerSecond;
  return {
    rateKgPerSecond: Math.min(
      machida3DRateKgPerSecond,
      machida2DRateKgPerSecond,
      diskSupplyLimitKgPerSecond
    ),
    gapReduction,
    machida3DRateKgPerSecond,
    machida2DRateKgPerSecond,
    diskSupplyLimitKgPerSecond
  };
}

/**
 * Advances the gas disk and planetary envelopes in alternating intervals.
 * Gas transport is advanced first; then all planets request gas from the
 * current live profile, with same-annulus requests sharing finite gas fairly.
 */
export function evolveDiskPlanetGasCoupling(
  disk: ProtoplanetaryDisk,
  diskEvolution: ProtoplanetaryDiskEvolution,
  bodies: readonly CoupledGasAccretionBody[],
  options: DiskPlanetGasCouplingOptions
): DiskPlanetGasCouplingResult {
  positive(options.durationSeconds, "durationSeconds");
  positive(options.couplingStepSeconds, "couplingStepSeconds");
  const globalFlowBudgetFraction = options.globalFlowBudgetFraction ?? 1;
  const runawayAccretionExponent = options.runawayAccretionExponent ?? 0;
  nonNegative(runawayAccretionExponent, "runawayAccretionExponent");
  const gasSupplyMode = options.gasSupplyMode ?? "local-annulus";
  if (gasSupplyMode !== "local-annulus" && gasSupplyMode !== "shared-throughput") {
    throw new RangeError("gasSupplyMode must be local-annulus or shared-throughput.");
  }
  positive(globalFlowBudgetFraction, "globalFlowBudgetFraction");
  if (globalFlowBudgetFraction > 1) throw new RangeError("globalFlowBudgetFraction must be in (0, 1].");
  const maximumSteps = options.maximumCouplingSteps ?? DEFAULT_MAXIMUM_STEPS;
  positive(maximumSteps, "maximumCouplingSteps");
  if (!Number.isInteger(maximumSteps)) {
    throw new RangeError("maximumCouplingSteps must be an integer.");
  }
  if (diskEvolution.disk !== disk) {
    throw new RangeError("Disk evolution instance must belong to the supplied disk.");
  }

  const ids = new Set<string>();
  const states = bodies.map(body => {
    if (!body.id.trim() || ids.has(body.id)) {
      throw new RangeError("Coupled body IDs must be non-empty and unique.");
    }
    ids.add(body.id);
    positive(body.semiMajorAxisM, `${body.id}.semiMajorAxisM`);
    positive(body.coreMassKg, `${body.id}.coreMassKg`);
    positive(body.kelvinHelmholtzTimescaleSeconds,
      `${body.id}.kelvinHelmholtzTimescaleSeconds`);
    const initialEnvelopeMassKg = body.initialEnvelopeMassKg ?? 0;
    nonNegative(initialEnvelopeMassKg, `${body.id}.initialEnvelopeMassKg`);
    const maximumRatio = body.maximumEnvelopeToCoreMassRatio ?? MAXIMUM_ENVELOPE_TO_CORE_MASS_RATIO;
    positive(maximumRatio, `${body.id}.maximumEnvelopeToCoreMassRatio`);
    if (initialEnvelopeMassKg > body.coreMassKg * maximumRatio) {
      throw new RangeError(`${body.id} initial envelope exceeds its configured ceiling.`);
    }
    locateCell(disk.summary.radialGrid, body.semiMajorAxisM);
    return {
      body,
      initialSemiMajorAxisM: body.semiMajorAxisM,
      finalMigrationRegime: "type-I" as MigrationRegime,
      finalMigrationRateMPerSecond: 0,
      finalMigrationTimescaleSeconds: Number.MAX_VALUE,
      finalLocalGasFraction: 1,
      finalKelvinHelmholtzTimescaleSeconds: body.kelvinHelmholtzTimescaleSeconds,
      finalRunawayAccretionFactor: 1,
      initialEnvelopeMassKg,
      initialCoreMassKg: body.coreMassKg,
      coreMassKg: body.coreMassKg,
      pebbleAccretedMassKg: 0,
      pebbleIsolationMassKg: 0,
      stokesNumber: 0,
      pebbleAccretionRateKgPerSecond: 0,
      maximumEnvelopeToCoreMassRatio: maximumRatio,
      envelopeMassKg: initialEnvelopeMassKg,
      capturedGasMassKg: 0,
      maximumEnvelopeMassKg: body.coreMassKg * maximumRatio,
      gapReduction: 1,
      machida3DRateKgPerSecond: 0,
      machida2DRateKgPerSecond: 0,
      diskSupplyLimitKgPerSecond: 0,
      accretionRateKgPerSecond: 0
    };
  });

  const initialDiskGasMassKg = diskEvolution.summary.gasMassKg;
  const initialDiskDustMassKg = diskEvolution.summary.dustMassKg;
  const initialPlanetAccretedDustKg = diskEvolution.summary.planetAccretedDustKg;
  let elapsedTimeSeconds = 0;
  let stepCount = 0;
  let globalDiskFlowBudgetKg = 0;
  let globalFlowRequestedMassKg = 0;
  let globalFlowRejectedDemandKg = 0;
  let globalFlowLimitedStepCount = 0;
  let peakInwardDiskFlowRateKgPerSecond = 0;
  let releasedResonanceLockCount = 0;
  let migrationSubstepCount = 0;
  let migrationAngularMomentumChangeKgM2PerSecond = 0;
  const migrationResonanceCaptures: ResonanceCapture[] = [];
  let activeMigrationResonances: readonly ActiveMigrationResonance[] = Object.freeze([]);
  const migrationHistory: {
    elapsedTimeSeconds: number;
    semiMajorAxesM: readonly number[];
    localGasFractions: readonly number[];
    activeResonances: readonly ActiveMigrationResonance[];
  }[] = [];
  while (elapsedTimeSeconds < options.durationSeconds -
    Math.max(1e-9, options.durationSeconds * 1e-14)) {
    if (stepCount >= maximumSteps) {
      throw new RangeError("Disk/planet coupling exceeded maximumCouplingSteps.");
    }
    const dt = Math.min(
      options.couplingStepSeconds,
      options.durationSeconds - elapsedTimeSeconds
    );
    diskEvolution.advance(dt);
    let snapshot = diskEvolution.snapshot();
    if (options.pebbleGrowthSnapshot) {
      const pebblePlan = createPebbleAccretionRequests(
        disk,
        snapshot,
        options.pebbleGrowthSnapshot,
        states.map(state => ({
          id: state.body.id,
          semiMajorAxisM: state.body.semiMajorAxisM,
          coreMassKg: state.coreMassKg
        })),
        dt,
        {
          feedingZoneHillRadii: options.pebbleFeedingZoneHillRadii,
          minimumStokesNumber: options.minimumPebbleStokesNumber
        }
      );
      const pebbleAllocation = diskEvolution.accreteDustAtCells(pebblePlan.requests);
      const ownerByRequest = new Map(pebblePlan.requestOwners.map(item =>
        [item.requestId, item.bodyId]
      ));
      const pebbleMassByBody = new Map<string, number>();
      for (const item of pebbleAllocation.allocations) {
        const owner = ownerByRequest.get(item.id);
        if (owner) pebbleMassByBody.set(owner,
          (pebbleMassByBody.get(owner) ?? 0) + item.accretedMassKg);
      }
      const diagnosticsByBody = new Map(pebblePlan.diagnostics.map(item =>
        [item.bodyId, item]
      ));
      for (const state of states) {
        const diagnostic = diagnosticsByBody.get(state.body.id);
        const acceptedPebblesKg = pebbleMassByBody.get(state.body.id) ?? 0;
        state.coreMassKg += acceptedPebblesKg;
        state.pebbleAccretedMassKg += acceptedPebblesKg;
        state.pebbleIsolationMassKg = diagnostic?.pebbleIsolationMassKg ?? 0;
        state.stokesNumber = diagnostic?.stokesNumber ?? 0;
        state.pebbleAccretionRateKgPerSecond =
          diagnostic?.accretionRateKgPerSecond ?? 0;
        state.maximumEnvelopeMassKg =
          state.coreMassKg * state.maximumEnvelopeToCoreMassRatio;
      }
      snapshot = diskEvolution.snapshot();
    }

    const supplies = states.map(state => {
      const supply = localSupplyRate(
        disk, snapshot, state.body, state.coreMassKg, state.envelopeMassKg
      );
      state.gapReduction = supply.gapReduction;
      state.machida3DRateKgPerSecond = supply.machida3DRateKgPerSecond;
      state.machida2DRateKgPerSecond = supply.machida2DRateKgPerSecond;
      state.diskSupplyLimitKgPerSecond = supply.diskSupplyLimitKgPerSecond;
      state.accretionRateKgPerSecond = supply.rateKgPerSecond;
      const envelopeRoomKg = Math.max(0,
        state.maximumEnvelopeMassKg - state.envelopeMassKg);
      const dynamicKhTimescaleSeconds = calculateKelvinHelmholtzTimescaleSeconds(
        state.body.kelvinHelmholtzTimescaleSeconds,
        state.initialCoreMassKg,
        state.coreMassKg,
        state.envelopeMassKg,
        runawayAccretionExponent
      );
      state.finalKelvinHelmholtzTimescaleSeconds = dynamicKhTimescaleSeconds;
      state.finalRunawayAccretionFactor = calculateRunawayAccretionFactor(
        state.envelopeMassKg,
        state.coreMassKg,
        runawayAccretionExponent
      );
      const khDemandKg = envelopeRoomKg *
        (1 - Math.exp(-dt / dynamicKhTimescaleSeconds));
      const viscousDemandKg = supply.rateKgPerSecond * dt;
      return {
        id: state.body.id,
        radiusM: state.body.semiMajorAxisM,
        requestedMassKg: Math.min(khDemandKg, viscousDemandKg),
        localDiskFlowLimitKgPerSecond: supply.diskSupplyLimitKgPerSecond
      };
    });

    // Одна и та же вязкая аккреционная струя проходит через радиусы диска.
    // Поэтому нельзя выдавать каждому зародышу независимые 80% локального
    // потока: это многократно считает один и тот же переносимый газ.
    // Все планеты делят общий потоковый бюджет пропорционально спросу.
    const totalRequestedMassKg = supplies.reduce((sum, item) =>
      sum + item.requestedMassKg, 0);
    const maximumSharedFlowRateKgPerSecond = supplies.reduce((maximum, item) =>
      Math.max(maximum, item.localDiskFlowLimitKgPerSecond), 0);
    peakInwardDiskFlowRateKgPerSecond = Math.max(
      peakInwardDiskFlowRateKgPerSecond,
      maximumSharedFlowRateKgPerSecond
    );
    const sharedFlowBudgetKg = maximumSharedFlowRateKgPerSecond * dt * globalFlowBudgetFraction;
    const sharedFlowScale = gasSupplyMode === "shared-throughput" && totalRequestedMassKg > 0
      ? Math.min(1, sharedFlowBudgetKg / totalRequestedMassKg)
      : 1;
    globalDiskFlowBudgetKg += sharedFlowBudgetKg;
    globalFlowRequestedMassKg += totalRequestedMassKg;
    if (sharedFlowScale < 1) {
      globalFlowLimitedStepCount += 1;
      globalFlowRejectedDemandKg += totalRequestedMassKg * (1 - sharedFlowScale);
    }
    const requests = supplies.map(item => ({
      id: item.id,
      radiusM: item.radiusM,
      requestedMassKg: item.requestedMassKg * sharedFlowScale
    }));
    const allocation = diskEvolution.accreteGasAtRadii(requests);
    const allocationById = new Map(allocation.allocations.map(item =>
      [item.id, item.accretedMassKg]
    ));
    for (const state of states) {
      const accepted = allocationById.get(state.body.id) ?? 0;
      state.envelopeMassKg += accepted;
      state.capturedGasMassKg += accepted;
    }

    // Operator-split migration is advanced on the same live disk clock as
    // pebble and envelope accretion. Each body samples the remaining gas in
    // its current annulus; an empty annulus therefore produces zero gas torque.
    if (options.enableOrbitalMigration) {
      snapshot = diskEvolution.snapshot();
      const localGasFractionAtRadius = (radiusM: number): number => {
        const radialGrid = disk.summary.radialGrid;
        // За межами диска немає газового резервуара й, відповідно, немає газового torque.
        if (radiusM < radialGrid[0] || radiusM > radialGrid[radialGrid.length - 1]) return 0;
        const cell = locateCell(radialGrid, radiusM);
        const liveSigma = snapshot.gasSurfaceDensityKgM2[cell];
        const referenceSigma = disk.surfaceDensityAt(radiusM).gasKgM2;
        return referenceSigma > 0
          ? Math.max(0, Math.min(1, liveSigma / referenceSigma))
          : 0;
      };
      // Resonance locks are only meaningful while their named bodies remain
      // radially ordered. A close encounter or strong differential migration
      // can reverse an orbit pair between coupling intervals; in that case
      // release the old lock instead of passing stale geometry into the solver.
      const orderedResonanceResult = retainRadiallyOrderedResonances(
        activeMigrationResonances,
        states.map(state => ({
          id: state.body.id,
          semiMajorAxisM: state.body.semiMajorAxisM
        }))
      );
      releasedResonanceLockCount += orderedResonanceResult.releasedCount;
      const orderedResonances = orderedResonanceResult.resonances;
      const migrated = evolveOrbitalMigration(disk, states.map(state => ({
        id: state.body.id,
        massKg: state.coreMassKg + state.envelopeMassKg,
        semiMajorAxisM: state.body.semiMajorAxisM,
        eccentricity: state.body.eccentricity ?? 0,
        inclinationRad: state.body.inclinationRad ?? 0
      })), dt, {
        initialGasFraction: 1,
        gasFractionAtRadius: localGasFractionAtRadius,
        maximumTimeStepSeconds: Math.max(1, dt / 4),
        maximumSubsteps: 20_000,
        migrationTraps: options.migrationTraps ?? [],
        enableResonanceCapture: options.enableResonanceCapture ?? true,
        ...(options.resonanceCaptureWindow === undefined
          ? {}
          : { resonanceCaptureWindow: options.resonanceCaptureWindow }),
        initialResonances: orderedResonances,
        timeOffsetSeconds: elapsedTimeSeconds
      });
      const localGasFractions: number[] = [];
      for (let index = 0; index < states.length; index += 1) {
        const state = states[index];
        const migratedBody = migrated.bodies[index];
        state.body.semiMajorAxisM = migratedBody.semiMajorAxisM;
        state.finalMigrationRegime = migratedBody.migrationRegime;
        state.finalMigrationRateMPerSecond = migratedBody.migrationRateMPerSecond;
        state.finalMigrationTimescaleSeconds = migratedBody.migrationTimescaleSeconds;
        state.finalLocalGasFraction = localGasFractionAtRadius(migratedBody.semiMajorAxisM);
        localGasFractions.push(state.finalLocalGasFraction);
      }
      migrationSubstepCount += migrated.substepCount;
      migrationAngularMomentumChangeKgM2PerSecond +=
        migrated.finalOrbitalAngularMomentumKgM2PerSecond -
        migrated.initialOrbitalAngularMomentumKgM2PerSecond;
      migrationResonanceCaptures.push(...migrated.resonanceCaptures);
      activeMigrationResonances = migrated.activeResonances;
      migrationHistory.push(Object.freeze({
        elapsedTimeSeconds: elapsedTimeSeconds + dt,
        semiMajorAxesM: Object.freeze(states.map(state => state.body.semiMajorAxisM)),
        localGasFractions: Object.freeze(localGasFractions),
        activeResonances: Object.freeze(activeMigrationResonances.map(item => Object.freeze({ ...item })))
      }));
    }
    elapsedTimeSeconds += dt;
    stepCount += 1;
  }

  const finalDiskSnapshot = diskEvolution.snapshot();
  const capturedGasMassKg = states.reduce((sum, state) =>
    sum + state.capturedGasMassKg, 0);
  const capturedPebbleMassKg = finalDiskSnapshot.planetAccretedDustKg - initialPlanetAccretedDustKg;
  return Object.freeze({
    elapsedTimeSeconds,
    stepCount,
    initialDiskGasMassKg,
    finalDiskGasMassKg: finalDiskSnapshot.gasMassKg,
    capturedGasMassKg,
    globalDiskFlowBudgetKg,
    globalFlowRequestedMassKg,
    globalFlowRejectedDemandKg,
    globalFlowLimitedStepCount,
    gasSupplyMode,
    initialDiskDustMassKg,
    finalDiskDustMassKg: finalDiskSnapshot.dustMassKg,
    capturedPebbleMassKg,
    dustMassConservationErrorKg: diskEvolution.summary.dustMassConservationErrorKg,
    gasMassConservationErrorKg:
      diskEvolution.summary.gasMassConservationErrorKg,
    peakInwardDiskFlowRateKgPerSecond,
    releasedResonanceLockCount,
    migrationSubstepCount,
    migrationAngularMomentumChangeKgM2PerSecond,
    migrationResonanceCaptures: Object.freeze(migrationResonanceCaptures),
    activeMigrationResonances: Object.freeze(activeMigrationResonances.map(item => Object.freeze({ ...item }))),
    migrationHistory: Object.freeze(migrationHistory),
    bodies: Object.freeze(states.map(state => Object.freeze({
      id: state.body.id,
      initialCoreMassKg: state.initialCoreMassKg,
      coreMassKg: state.coreMassKg,
      pebbleAccretedMassKg: state.pebbleAccretedMassKg,
      pebbleIsolationMassKg: state.pebbleIsolationMassKg,
      finalStokesNumber: state.stokesNumber,
      finalPebbleAccretionRateKgPerSecond: state.pebbleAccretionRateKgPerSecond,
      initialEnvelopeMassKg: state.initialEnvelopeMassKg,
      finalEnvelopeMassKg: state.envelopeMassKg,
      capturedGasMassKg: state.capturedGasMassKg,
      maximumEnvelopeMassKg: state.maximumEnvelopeMassKg,
      finalGapSupplyReductionFactor: state.gapReduction,
      finalMachida3DRateKgPerSecond: state.machida3DRateKgPerSecond,
      finalMachida2DRateKgPerSecond: state.machida2DRateKgPerSecond,
      finalDiskSupplyLimitKgPerSecond: state.diskSupplyLimitKgPerSecond,
      finalAccretionRateKgPerSecond: state.accretionRateKgPerSecond,
      initialSemiMajorAxisM: state.initialSemiMajorAxisM,
      finalSemiMajorAxisM: state.body.semiMajorAxisM,
      netMigrationM: state.body.semiMajorAxisM - state.initialSemiMajorAxisM,
      finalMigrationRegime: state.finalMigrationRegime,
      finalMigrationRateMPerSecond: state.finalMigrationRateMPerSecond,
      finalMigrationTimescaleSeconds: state.finalMigrationTimescaleSeconds,
      finalLocalGasFraction: state.finalLocalGasFraction,
      finalKelvinHelmholtzTimescaleSeconds: state.finalKelvinHelmholtzTimescaleSeconds,
      finalRunawayAccretionFactor: state.finalRunawayAccretionFactor
    }))),
    finalDiskSnapshot,
    caveats: Object.freeze([
      "The disk advances once per coupling interval; pebble and gas sinks are then applied from the same live snapshot, with pebble growth updating the core before that interval's envelope demand is evaluated.",
      gasSupplyMode === "shared-throughput"
        ? "Shared-throughput mode scales all planetary gas requests to one conservative system-wide viscous-flow reference budget; it is a limiter, not a hydrodynamic sink-boundary solution."
        : "Local-annulus mode lets each planet accrete from its current live annulus, limited by Kelvin–Helmholtz demand, Machida et al. 3D/2D rates and local viscous supply. The finite-volume disk and annulus allocator conserve actual gas mass, but radial flow redistribution through multiple planetary gaps is not solved.",
      "Planets sharing an annulus compete proportionally for its finite gas inventory; radial gap-flow redistribution and circumplanetary recycling are not resolved.",
      "Pebble growth uses a fixed Stage 3 representative Stokes number and a bounded analytic isolation-mass fit; the model is not a simultaneous multi-fluid hydrodynamic solver.",
      options.enableOrbitalMigration
        ? "Orbital migration is operator-split once per coupling interval using the live local gas fraction and updated planet mass; resonant locking and hydrodynamic torque feedback are not yet coupled."
        : "Orbital migration is disabled for this coupling run."
    ])
  });
}
