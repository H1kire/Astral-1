import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const SOLAR_MASS_KG = 1.98847e30;
const SEED = "astral1-10d32-solar-analog-ensemble-03";

describe("PSFE matched-seed TypeScript reference report", () => {
  it("emits the reference-seed system and physical stage report", () => {
    const config = {
      ...SOLAR_SYSTEM_FORMATION_PRESET,
      seed: SEED,
      modelVersion: "psfe-seed-parity-reference",
      disk: {
        ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
        diskMassKg: 0.02 * SOLAR_MASS_KG
      },
      scenario: {
        ...SOLAR_SYSTEM_FORMATION_PRESET.scenario,
        id: "solar-system-formation-4p567gyr"
      }
    };

    const result = runPlanetaryFormation(config, {
      maximumPebbleTransportStokesNumber: 0.01,
      gasSupplyMode: "shared-throughput",
      globalFlowBudgetFraction: 0.25,
      runawayAccretionExponent: 0,
      maximumEncounterSubsteps: 100_000,
      minimumSeedSpacingMutualHillRadii: 8,
      minimumEmbryoSeedMassKg: 5e23,
      enableOrbitalMigration: true
    });

    const stages = result.archive.payload.stageSnapshots as unknown as Record<string, unknown>;
    const planets = result.system.planets.map(body => ({
      id: body.id,
      massKg: body.massKg,
      physicalRadiusM: body.physicalRadiusM,
      bulkDensityKgM3: body.bulkDensityKgM3,
      orbital: body.orbital,
      classification: body.classification,
      interior: body.interior,
      atmosphere: body.atmosphere,
      thermal: body.thermal,
      structure: body.structure,
      metadataMassMismatch: body.metadataMassMismatch
    }));
    const report = {
      engine: "typescript",
      seed: config.seed,
      seedAffectsSolver: true,
      input: {
        star: config.star,
        disk: config.disk,
        scenario: config.scenario,
        options: {
          maximumPebbleTransportStokesNumber: 0.01,
          gasSupplyMode: "shared-throughput",
          globalFlowBudgetFraction: 0.25,
          runawayAccretionExponent: 0,
          maximumEncounterSubsteps: 100_000,
          minimumSeedSpacingMutualHillRadii: 8,
          minimumEmbryoSeedMassKg: 5e23,
          enableOrbitalMigration: true
        }
      },
      summary: {
        planetCount: planets.length,
        stellar: result.system.stellar,
        massLedger: result.system.massLedger,
        stageNames: Object.keys(stages)
      },
      planets,
      stages: {
        diskInitial: stages.diskInitial,
        hydrodynamics: stages.hydrodynamics,
        diskEvolution: stages.diskEvolution,
        diskDispersal: stages.diskDispersal,
        dustGrowth: stages.dustGrowth,
        planetesimalFormation: stages.planetesimalFormation,
        embryoSeeding: stages.embryoSeeding,
        embryoAccretion: stages.embryoAccretion,
        pebbleAccretion: stages.pebbleAccretion,
        gasCoupling: stages.gasCoupling,
        migration: stages.migration,
        encounters: stages.encounters,
        stellarEvolution: stages.stellarEvolution,
        planetaryPostProcessing: stages.planetaryPostProcessing,
        circumplanetarySatelliteSystems: stages.circumplanetarySatelliteSystems
      }
    };

    console.info("PSFE_TS_SEED_PARITY_REPORT=" + JSON.stringify(report));
    expect(result.system.planets.length).toBeGreaterThan(0);
    expect(result.archive.payload.seed).toBe(SEED);
    expect(planets.every(body => Number.isFinite(body.massKg) && body.massKg > 0)).toBe(true);
  }, 300_000);
});
