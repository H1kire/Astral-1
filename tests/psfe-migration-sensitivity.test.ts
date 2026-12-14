import { afterEach, describe, expect, it } from "vitest";
import {
  deriveCondensationFrontPressureBumps,
  deriveTurbulentZonalFlowBumps,
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";
import { ProtoplanetaryDisk } from "../src/formation/disk-model";

const EARTH_MASS_KG = 5.9722e24;
const SOLAR_MASS_KG = 1.98847e30;

// Long synchronous formation runs can starve Vitest's worker RPC channel.
// Yield once between tests so task-update messages are serviced on CI.
afterEach(async () => {
  await new Promise<void>(resolve => setTimeout(resolve, 0));
});


describe("PSFE migration without hand-placed Solar System traps", () => {
  it("forms a system from the smooth disk without pre-seeded planetary orbit traps", () => {
    expect(SOLAR_SYSTEM_FORMATION_PRESET.disk.pressureBumps).toEqual([]);
    const result = runPlanetaryFormation({
      ...SOLAR_SYSTEM_FORMATION_PRESET,
      seed: "astral1-10d21-no-preset-pressure-traps",
      disk: {
        ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
        diskMassKg: 0.02 * SOLAR_MASS_KG
      }
    }, {
      maximumPebbleTransportStokesNumber: 0.01,
      gasSupplyMode: "shared-throughput",
      globalFlowBudgetFraction: 1,
      runawayAccretionExponent: 0,
      maximumEncounterSubsteps: 100_000,
      minimumSeedSpacingMutualHillRadii: 8
    });
    const seedStage = result.archive.payload.stageSnapshots.embryoSeeding as unknown as {
      seeds: readonly { id: string; semiMajorAxisM: number; massKg: number }[];
      seededMassKg: number;
      selectedCellIndices: readonly number[];
    };
    const planetesimalStage = result.archive.payload.stageSnapshots.planetesimalFormation as unknown as {
      streamingUnstableCellCount: number;
      formedMassKg: number;
    };
    const gas = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
      capturedGasMassKg: number;
      globalDiskFlowBudgetKg: number;
      gasMassConservationErrorKg: number;
      initialDiskGasMassKg: number;
      bodies: readonly {
        initialSemiMajorAxisM: number;
        finalSemiMajorAxisM: number;
      }[];
    };
    const measurement = {
      planetCount: result.system.planets.length,
      seedCount: seedStage.seeds.length,
      unstableCellCount: planetesimalStage.streamingUnstableCellCount,
      seededSolidEarthMasses: seedStage.seededMassKg / EARTH_MASS_KG,
      score: result.benchmark.score,
      capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
      maximumInwardMigrationFactor: Math.max(...gas.bodies.map(body =>
        body.initialSemiMajorAxisM / Math.max(body.finalSemiMajorAxisM, 1)
      )),
      planets: result.system.planets.map(planet => ({
        massEarth: Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
        axisAU: Number((planet.orbital.semiMajorAxisM / 149_597_870_700).toFixed(3))
      }))
    };
    console.info("PSFE_10D22_MULTI_EMBRYO_STREAMING", JSON.stringify({
      frontBumps: deriveCondensationFrontPressureBumps(new ProtoplanetaryDisk({
        stellarMassKg: SOLAR_SYSTEM_FORMATION_PRESET.star.massKg,
        stellarLuminosityW: SOLAR_SYSTEM_FORMATION_PRESET.star.luminosityW,
        stellarRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.star.radiusM,
        diskMassKg: 0.02 * SOLAR_MASS_KG,
        innerRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.innerRadiusM,
        outerRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.outerRadiusM,
        characteristicRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.characteristicRadiusM,
        metallicityDex: SOLAR_SYSTEM_FORMATION_PRESET.disk.metallicityDex,
        alphaViscosity: SOLAR_SYSTEM_FORMATION_PRESET.disk.alphaViscosity,
        gasToDustRatio: SOLAR_SYSTEM_FORMATION_PRESET.disk.gasToDustRatio
      })),
      zonalFlowBumps: deriveTurbulentZonalFlowBumps(new ProtoplanetaryDisk({
        stellarMassKg: SOLAR_SYSTEM_FORMATION_PRESET.star.massKg,
        stellarLuminosityW: SOLAR_SYSTEM_FORMATION_PRESET.star.luminosityW,
        stellarRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.star.radiusM,
        diskMassKg: 0.02 * SOLAR_MASS_KG,
        innerRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.innerRadiusM,
        outerRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.outerRadiusM,
        characteristicRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.characteristicRadiusM,
        metallicityDex: SOLAR_SYSTEM_FORMATION_PRESET.disk.metallicityDex,
        alphaViscosity: SOLAR_SYSTEM_FORMATION_PRESET.disk.alphaViscosity,
        gasToDustRatio: SOLAR_SYSTEM_FORMATION_PRESET.disk.gasToDustRatio
      }), "astral1-10d18-no-preset-pressure-traps"),
      measurement
    }));
    expect(measurement.seedCount).toBeGreaterThan(4);
    expect(seedStage.selectedCellIndices.length).toBe(seedStage.seeds.length);
    expect(measurement.planetCount).toBeGreaterThan(0);
    expect(measurement.planetCount).toBeLessThanOrEqual(measurement.seedCount);
    expect(Number.isFinite(measurement.score)).toBe(true);
    expect(Math.abs(gas.gasMassConservationErrorKg) / gas.initialDiskGasMassKg)
      .toBeLessThan(1e-10);
    expect(gas.capturedGasMassKg).toBeLessThanOrEqual(
      gas.globalDiskFlowBudgetKg * (1 + 1e-12)
    );
  }, 180_000);
});
