import { afterEach, describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const AU_M = 149_597_870_700;
const SOLAR_MASS_KG = 1.98847e30;

function formationStageTrace(result: ReturnType<typeof runPlanetaryFormation>) {
  const stages = result.archive.payload.stageSnapshots as unknown as {
    diskInitial: { gasMassKg: number; dustMassKg: number };
    diskDispersal: { gasMassKg: number; dustMassKg: number };
    embryoSeeding: {
      seeds: readonly { id: string; semiMajorAxisM: number; massKg: number }[];
      seededMassKg: number;
      selectedCellIndices: readonly number[];
    };
    embryoAccretion: {
      embryos: readonly {
        id: string; semiMajorAxisM: number; massKg: number;
        accretedMassKg: number; feedingZoneDepletionFraction: number;
      }[];
      massConservationErrorKg: number;
    };
    pebbleAccretion: {
      bodies: readonly {
        id: string; initialMassKg: number; massKg: number;
        pebbleAccretedMassKg: number; pebbleIsolationMassKg: number;
      }[];
    };
    gasCoupling: {
      migrationSubstepCount: number;
      migrationHistory: readonly {
        elapsedTimeSeconds: number;
        semiMajorAxesM: readonly number[];
        localGasFractions: readonly number[];
        activeResonances: readonly { innerBodyId: string; outerBodyId: string; periodRatio: number }[];
      }[];
      migrationResonanceCaptures: readonly { innerBodyId: string; outerBodyId: string; resonance: string; capturedAtSeconds: number }[];
      activeMigrationResonances: readonly { innerBodyId: string; outerBodyId: string; periodRatio: number }[];
      gasSupplyMode: string;
      initialDiskGasMassKg: number;
      finalDiskGasMassKg: number;
      capturedGasMassKg: number;
      bodies: readonly {
        id: string; initialCoreMassKg: number; coreMassKg: number;
        pebbleAccretedMassKg: number; pebbleIsolationMassKg: number;
        finalEnvelopeMassKg: number; capturedGasMassKg: number;
        finalKelvinHelmholtzTimescaleSeconds: number;
        finalRunawayAccretionFactor: number;
      }[];
    };
    migration: {
      history: readonly {
        elapsedTimeSeconds: number; semiMajorAxesM: readonly number[]; gasFraction: number;
      }[];
      bodies: readonly {
        id: string; semiMajorAxisM: number; migrationRegime: string;
        migrationTimescaleSeconds: number; gapOpeningParameter: number;
      }[];
      gasFractionRemaining: number;
    };
  };
  const migration = stages.migration;
  const initialMigration = migration.history[0];
  const finalMigration = migration.history[migration.history.length - 1];
  return {
    diskGasLedger: {
      initialGasEarth: Number((stages.diskInitial.gasMassKg / EARTH_MASS_KG).toFixed(3)),
      finalGasEarth: Number((stages.diskDispersal.gasMassKg / EARTH_MASS_KG).toFixed(3)),
      remainingFraction: Number((stages.diskDispersal.gasMassKg / stages.diskInitial.gasMassKg).toFixed(6)),
      coupledInitialGasEarth: Number((stages.gasCoupling.initialDiskGasMassKg / EARTH_MASS_KG).toFixed(3)),
      coupledFinalGasEarth: Number((stages.gasCoupling.finalDiskGasMassKg / EARTH_MASS_KG).toFixed(3))
    },
    seeds: stages.embryoSeeding.seeds.map(body => ({
      id: body.id, axisAU: Number((body.semiMajorAxisM / AU_M).toFixed(4)),
      massEarth: Number((body.massKg / EARTH_MASS_KG).toFixed(4))
    })),
    seededMassEarth: Number((stages.embryoSeeding.seededMassKg / EARTH_MASS_KG).toFixed(4)),
    seedCells: stages.embryoSeeding.selectedCellIndices,
    planetesimalGrowth: stages.embryoAccretion.embryos.map(body => ({
      id: body.id, axisAU: Number((body.semiMajorAxisM / AU_M).toFixed(4)),
      massEarth: Number((body.massKg / EARTH_MASS_KG).toFixed(4)),
      accretedEarth: Number((body.accretedMassKg / EARTH_MASS_KG).toFixed(4)),
      feedingZoneDepletion: Number(body.feedingZoneDepletionFraction.toFixed(4))
    })),
    planetesimalMassLedgerErrorEarth: Number((stages.embryoAccretion.massConservationErrorKg / EARTH_MASS_KG).toExponential(3)),
    pebbleGrowth: stages.pebbleAccretion.bodies.map(body => ({
      id: body.id, initialCoreEarth: Number((body.initialMassKg / EARTH_MASS_KG).toFixed(4)),
      finalCoreEarth: Number((body.massKg / EARTH_MASS_KG).toFixed(4)),
      pebbleEarth: Number((body.pebbleAccretedMassKg / EARTH_MASS_KG).toFixed(4)),
      isolationEarth: Number((body.pebbleIsolationMassKg / EARTH_MASS_KG).toFixed(4))
    })),
    gasCapture: {
      mode: stages.gasCoupling.gasSupplyMode,
      totalCapturedEarth: Number((stages.gasCoupling.capturedGasMassKg / EARTH_MASS_KG).toFixed(4)),
      bodies: stages.gasCoupling.bodies.map(body => ({
        id: body.id, coreEarth: Number((body.coreMassKg / EARTH_MASS_KG).toFixed(4)),
        envelopeEarth: Number((body.finalEnvelopeMassKg / EARTH_MASS_KG).toFixed(4)),
        capturedEarth: Number((body.capturedGasMassKg / EARTH_MASS_KG).toFixed(4)),
        isolationEarth: Number((body.pebbleIsolationMassKg / EARTH_MASS_KG).toFixed(4)),
        finalKhYears: Number((body.finalKelvinHelmholtzTimescaleSeconds / (365.25 * 24 * 60 * 60)).toFixed(1)),
        runawayFactor: Number(body.finalRunawayAccretionFactor.toFixed(5))
      }))
    },
    migration: {
      coupledDisk: (stages.migration as unknown as { coupledDiskMigration?: {
        substepCount: number;
        resonanceCaptures: readonly { innerBodyId: string; outerBodyId: string; resonance: string; capturedAtSeconds: number }[];
        activeResonances: readonly { innerBodyId: string; outerBodyId: string; periodRatio: number }[];
        bodies: readonly { id: string; initialSemiMajorAxisM: number; finalSemiMajorAxisM: number; netMigrationM: number; finalLocalGasFraction: number }[];
      } }).coupledDiskMigration ?? null,
      startAxesAU: initialMigration?.semiMajorAxesM.map(value => Number((value / AU_M).toFixed(4))) ?? [],
      endAxesAU: finalMigration?.semiMajorAxesM.map(value => Number((value / AU_M).toFixed(4))) ?? [],
      gasFractionStart: initialMigration?.gasFraction ?? null,
      gasFractionEnd: migration.gasFractionRemaining,
      bodies: migration.bodies.map(body => ({
        id: body.id, axisAU: Number((body.semiMajorAxisM / AU_M).toFixed(4)),
        regime: body.migrationRegime,
        timescaleMyr: Number((body.migrationTimescaleSeconds / (1e6 * 365.25 * 86400)).toFixed(4)),
        gapParameter: Number(body.gapOpeningParameter.toFixed(4))
      }))
    },
    finalPlanets: result.system.planets.map(body => ({
      id: body.id, massEarth: Number((body.massKg / EARTH_MASS_KG).toFixed(4)),
      axisAU: Number((body.orbital.semiMajorAxisM / AU_M).toFixed(4))
    }))
  };
}

// Long synchronous formation runs can starve Vitest's worker RPC channel.
// Yield once between tests so task-update messages are serviced on CI.
afterEach(async () => {
  await new Promise<void>(resolve => setTimeout(resolve, 0));
});


describe("PSFE offline Solar calibration matrices", () => {
  const sharedFlowCases = [
    { diskMassSolar: 0.0175, globalFlowBudgetFraction: 0.25 },
    { diskMassSolar: 0.02, globalFlowBudgetFraction: 0.25 },
    { diskMassSolar: 0.02, globalFlowBudgetFraction: 0.5 },
    { diskMassSolar: 0.02, globalFlowBudgetFraction: 1 },
    { diskMassSolar: 0.0225, globalFlowBudgetFraction: 0.25 }
  ] as const;

  const sharedFlowMeasurements: {
    diskMassSolar: number;
    globalFlowBudgetFraction: number;
    planetCount: number;
    score: number;
    capturedGasEarthMasses: number;
    sharedFlowBudgetEarthMasses: number;
  }[] = [];

  for (const scenario of sharedFlowCases) {
    it(`calibrates shared flow at ${scenario.diskMassSolar} solar masses and fraction ${scenario.globalFlowBudgetFraction}`, () => {
      const config = {
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: "astral1-10d6-gas-flow-matrix",
        disk: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
          diskMassKg: scenario.diskMassSolar * SOLAR_MASS_KG
        }
      };
      const result = runPlanetaryFormation(config, {
        maximumPebbleTransportStokesNumber: 0.01,
        gasSupplyMode: "shared-throughput",
        globalFlowBudgetFraction: scenario.globalFlowBudgetFraction
      });
      const gas = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
        capturedGasMassKg: number;
        globalDiskFlowBudgetKg: number;
        gasMassConservationErrorKg: number;
        initialDiskGasMassKg: number;
      };
      const measurement = {
        diskMassSolar: scenario.diskMassSolar,
        globalFlowBudgetFraction: scenario.globalFlowBudgetFraction,
        planetCount: result.system.planets.length,
        score: result.benchmark.score,
        capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
        sharedFlowBudgetEarthMasses: gas.globalDiskFlowBudgetKg / EARTH_MASS_KG
      };
      sharedFlowMeasurements.push(measurement);
      console.info("PSFE_10D20_SHARED_FLOW_CASE", JSON.stringify(measurement));
      if (scenario.diskMassSolar === 0.02 && scenario.globalFlowBudgetFraction === 0.25) {
        console.info("PSFE_10D20_SHARED_TRACE", JSON.stringify(formationStageTrace(result)));
      }
      expect(Number.isFinite(measurement.score)).toBe(true);
      expect(measurement.planetCount).toBeGreaterThan(0);
      expect(Math.abs(gas.gasMassConservationErrorKg) / gas.initialDiskGasMassKg)
        .toBeLessThan(1e-10);
      expect(gas.capturedGasMassKg).toBeLessThanOrEqual(
        gas.globalDiskFlowBudgetKg * (1 + 1e-12)
      );
    }, 90_000);
  }

  it("records all five independent shared-flow calibration cases", () => {
    expect(sharedFlowMeasurements).toHaveLength(5);
  });

  const localAnnulusCases = [0.02, 0.0225] as const;
  const localAnnulusMeasurements: {
    diskMassSolar: number;
    planetCount: number;
    score: number;
    capturedGasEarthMasses: number;
    referenceFlowEarthMasses: number;
    planets: readonly (readonly [number, number])[];
  }[] = [];

  for (const diskMassSolar of localAnnulusCases) {
    it(`calibrates local-annulus gas capture at ${diskMassSolar} solar masses`, () => {
      const config = {
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: "astral1-10d8-local-annulus-mass-sweep",
        disk: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
          diskMassKg: diskMassSolar * SOLAR_MASS_KG
        }
      };
      const result = runPlanetaryFormation(config, {
        maximumPebbleTransportStokesNumber: 0.01,
        gasSupplyMode: "local-annulus"
      });
      const gas = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
        gasSupplyMode: "local-annulus" | "shared-throughput";
        capturedGasMassKg: number;
        globalDiskFlowBudgetKg: number;
        globalFlowLimitedStepCount: number;
        gasMassConservationErrorKg: number;
        initialDiskGasMassKg: number;
      };
      const measurement = {
        diskMassSolar,
        planetCount: result.system.planets.length,
        score: result.benchmark.score,
        capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
        referenceFlowEarthMasses: gas.globalDiskFlowBudgetKg / EARTH_MASS_KG,
        planets: result.system.planets.map(planet => [
          Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
          Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3))
        ] as const)
      };
      localAnnulusMeasurements.push(measurement);
      console.info("PSFE_10D20_LOCAL_ANNULUS_CASE", JSON.stringify(measurement));
      expect(gas.gasSupplyMode).toBe("local-annulus");
      expect(gas.globalFlowLimitedStepCount).toBe(0);
      expect(Math.abs(gas.gasMassConservationErrorKg) /
        gas.initialDiskGasMassKg).toBeLessThan(1e-10);
      expect(Number.isFinite(measurement.score)).toBe(true);
      expect(measurement.planetCount).toBeGreaterThan(0);
    }, 90_000);
  }

  it("records both independent local-annulus calibration cases", () => {
    expect(localAnnulusMeasurements).toHaveLength(2);
  });
});;
