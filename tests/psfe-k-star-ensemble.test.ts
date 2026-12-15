import { describe, expect, it } from "vitest";
import {
  createFormationDiskPreset,
  createFormationStarPreset,
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const SOLAR_MASS_KG = 1.98847e30;
const candidateSeeds = [
  "astral1-10d39-k-star-ensemble-01",
  "astral1-10d39-k-star-ensemble-02",
  "astral1-10d39-k-star-ensemble-03",
  "astral1-10d39-k-star-ensemble-04",
  "astral1-10d39-k-star-ensemble-05"
] as const;

describe("PSFE 10D.39 K-type orange-dwarf visual-target ensemble", () => {
  const outcomes: Record<string, unknown>[] = [];
  const star = createFormationStarPreset(0.7, 1, "psfe-k0p7-calibration");
  const disk = createFormationDiskPreset(star, {
    diskMassFraction: 0.03,
    innerRadiusAu: 0.05,
    outerRadiusAu: 70,
    characteristicRadiusAu: 24,
    alphaViscosity: 1e-4,
    gasToDustRatio: 100,
    dustStokesNumber: 0.003,
    photoevaporationRateSolarMassPerYear: 1e-10
  });

  expect(star.name.startsWith("K")).toBe(true);
  expect(Math.abs(star.massKg / SOLAR_MASS_KG - 0.7)).toBeLessThan(1e-12);

  for (const seed of candidateSeeds) {
    it(`measures K-star architecture for seed ${seed.slice(-2)}`, () => {
      const result = runPlanetaryFormation({
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed,
        modelVersion: "psfe-10d.39-k-star",
        star,
        disk,
        scenario: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.scenario,
          id: "k-dwarf-disk-evolution-to-main-sequence-endpoint"
        }
      }, {
        maximumPebbleTransportStokesNumber: 0.01,
        gasSupplyMode: "shared-throughput",
        globalFlowBudgetFraction: 0.25,
        runawayAccretionExponent: 0,
        maximumEncounterSubsteps: 100_000,
        minimumSeedSpacingMutualHillRadii: 8,
        minimumEmbryoSeedMassKg: 5e23,
        enableOrbitalMigration: true
      });

      const report = result.architecture;
      const outcome = {
        seed,
        star: {
          spectralClass: star.name,
          massSolar: Number((star.massKg / SOLAR_MASS_KG).toFixed(3)),
          luminositySolar: Number((star.luminosityW / 3.828e26).toFixed(4))
        },
        disk: {
          massFraction: 0.03,
          diskMassSolar: Number((disk.diskMassKg / SOLAR_MASS_KG).toFixed(4)),
          innerRadiusAu: 0.05,
          characteristicRadiusAu: 24,
          outerRadiusAu: 70
        },
        planetCount: result.system.planets.length,
        majorPlanetCount: report.majorPlanetCount,
        earthLikeVisualCount: report.earthLikeVisualCandidates.length,
        giantCount: report.giantCount,
        giantPresetCounts: report.visualTarget.giantPresetCounts,
        visualTargetPassed: report.visualTarget.passed,
        visualSimilarityScore: report.solarAnalog?.visualSimilarityScore ?? null,
        planets: report.visualBodies.map(body => ({
          class: body.class,
          massEarth: Number(body.massEarth.toFixed(3)),
          radiusEarth: Number(body.radiusEarth.toFixed(3)),
          axisAu: Number(body.semiMajorAxisAu.toFixed(3))
        }))
      };
      outcomes.push(outcome);
      console.info("PSFE_10D39_K_STAR_ENSEMBLE", JSON.stringify(outcome));

      expect(result.system.planets.length).toBeGreaterThan(0);
      expect(report.solarAnalog).toBeDefined();
      expect(result.system.planets.every(body =>
        Number.isFinite(body.massKg) && body.massKg > 0 &&
        Number.isFinite(body.orbital.semiMajorAxisM) &&
        body.orbital.semiMajorAxisM > 0 &&
        Number.isFinite(body.physicalRadiusM) && body.physicalRadiusM > 0
      )).toBe(true);
      expect(report.visualTarget.passed).toBe(
        result.system.planets.length === 8 &&
        report.earthLikeVisualCandidates.length === 1 &&
        report.giantCount === 4 &&
        Object.values(report.visualTarget.giantPresetCounts).every(n => n > 0)
      );
    }, 180_000);
  }

  it("reports the number of K-star seeds meeting the visual target", () => {
    const passed = outcomes.filter(outcome => outcome.visualTargetPassed === true).length;
    console.info("PSFE_10D39_K_STAR_ENSEMBLE_SUMMARY", JSON.stringify({
      spectralClass: star.name,
      testedSeeds: outcomes.length,
      visualTargetPasses: passed,
      requiredPassesForCalibration: "2-3 of 5",
      passRate: outcomes.length === 0 ? 0 : passed / outcomes.length
    }));
    expect(outcomes).toHaveLength(candidateSeeds.length);
  });
});
