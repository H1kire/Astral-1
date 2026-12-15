import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const SOLAR_MASS_KG = 1.98847e30;

describe("PSFE 10D.34 visual-system acceptance benchmark", () => {
  it("forms eight planets with one Earth-sized rocky world and four diverse giant presets", () => {
    const result = runPlanetaryFormation({
      ...SOLAR_SYSTEM_FORMATION_PRESET,
      seed: "astral1-10d32-solar-analog-ensemble-03",
      modelVersion: "psfe-10d.34",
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
    const measurement = {
      planets: result.system.planets.length,
      majorPlanets: report.majorPlanetCount,
      terrestrial: report.terrestrialCount,
      giants: report.giantCount,
      earthLikeVisualCandidates: report.earthLikeVisualCandidates,
      giantPresetCounts: report.visualTarget.giantPresetCounts,
      visualTarget: report.visualTarget,
      planetPresets: report.visualBodies.map(body => ({
        class: body.class,
        massEarth: Number(body.massEarth.toFixed(4)),
        radiusEarth: Number(body.radiusEarth.toFixed(4)),
        axisAu: Number(body.semiMajorAxisAu.toFixed(4))
      }))
    };
    console.info("PSFE_10D34_VISUAL_TARGET", JSON.stringify(measurement));

    expect(result.system.planets).toHaveLength(8);
    expect(report.majorPlanetCount).toBe(8);
    expect(report.earthLikeVisualCandidates).toHaveLength(1);
    expect(report.giantCount).toBe(4);
    expect(report.visualTarget.giantPresetCounts["gas-giant"]).toBeGreaterThan(0);
    expect(report.visualTarget.giantPresetCounts["ice-giant"]).toBeGreaterThan(0);
    expect(report.visualTarget.giantPresetCounts["mini-neptune"]).toBeGreaterThan(0);
    expect(report.visualTarget.passed).toBe(true);
  }, 180_000);
});
