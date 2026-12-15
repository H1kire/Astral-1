import { describe, expect, it } from "vitest";
import {
  EARTH_MASS_KG,
  type PlanetClassificationResult
} from "../src/formation/planet-classification";
import type { FinalPlanetRecord, FinalizedPlanetarySystem } from "../src/formation/system-finalization";
import { evaluateFormationArchitecture } from "../src/formation/system-architecture";

const AU = 149_597_870_700;
const EARTH_RADIUS = 6_371_008.4;

function body(
  id: string,
  axisAu: number,
  kind: string,
  massEarth: number,
  temperatureK: number,
  overrides: Partial<FinalPlanetRecord> = {}
): FinalPlanetRecord {
  const classification = {
    id, classification: kind, massEarth, massJupiter: massEarth / 317.8,
    bulkDensityKgM3: 5_500, gasEnvelopeMassFraction: kind === "gas-giant" ? 0.8 : 0,
    waterIceMassFraction: 0, volatileSolidMassFraction: 0,
    confidence: "high", rationale: [], caveats: []
  } as unknown as PlanetClassificationResult;
  return {
    id, massKg: massEarth * EARTH_MASS_KG, physicalRadiusM: EARTH_RADIUS * Math.cbrt(massEarth),
    bulkDensityKgM3: 5_500,
    barycentricPositionM: { x: axisAu * AU, y: 0, z: 0 },
    barycentricVelocityMPerSecond: { x: 0, y: 0, z: 0 },
    orbital: {
      semiMajorAxisM: axisAu * AU, eccentricity: 0.01, inclinationRad: 0,
      periapsisM: axisAu * AU * 0.99, apoapsisM: axisAu * AU * 1.01,
      orbitalPeriodSeconds: 1, specificOrbitalEnergyJPerKg: -1, angularMomentumM2PerSecond: 1,
      longitudeAscendingNodeRad: 0, argumentOfPeriapsisRad: 0, meanAnomalyRad: 0
    },
    classification,
    interior: null, atmosphere: null,
    thermal: { equilibriumTemperatureK: temperatureK } as FinalPlanetRecord["thermal"],
    metadataMassMismatch: [],
    ...overrides
  };
}

function system(planets: readonly FinalPlanetRecord[]): FinalizedPlanetarySystem {
  return {
    id: "architecture-test", endpointAgeSeconds: 1,
    stellar: {
      id: "star", name: "test star", massKg: 1.98847e30,
      radiusM: 6.957e8, luminosityW: 3.828e26, ageSeconds: 1,
      evolutionState: "main-sequence"
    },
    planets
  } as unknown as FinalizedPlanetarySystem;
}

describe("PSFE system architecture report", () => {
  it("recognizes a rocky temperate Earth-mass candidate", () => {
    const report = evaluateFormationArchitecture(system([
      body("terra", 1, "rocky", 1, 288)
    ]));
    expect(report.earthLikeCandidates).toHaveLength(1);
    expect(report.solarAnalog.hasEarthLikeCandidate).toBe(true);
  });

  it("recognizes a visually eight-planet-like architecture without exact orbital matching", () => {
    const planets = [
      body("inner-1", 0.4, "rocky", 0.5, 250),
      body("inner-2", 0.8, "rocky", 1, 288),
      body("inner-3", 1.4, "rocky", 0.7, 220),
      body("inner-4", 1.8, "rocky", 0.8, 200),
      body("outer-1", 5, "gas-giant", 100, 120),
      body("outer-2", 8, "gas-giant", 80, 90),
      body("outer-3", 14, "ice-giant", 15, 60),
      body("outer-4", 22, "ice-giant", 18, 50)
    ];
    const report = evaluateFormationArchitecture(system(planets));
    expect(report.solarAnalog.resemblesEightPlanetArchitecture).toBe(true);
    expect(report.solarAnalog.visualSimilarityScore).toBeGreaterThanOrEqual(90);
    expect(report.visualBodies.map(item => item.radialOrder)).toEqual([0,1,2,3,4,5,6,7]);
  });

  it("does not relabel super-Earths or hot rocky planets as Earth-like", () => {
    const report = evaluateFormationArchitecture(system([
      body("too-massive", 1, "super-earth", 5, 288),
      body("too-hot", 0.1, "rocky", 1, 900)
    ]));
    expect(report.earthLikeCandidates).toHaveLength(0);
  });


  it("passes the visual target with one Earth-sized rocky world and four diverse giant presets", () => {
    const report = evaluateFormationArchitecture(system([
      body("inner-rock-1", 0.3, "rocky", 0.2, 700),
      body("inner-rock-2", 0.7, "rocky", 0.4, 400),
      body("earth-visual", 1.2, "rocky", 1.03, 65),
      body("mini-neptune-1", 2.5, "mini-neptune", 12, 180),
      body("ice-giant", 5, "ice-giant", 18, 120),
      body("gas-giant-1", 9, "gas-giant", 100, 90),
      body("mini-neptune-2", 15, "mini-neptune", 9, 65),
      body("outer-rock", 24, "rocky", 0.3, 45)
    ]));
    expect(report.earthLikeCandidates).toHaveLength(0);
    expect(report.earthLikeVisualCandidates).toHaveLength(1);
    expect(report.visualTarget).toMatchObject({
      totalPlanetCountExactlyEight: true,
      exactlyOneEarthLikeVisual: true,
      exactlyFourGiantPlanets: true,
      hasGiantPresetDiversity: true,
      passed: true
    });
    expect(report.visualTarget.giantPresetCounts).toEqual({
      "gas-giant": 1, "ice-giant": 1, "mini-neptune": 2
    });
  });

  it("keeps the report descriptive for compact and giant-rich exoplanet systems", () => {
    const compact = evaluateFormationArchitecture(system([
      body("hot-rock", 0.05, "rocky", 1, 900),
      body("mini-neptune", 0.2, "mini-neptune", 8, 500),
      body("outer-giant", 2, "gas-giant", 100, 100)
    ]));
    expect(compact.majorPlanetCount).toBe(3);
    expect(compact.architectureLabel).toBe("giant-rich");
    expect(compact.solarAnalog.resemblesEightPlanetArchitecture).toBe(false);
  });
});
