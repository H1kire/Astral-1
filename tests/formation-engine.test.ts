import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

describe("PSFE stage 10B — end-to-end disk-to-system run", () => {
  it("forms a non-empty planetary system from the Solar System disk preset", () => {
    const result = runPlanetaryFormation(SOLAR_SYSTEM_FORMATION_PRESET);
    console.info("PSFE_SOLAR_TRIAL", JSON.stringify({
      planetCount: result.system.planets.length,
      planets: result.system.planets.map(planet => ({ id: planet.id, massKg: planet.massKg, radiusM: planet.physicalRadiusM, semiMajorAxisM: planet.orbital.semiMajorAxisM, eccentricity: planet.orbital.eccentricity, inclinationRad: planet.orbital.inclinationRad })),
      diskInitialDustKg: result.archive.payload.stageSnapshots.diskInitial.dustMassKg,\n      diskEndGasKg: result.archive.payload.stageSnapshots.diskDispersal.gasMassKg,\n      formedPlanetesimalMassKg: result.archive.payload.stageSnapshots.planetesimalFormation.formedMassKg,\n      streamingCells: result.archive.payload.stageSnapshots.planetesimalFormation.streamingUnstableCellCount,\n      seededMassKg: result.archive.payload.stageSnapshots.embryoSeeding.seededMassKg,\n      accretedMassKg: result.archive.payload.stageSnapshots.embryoAccretion.accretedMassKg,\n      remainingPlanetesimalMassKg: result.archive.payload.stageSnapshots.embryoAccretion.remainingPlanetesimalMassKg,\n      benchmarkScore: result.benchmark.score,
      benchmarkPassed: result.benchmark.passed,
      missing: result.benchmark.missingPlanetIds,
      unexpected: result.benchmark.unexpectedPlanetIds,
      metricFailures: result.benchmark.metrics.filter(metric => !metric.passed).map(metric => ({ bodyId: metric.bodyId, parameter: metric.parameter, score: metric.score }))
    }));
    expect(result.system.planets.length).toBeGreaterThan(0);
    expect(result.archive.payload.seed).toBe(SOLAR_SYSTEM_FORMATION_PRESET.seed);
    expect(result.archive.payload.stageSnapshots.planetesimalFormation).toBeDefined();
    expect(result.benchmark.evaluatedEpochAgeSeconds)
      .toBe(SOLAR_SYSTEM_FORMATION_PRESET.scenario.endpointAgeSeconds);
    // The calibration score is reported honestly; this test does not force a pass.
    expect(Number.isFinite(result.benchmark.score)).toBe(true);
  }, 120_000);
});
