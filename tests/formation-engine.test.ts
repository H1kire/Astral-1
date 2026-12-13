import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

describe("PSFE stage 10B — end-to-end disk-to-system run", () => {
  it("forms a non-empty planetary system from the Solar System disk preset", () => {
    const result = runPlanetaryFormation(SOLAR_SYSTEM_FORMATION_PRESET);
    console.info("PSFE_SOLAR_TRIAL", JSON.stringify({\n      planetCount: result.system.planets.length,\n      planetIds: result.system.planets.map(planet => planet.id),\n      benchmarkScore: result.benchmark.score,\n      benchmarkPassed: result.benchmark.passed,\n      missing: result.benchmark.missingPlanetIds,\n      unexpected: result.benchmark.unexpectedPlanetIds,\n      metricFailures: result.benchmark.metrics.filter(metric => !metric.passed).map(metric => ({ bodyId: metric.bodyId, parameter: metric.parameter, score: metric.score }))\n    }));\n    expect(result.system.planets.length).toBeGreaterThan(0);
    expect(result.archive.payload.seed).toBe(SOLAR_SYSTEM_FORMATION_PRESET.seed);
    expect(result.archive.payload.stageSnapshots.planetesimalFormation).toBeDefined();
    expect(result.benchmark.evaluatedEpochAgeSeconds)
      .toBe(SOLAR_SYSTEM_FORMATION_PRESET.scenario.endpointAgeSeconds);
    // The calibration score is reported honestly; this test does not force a pass.
    expect(Number.isFinite(result.benchmark.score)).toBe(true);
  }, 120_000);
});
