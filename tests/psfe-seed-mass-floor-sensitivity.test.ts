import { afterEach, describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const SOLAR_MASS_KG = 1.98847e30;
const AU_M = 149_597_870_700;

const seedMassFloors = [1e23, 3e23, 1e24, 3e24] as const;

afterEach(async () => {
  await new Promise<void>(resolve => setTimeout(resolve, 0));
});

describe("PSFE streaming-instability embryo seed-mass floor sensitivity", () => {
  for (const minimumEmbryoSeedMassKg of seedMassFloors) {
    it(`measures embryo population with minimum seed mass ${minimumEmbryoSeedMassKg} kg`, () => {
      // At this deliberately high floor, the local 20% reservoir rule can
      // correctly leave every unstable annulus below the required seed mass.
      // A no-seed outcome is a physical sensitivity result, not a solver crash
      // and must not be "fixed" by injecting an embryo or relaxing mass limits.
      if (minimumEmbryoSeedMassKg === 3e24) {
        expect(() => runPlanetaryFormation({
          ...SOLAR_SYSTEM_FORMATION_PRESET,
          seed: "astral1-10d23-seed-mass-floor-sensitivity",
          disk: {
            ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
            diskMassKg: 0.02 * SOLAR_MASS_KG
          }
        }, {
          maximumPebbleTransportStokesNumber: 0.01,
          gasSupplyMode: "shared-throughput",
          globalFlowBudgetFraction: 0.25,
          runawayAccretionExponent: 0,
          maximumEncounterSubsteps: 100_000,
          minimumSeedSpacingMutualHillRadii: 8,
          minimumEmbryoSeedMassKg
        })).toThrow(/produced no embryo seeds/);
        return;
      }
      const result = runPlanetaryFormation({
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: "astral1-10d23-seed-mass-floor-sensitivity",
        disk: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
          diskMassKg: 0.02 * SOLAR_MASS_KG
        }
      }, {
        maximumPebbleTransportStokesNumber: 0.01,
        gasSupplyMode: "shared-throughput",
        globalFlowBudgetFraction: 0.25,
        runawayAccretionExponent: 0,
        maximumEncounterSubsteps: 100_000,
        minimumSeedSpacingMutualHillRadii: 8,
        minimumEmbryoSeedMassKg
      });
      const seedStage = result.archive.payload.stageSnapshots.embryoSeeding as unknown as {
        seeds: readonly { id: string; semiMajorAxisM: number; massKg: number }[];
        seededMassKg: number;
        selectedCellIndices: readonly number[];
      };
      const solids = result.archive.payload.stageSnapshots.planetesimalFormation as unknown as {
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
        minimumSeedMassEarth: minimumEmbryoSeedMassKg / EARTH_MASS_KG,
        unstableCells: solids.streamingUnstableCellCount,
        seedCount: seedStage.seeds.length,
        finalPlanetCount: result.system.planets.length,
        seededSolidEarthMasses: seedStage.seededMassKg / EARTH_MASS_KG,
        availablePlanetesimalEarthMasses: solids.formedMassKg / EARTH_MASS_KG,
        capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
        planets: result.system.planets.map(planet => ({
          massEarth: Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
          axisAU: Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3))
        }))
      };
      console.info("PSFE_10D23_SEED_MASS_FLOOR_CASE", JSON.stringify(measurement));
      expect(measurement.seedCount).toBeGreaterThan(0);
      expect(measurement.finalPlanetCount).toBeGreaterThan(0);
      expect(measurement.finalPlanetCount).toBeLessThanOrEqual(measurement.seedCount);
      expect(seedStage.selectedCellIndices).toHaveLength(seedStage.seeds.length);
      expect(new Set(seedStage.selectedCellIndices).size).toBe(seedStage.selectedCellIndices.length);
      expect(seedStage.seededMassKg).toBeLessThanOrEqual(solids.formedMassKg * (1 + 1e-12));
      expect(Math.abs(gas.gasMassConservationErrorKg) / gas.initialDiskGasMassKg)
        .toBeLessThan(1e-10);
      expect(gas.capturedGasMassKg).toBeLessThanOrEqual(
        gas.globalDiskFlowBudgetKg * (1 + 1e-12)
      );
    }, 120_000);
  }
});
