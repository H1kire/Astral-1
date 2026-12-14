import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const AU_M = 149_597_870_700;

describe("PSFE embryo candidate-mode calibration", () => {
  const measurements: {
    mode: "local-maxima";
    spacingMutualHillRadii: number;
    seedCount: number;
    planetCount: number;
    seededSolidEarthMasses: number;
    score: number;
    planets: readonly { massEarth: number; axisAu: number }[];
  }[] = [];

  for (const spacingMutualHillRadii of [4, 8, 12] as const) {
    it(`measures local-maxima seeding at ${spacingMutualHillRadii} mutual Hill radii`, () => {
      const result = runPlanetaryFormation({
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: "astral1-10d28-local-maxima",
      }, {
        maximumPebbleTransportStokesNumber: 0.01,
        gasSupplyMode: "local-annulus",
        minimumSeedSpacingMutualHillRadii: spacingMutualHillRadii,
        embryoCandidateMode: "local-maxima"
      });
      const seeding = result.archive.payload.stageSnapshots.embryoSeeding as unknown as {
        seeds: readonly { id: string; massKg: number }[];
        seededMassKg: number;
      };
      const measurement = {
        mode: "local-maxima" as const,
        spacingMutualHillRadii,
        seedCount: seeding.seeds.length,
        planetCount: result.system.planets.length,
        seededSolidEarthMasses: seeding.seededMassKg / EARTH_MASS_KG,
        score: result.benchmark.score,
        planets: result.system.planets.map(planet => ({
          massEarth: Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
          axisAu: Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3))
        }))
      };
      measurements.push(measurement);
      console.info("PSFE_10D28_SEED_MODE_CASE", JSON.stringify(measurement));
      expect(measurement.seedCount).toBeGreaterThan(0);
      expect(measurement.planetCount).toBeGreaterThan(0);
      expect(Number.isFinite(measurement.score)).toBe(true);
      expect(new Set(seeding.seeds.map(seed => seed.id)).size).toBe(seeding.seeds.length);
      expect(seeding.seededMassKg).toBeGreaterThan(0);
    }, 90_000);
  }

  it("records the complete local-maxima spacing sweep", () => {
    expect(measurements).toHaveLength(3);
  });
});
