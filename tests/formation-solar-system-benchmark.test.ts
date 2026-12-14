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

  it("accepts physically useful five-to-ten-percent mass and orbit deviations", () => {
    const reference = makeReferenceSystem();
    const relaxed = {
      ...reference,
      planets: reference.planets.map(planet => planet.id === "earth"
        ? {
            ...planet,
            massKg: planet.massKg * 1.05,
            orbital: {
              ...planet.orbital,
              semiMajorAxisM: planet.orbital.semiMajorAxisM * 1.095
            }
          }
        : planet)
    };
    const report = evaluateSolarSystemBenchmark(relaxed);
    expect(report.passed).toBe(true);
    expect(report.score).toBeGreaterThanOrEqual(90);
    expect(report.metrics.find(item =>
      item.bodyId === "earth" && item.parameter === "planet-mass"
    )?.passed).toBe(true);
    expect(report.metrics.find(item =>
      item.bodyId === "earth" && item.parameter === "semi-major-axis"
    )?.passed).toBe(true);
  });

  it("rejects deviations that exceed the declared ten-percent mass or orbit band", () => {
    const reference = makeReferenceSystem();
    const outsideTolerance = {
      ...reference,
      planets: reference.planets.map(planet => planet.id === "earth"
        ? {
            ...planet,
            massKg: planet.massKg * 1.105,
            orbital: {
              ...planet.orbital,
              semiMajorAxisM: planet.orbital.semiMajorAxisM * 1.105
            }
          }
        : planet)
    };
    const report = evaluateSolarSystemBenchmark(outsideTolerance);
    expect(report.passed).toBe(false);
    expect(report.metrics.find(item =>
      item.bodyId === "earth" && item.parameter === "planet-mass"
    )?.passed).toBe(false);
    expect(report.metrics.find(item =>
      item.bodyId === "earth" && item.parameter === "semi-major-axis"
    )?.passed).toBe(false);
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

  it("matches procedurally named bodies by orbital order and reports their real IDs", () => {
    const reference = makeReferenceSystem();
    const procedural = {
      ...reference,
      planets: reference.planets.map((planet, index) => ({
        ...planet,
        id: `embryo-${String(index + 1).padStart(3, "0")}`
      }))
    };
    const report = evaluateSolarSystemBenchmark(procedural);
    expect(report.passed).toBe(true);
    expect(report.score).toBeGreaterThan(99.9);
    expect(report.missingPlanetIds).toEqual([]);
    expect(report.unexpectedPlanetIds).toEqual([]);
    expect(report.metrics.find(item =>
      item.bodyId === "earth" && item.parameter === "planet-mass"
    )?.actualBodyId).toBe("embryo-003");
  });

  it("skips an extra inner embryo instead of shifting every planetary match", () => {
    const reference = makeReferenceSystem();
    const proceduralPlanets = reference.planets.map((planet, index) => ({
      ...planet,
      id: `embryo-${String(index + 1).padStart(3, "0")}`
    }));
    const extraInnerBody = {
      ...proceduralPlanets[0],
      id: "embryo-extra-inner",
      massKg: 1e22,
      physicalRadiusM: 1_000_000,
      orbital: { ...proceduralPlanets[0].orbital, semiMajorAxisM: 0.25 * 149_597_870_700 }
    };
    const report = evaluateSolarSystemBenchmark({
      ...reference,
      planets: [extraInnerBody, ...proceduralPlanets]
    });
    expect(report.passed).toBe(false);
    expect(report.unexpectedPlanetIds).toContain("embryo-extra-inner");
    expect(report.metrics.find(item =>
      item.bodyId === "mercury" && item.parameter === "planet-mass"
    )?.actualBodyId).toBe("embryo-001");
    expect(report.metrics.find(item =>
      item.bodyId === "earth" && item.parameter === "planet-mass"
    )?.actualBodyId).toBe("embryo-003");
  });

  it("maps a seven-body procedural system by radius and identifies the missing outer planet", () => {
    const reference = makeReferenceSystem();
    const procedural = {
      ...reference,
      planets: reference.planets.slice(0, 7).map((planet, index) => ({
        ...planet,
        id: `formed-body-${index + 1}`
      }))
    };
    const report = evaluateSolarSystemBenchmark(procedural);
    expect(report.passed).toBe(false);
    expect(report.missingPlanetIds).toEqual(["neptune"]);
    expect(report.metrics.find(item =>
      item.bodyId === "uranus" && item.parameter === "planet-mass"
    )?.actualBodyId).toBe("formed-body-7");
  });

  it("keeps a missing inner planet from shifting every outer reference match", () => {
    const reference = makeReferenceSystem();
    const procedural = {
      ...reference,
      planets: reference.planets.slice(1).map((planet, index) => ({
        ...planet,
        id: `outer-body-${index + 1}`
      }))
    };
    const report = evaluateSolarSystemBenchmark(procedural);
    expect(report.passed).toBe(false);
    expect(report.missingPlanetIds).toEqual(["mercury"]);
    expect(report.unexpectedPlanetIds).toEqual([]);
    expect(report.metrics.find(item =>
      item.bodyId === "venus" && item.parameter === "planet-mass"
    )?.actualBodyId).toBe("outer-body-1");
    expect(report.metrics.find(item =>
      item.bodyId === "earth" && item.parameter === "planet-mass"
    )?.actualBodyId).toBe("outer-body-2");
    expect(report.metrics.find(item =>
      item.bodyId === "neptune" && item.parameter === "planet-mass"
    )?.actualBodyId).toBe("outer-body-7");
  });

  it("maps every formed body even when its physical values are far outside tolerance", () => {
    const reference = makeReferenceSystem();
    const procedural = {
      ...reference,
      planets: reference.planets.slice(0, 6).map((planet, index) => ({
        ...planet,
        id: `out-of-range-body-${index + 1}`,
        massKg: planet.massKg * 8,
        physicalRadiusM: planet.physicalRadiusM * 2
      }))
    };
    const report = evaluateSolarSystemBenchmark(procedural);
    expect(report.missingPlanetIds).toHaveLength(2);
    expect(report.unexpectedPlanetIds).toEqual([]);
    expect(report.metrics.filter(item =>
      item.parameter === "planet-mass" && item.actualValue !== null
    )).toHaveLength(6);
    expect(report.metrics.filter(item =>
      item.parameter === "planet-mass" && item.actualValue === null
    )).toHaveLength(2);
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
