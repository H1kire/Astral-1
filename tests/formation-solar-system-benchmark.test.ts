import { describe, expect, it } from "vitest";
import { resolveGravitationalEncounters } from "../src/formation/encounter-dynamics";
import {
  evaluateSolarSystemBenchmark,
  SOLAR_SYSTEM_REFERENCE_AGE_SECONDS,
  SOLAR_SYSTEM_REFERENCE_PLANETS
} from "../src/formation/solar-system-benchmark";
import { finalizePlanetarySystem } from "../src/formation/system-finalization";

const SOLAR_MASS = 1.98847e30;
const SOLAR_RADIUS = 695_700_000;
const SOLAR_LUMINOSITY = 3.828e26;

function makeReferenceSystem() {
  const dynamics = resolveGravitationalEncounters(
    SOLAR_MASS,
    SOLAR_SYSTEM_REFERENCE_PLANETS.map(planet => ({
      id: planet.id,
      massKg: planet.massKg,
      semiMajorAxisM: planet.semiMajorAxisM,
      eccentricity: planet.eccentricity,
      inclinationRad: planet.inclinationRad,
      physicalRadiusM: planet.radiusM,
      meanAnomalyRad: 0.2
    })),
    60,
    { maximumTimeStepSeconds: 60 }
  );
  return finalizePlanetarySystem({
    id: "solar-system-calibration",
    endpointAgeSeconds: SOLAR_SYSTEM_REFERENCE_AGE_SECONDS,
    stellar: {
      id: "star",
      name: "Sun",
      massKg: SOLAR_MASS,
      radiusM: SOLAR_RADIUS,
      luminosityW: SOLAR_LUMINOSITY,
      ageSeconds: SOLAR_SYSTEM_REFERENCE_AGE_SECONDS,
      evolutionState: "main-sequence"
    },
    dynamics
  });
}

describe("PSFE stage 10 — Solar System calibration", () => {
  it("scores a reference-aligned eight-planet system at 100%", () => {
    const report = evaluateSolarSystemBenchmark(makeReferenceSystem());
    expect(report.score).toBeGreaterThan(99.9);
    expect(report.passed).toBe(true);
    expect(report.missingPlanetIds).toEqual([]);
    expect(report.unexpectedPlanetIds).toEqual([]);
    expect(report.metrics.every(metric => metric.passed)).toBe(true);
  });

  it("detects missing planets and deviations in physical and orbital parameters", () => {
    const system = makeReferenceSystem();
    const altered = {
      ...system,
      planets: system.planets.filter(planet => planet.id !== "mars").map(planet =>
        planet.id === "earth"
          ? {
              ...planet,
              massKg: planet.massKg * 1.5,
              orbital: { ...planet.orbital, semiMajorAxisM: planet.orbital.semiMajorAxisM * 1.2 }
            }
          : planet
      )
    };
    const report = evaluateSolarSystemBenchmark(altered);
    expect(report.passed).toBe(false);
    expect(report.missingPlanetIds).toContain("mars");
    expect(report.metrics.find(item =>
      item.bodyId === "earth" && item.parameter === "planet-mass"
    )?.passed).toBe(false);
    expect(report.metrics.find(item =>
      item.bodyId === "earth" && item.parameter === "semi-major-axis"
    )?.passed).toBe(false);
  });

  it("is deterministic for identical finalized system inputs", () => {
    const system = makeReferenceSystem();
    expect(evaluateSolarSystemBenchmark(system))
      .toEqual(evaluateSolarSystemBenchmark(system));
  });

  it("uses the present-day Solar System epoch, not the 13 Gyr formation endpoint", () => {
    expect(SOLAR_SYSTEM_REFERENCE_AGE_SECONDS).toBeLessThan(5e9 * 365.25 * 24 * 60 * 60);
    expect(SOLAR_SYSTEM_REFERENCE_AGE_SECONDS).toBeGreaterThan(4e9 * 365.25 * 24 * 60 * 60);
  });

  it("covers all eight major planets and keeps the reference set unique", () => {
    expect(SOLAR_SYSTEM_REFERENCE_PLANETS).toHaveLength(8);
    expect(new Set(SOLAR_SYSTEM_REFERENCE_PLANETS.map(planet => planet.id)).size).toBe(8);
  });
});
