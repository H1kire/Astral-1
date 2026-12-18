import { describe, expect, it } from "vitest";
import { EARTH_MASS_KG, type PlanetClassificationResult } from "../src/formation/planet-classification";
import type { FinalPlanetRecord, FinalizedPlanetarySystem } from "../src/formation/system-finalization";
import { evaluateFormationArchitecture } from "../src/formation/system-architecture";

const AU = 149_597_870_700;
const EARTH_RADIUS = 6_371_008.4;

function body(id: string, axisAu: number, kind: string, massEarth: number, temperatureK: number): FinalPlanetRecord {
  const classification = {
    id, classification: kind, massEarth, massJupiter: massEarth / 317.8,
    bulkDensityKgM3: 5_500, gasEnvelopeMassFraction: kind === "gas-giant" ? 0.8 : 0,
    waterIceMassFraction: 0, volatileSolidMassFraction: 0,
    confidence: "high", rationale: [], caveats: []
  } as unknown as PlanetClassificationResult;
  return {
    id, massKg: massEarth * EARTH_MASS_KG,
    physicalRadiusM: EARTH_RADIUS * Math.cbrt(massEarth), bulkDensityKgM3: 5_500,
    barycentricPositionM: { x: axisAu * AU, y: 0, z: 0 },
    barycentricVelocityMPerSecond: { x: 0, y: 0, z: 0 },
    orbital: {
      semiMajorAxisM: axisAu * AU, eccentricity: 0.01, inclinationRad: 0,
      periapsisM: axisAu * AU * 0.99, apoapsisM: axisAu * AU * 1.01,
      orbitalPeriodSeconds: 1, specificOrbitalEnergyJPerKg: -1, angularMomentumM2PerSecond: 1,
      longitudeAscendingNodeRad: 0, argumentOfPeriapsisRad: 0, meanAnomalyRad: 0
    },
    classification, interior: null, atmosphere: null,
    thermal: { equilibriumTemperatureK: temperatureK } as FinalPlanetRecord["thermal"],
    metadataMassMismatch: []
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

describe("PSFE descriptive system architecture", () => {
  it("recognizes a rocky temperate Earth-mass candidate", () => {
    const report = evaluateFormationArchitecture(system([body("terra", 1, "rocky", 1, 288)]));
    expect(report.earthLikeCandidates).toHaveLength(1);
  });

  it("sorts bodies by orbital radius and reports their physical classes", () => {
    const report = evaluateFormationArchitecture(system([
      body("outer-giant", 8, "gas-giant", 80, 90),
      body("inner-rock", 0.4, "rocky", 0.5, 250),
      body("middle-ice", 3, "ice-giant", 15, 120)
    ]));
    expect(report.majorPlanetCount).toBe(3);
    expect(report.giantCount).toBe(2);
    expect(report.visualBodies.map(item => item.id)).toEqual(["inner-rock", "middle-ice", "outer-giant"]);
    expect(report.visualBodies.map(item => item.radialOrder)).toEqual([0, 1, 2]);
    expect(report.architectureLabel).toBe("giant-rich");
  });

  it("does not relabel super-Earths or hot rocky planets as Earth-like", () => {
    const report = evaluateFormationArchitecture(system([
      body("too-massive", 1, "super-earth", 5, 288),
      body("too-hot", 0.1, "rocky", 1, 900)
    ]));
    expect(report.earthLikeCandidates).toHaveLength(0);
  });

  it("describes compact systems without imposing a planet-count target", () => {
    const report = evaluateFormationArchitecture(system([
      body("hot-rock", 0.05, "rocky", 1, 900),
      body("mini-neptune", 0.2, "mini-neptune", 8, 500),
      body("outer-giant", 2, "gas-giant", 100, 100)
    ]));
    expect(report.majorPlanetCount).toBe(3);
    expect(report.architectureLabel).toBe("giant-rich");
    expect("visualTarget" in report).toBe(false);
  });
});
