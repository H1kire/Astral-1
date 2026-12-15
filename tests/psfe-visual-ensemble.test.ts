import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const SOLAR_MASS_KG = 1.98847e30;
const AU_M = 149_597_870_700;
const candidateSeeds = [
  "astral1-10d32-solar-analog-ensemble-01",
  "astral1-10d32-solar-analog-ensemble-02",
  "astral1-10d32-solar-analog-ensemble-04",
  "astral1-10d32-solar-analog-ensemble-05"
] as const;

describe("PSFE 10D.35 visual-system robustness ensemble", () => {
  const outcomes: Record<string, unknown>[] = [];

  for (const seed of candidateSeeds) {
    it(`measures visual-system robustness for seed ${seed.slice(-2)}`, () => {
      const result = runPlanetaryFormation({
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed,
        modelVersion: "psfe-10d.35",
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
        minimumEmbryoSeedMassKg: 5e23,
        enableOrbitalMigration: true
      });

      const report = result.architecture;
      const outcome = {
        seed,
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
      console.info("PSFE_10D35_VISUAL_ENSEMBLE", JSON.stringify(outcome));

      // This is a robustness measurement, not a tuned acceptance gate:
      // alternate initial conditions are allowed to produce different architectures.
      expect(result.system.planets.length).toBeGreaterThan(0);
      expect(report.solarAnalog).toBeDefined();
      expect(report.visualTarget.passed).toBe(
        result.system.planets.length === 8 &&
        report.earthLikeVisualCandidates.length === 1 &&
        report.giantCount === 4 &&
        Object.values(report.visualTarget.giantPresetCounts).filter(n => n > 0).length >= 3
      );
      expect(result.system.planets.every(body =>
        Number.isFinite(body.massKg) && body.massKg > 0 &&
        Number.isFinite(body.orbital.semiMajorAxisM) &&
        body.orbital.semiMajorAxisM > 0 &&
        Number.isFinite(body.physicalRadiusM) && body.physicalRadiusM > 0
      )).toBe(true);
    }, 180_000);
  }

  it("summarizes the fraction of alternate seeds meeting the visual target", () => {
    const passed = outcomes.filter(outcome => outcome.visualTargetPassed === true).length;
    console.info("PSFE_10D35_VISUAL_ENSEMBLE_SUMMARY", JSON.stringify({
      testedSeeds: outcomes.length,
      visualTargetPasses: passed,
      visualTargetPassRate: outcomes.length === 0 ? 0 : passed / outcomes.length,
      note: "Descriptive robustness metric; alternate seeds are not forced to match one architecture."
    }));
    expect(outcomes).toHaveLength(candidateSeeds.length);
  });
});
