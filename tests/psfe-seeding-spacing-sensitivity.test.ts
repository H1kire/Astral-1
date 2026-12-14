import { afterEach, describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const SOLAR_MASS_KG = 1.98847e30;
const AU_M = 149_597_870_700;

const spacingCases = [4, 8, 12, 16] as const;

// Long synchronous formation runs can starve Vitest's worker RPC channel.
// Yield once between tests so task-update messages are serviced on CI.
afterEach(async () => {
  await new Promise<void>(resolve => setTimeout(resolve, 0));
});


describe("PSFE multi-embryo mutual-Hill spacing sensitivity", () => {
  for (const spacing of spacingCases) {
    it(`measures embryo clearing at ${spacing} mutual Hill radii`, () => {
      const result = runPlanetaryFormation({
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: "astral1-10d22-seeding-spacing-sensitivity",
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
        minimumSeedSpacingMutualHillRadii: spacing
      });
      const seedStage = result.archive.payload.stageSnapshots.embryoSeeding as unknown as {
        seeds: readonly { id: string; semiMajorAxisM: number; massKg: number }[];
        seededMassKg: number;
        selectedCellIndices: readonly number[];
      };
      const planetesimalStage = result.archive.payload.stageSnapshots.planetesimalFormation as unknown as {
        formedMassKg: number;
        streamingUnstableCellCount: number;
      };
      const gas = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
        capturedGasMassKg: number;
        globalDiskFlowBudgetKg: number;
        gasMassConservationErrorKg: number;
        initialDiskGasMassKg: number;
      };
      const measurement = {
        spacingMutualHillRadii: spacing,
        unstableCells: planetesimalStage.streamingUnstableCellCount,
        seedCount: seedStage.seeds.length,
        finalPlanetCount: result.system.planets.length,
        seededSolidEarthMasses: seedStage.seededMassKg / EARTH_MASS_KG,
        availablePlanetesimalEarthMasses: planetesimalStage.formedMassKg / EARTH_MASS_KG,
        capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
        score: result.benchmark.score,
        planets: result.system.planets.map(planet => ({
          massEarth: Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
          axisAU: Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3))
        }))
      };
      console.info("PSFE_10D22_SEED_SPACING_CASE", JSON.stringify(measurement));
      expect(measurement.seedCount).toBeGreaterThan(0);
      expect(measurement.finalPlanetCount).toBeGreaterThan(0);
      expect(measurement.finalPlanetCount).toBeLessThanOrEqual(measurement.seedCount);
      expect(seedStage.selectedCellIndices).toHaveLength(seedStage.seeds.length);
      expect(new Set(seedStage.selectedCellIndices).size).toBe(seedStage.selectedCellIndices.length);
      expect(seedStage.seededMassKg).toBeLessThanOrEqual(planetesimalStage.formedMassKg * (1 + 1e-12));
      expect(Number.isFinite(measurement.score)).toBe(true);
      expect(Math.abs(gas.gasMassConservationErrorKg) / gas.initialDiskGasMassKg)
        .toBeLessThan(1e-10);
      expect(gas.capturedGasMassKg).toBeLessThanOrEqual(
        gas.globalDiskFlowBudgetKg * (1 + 1e-12)
      );
    }, 180_000);
  }
});
