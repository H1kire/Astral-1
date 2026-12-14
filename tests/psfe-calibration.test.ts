import { describe, expect, it } from "vitest";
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

describe("PSFE offline Solar calibration matrices", () => {
  it("calibrates disk mass and shared gas-flow fraction as a coupled matrix", () => {
    const variants: {
      diskMassSolar: number;
      globalFlowBudgetFraction: number;
      planetCount: number;
      score: number;
      capturedGasEarthMasses: number;
      sharedFlowBudgetEarthMasses: number;
      peakInwardFlowEarthMassesPerYear: number;
      planets: readonly (readonly [number, number, number, number, number])[];
    }[] = [];
    const calibrationCases = [
      { diskMassSolar: 0.0175, globalFlowBudgetFraction: 0.25 },
      { diskMassSolar: 0.02, globalFlowBudgetFraction: 0.25 },
      { diskMassSolar: 0.02, globalFlowBudgetFraction: 0.5 },
      { diskMassSolar: 0.02, globalFlowBudgetFraction: 1 },
      { diskMassSolar: 0.0225, globalFlowBudgetFraction: 0.25 }
    ];
    for (const { diskMassSolar, globalFlowBudgetFraction } of calibrationCases) {
        const config = {
          ...SOLAR_SYSTEM_FORMATION_PRESET,
          seed: "astral1-10d6-gas-flow-matrix",
          disk: {
            ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
            diskMassKg: diskMassSolar * SOLAR_MASS_KG
          }
        };
        const result = runPlanetaryFormation(config, {
          maximumPebbleTransportStokesNumber: 0.01,
          gasSupplyMode: "shared-throughput",
          globalFlowBudgetFraction
        });
        const gas = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
          capturedGasMassKg: number;
          globalDiskFlowBudgetKg: number;
          peakInwardDiskFlowRateKgPerSecond: number;
          bodies: readonly {
            id: string;
            coreMassKg: number;
            capturedGasMassKg: number;
            finalGapSupplyReductionFactor: number;
          }[];
        };
        const gasById = new Map(gas.bodies.map(body => [body.id, body]));
        variants.push({
          diskMassSolar,
          globalFlowBudgetFraction,
          planetCount: result.system.planets.length,
          score: result.benchmark.score,
          capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
          sharedFlowBudgetEarthMasses: gas.globalDiskFlowBudgetKg / EARTH_MASS_KG,
          peakInwardFlowEarthMassesPerYear: gas.peakInwardDiskFlowRateKgPerSecond * (365.25 * 24 * 60 * 60) / EARTH_MASS_KG,
          planets: result.system.planets.map(planet => {
            const body = gasById.get(planet.id);
            return [
              Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
              Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3)),
              Number(((body?.coreMassKg ?? 0) / EARTH_MASS_KG).toFixed(3)),
              Number(((body?.capturedGasMassKg ?? 0) / EARTH_MASS_KG).toFixed(3)),
              Number((body?.finalGapSupplyReductionFactor ?? 0).toFixed(4))
            ];
          })
        });
    }
    const traceConfig = { ...SOLAR_SYSTEM_FORMATION_PRESET, seed: "astral1-10d6-gas-flow-matrix", disk: { ...SOLAR_SYSTEM_FORMATION_PRESET.disk, diskMassKg: 0.02 * SOLAR_MASS_KG } };
    const traceResult = runPlanetaryFormation(traceConfig, { maximumPebbleTransportStokesNumber: 0.01, gasSupplyMode: "shared-throughput", globalFlowBudgetFraction: 0.25 });
    console.info("PSFE_10D16_SHARED_TRACE", JSON.stringify(formationStageTrace(traceResult)));
    console.info("PSFE_10D16_SHARED_FLOW_MATRIX", JSON.stringify(variants));
    expect(variants).toHaveLength(5);
    expect(variants.every(item => Number.isFinite(item.score) &&
      item.planetCount > 0 &&
      item.capturedGasEarthMasses <= item.sharedFlowBudgetEarthMasses * (1 + 1e-12)
    )).toBe(true);
  }, 90_000);


  it("isolates envelope self-gravity and migration sensitivity at the reference disk mass", () => {
    const variants: {
      runawayExponent: number;
      migrationEnabled: boolean;
      planetCount: number;
      score: number;
      capturedGasEarthMasses: number;
      maximumInwardMigrationFactor: number;
      releasedResonanceLockCount: number;
      planets: readonly (readonly [number, number])[];
    }[] = [];
    for (const scenario of [
      { runawayExponent: 0, migrationEnabled: true },
      { runawayExponent: 1, migrationEnabled: true },
      { runawayExponent: 2, migrationEnabled: true },
      { runawayExponent: 1, migrationEnabled: false }
    ]) {
      const result = runPlanetaryFormation({
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: "astral1-10d16-kh-migration-sensitivity",
        disk: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
          diskMassKg: 0.02 * SOLAR_MASS_KG
        }
      }, {
        maximumPebbleTransportStokesNumber: 0.01,
        gasSupplyMode: "shared-throughput",
        globalFlowBudgetFraction: 1,
        runawayAccretionExponent: scenario.runawayExponent,
        enableOrbitalMigration: scenario.migrationEnabled
      });
      const gas = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
        capturedGasMassKg: number;
        releasedResonanceLockCount: number;
        bodies: readonly {
          initialSemiMajorAxisM: number;
          finalSemiMajorAxisM: number;
        }[];
      };
      variants.push({
        ...scenario,
        planetCount: result.system.planets.length,
        score: result.benchmark.score,
        capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
        maximumInwardMigrationFactor: Math.max(...gas.bodies.map(body =>
          body.initialSemiMajorAxisM / Math.max(body.finalSemiMajorAxisM, 1)
        )),
        releasedResonanceLockCount: gas.releasedResonanceLockCount,
        planets: result.system.planets.map(planet => [
          Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
          Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3))
        ])
      });
    }
    console.info("PSFE_10D16_KH_MIGRATION_SENSITIVITY", JSON.stringify(variants));
    expect(variants).toHaveLength(4);
    expect(variants.every(item => Number.isFinite(item.score) && item.planetCount > 0)).toBe(true);
  }, 180_000);

  it("calibrates local-annulus gas capture across higher Solar disk masses", () => {
    const variants: {
      diskMassSolar: number;
      planetCount: number;
      score: number;
      capturedGasEarthMasses: number;
      referenceFlowEarthMasses: number;
      planets: readonly (readonly [number, number])[];
    }[] = [];
    for (const diskMassSolar of [0.02, 0.0225]) {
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
      variants.push({
        diskMassSolar,
        planetCount: result.system.planets.length,
        score: result.benchmark.score,
        capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
        referenceFlowEarthMasses: gas.globalDiskFlowBudgetKg / EARTH_MASS_KG,
        planets: result.system.planets.map(planet => [
          Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
          Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3))
        ])
      });
      expect(gas.gasSupplyMode).toBe("local-annulus");
      expect(gas.globalFlowLimitedStepCount).toBe(0);
      expect(Math.abs(gas.gasMassConservationErrorKg) /
        gas.initialDiskGasMassKg).toBeLessThan(1e-10);
    }
    console.info("PSFE_10D16_LOCAL_TRACE_MATRIX", JSON.stringify(variants));
    console.info("PSFE_10D16_LOCAL_ANNULUS_MATRIX", JSON.stringify(variants));
    expect(variants).toHaveLength(2);
    expect(variants.every(item => Number.isFinite(item.score) && item.planetCount > 0)).toBe(true);
  }, 90_000);

});
