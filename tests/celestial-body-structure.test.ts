import { describe, expect, it } from "vitest";
import { buildCelestialBodyStructure } from "../src/formation/celestial-body-structure";

describe("universal celestial-body structure ledger", () => {
  it("builds a mass-closed spherical differentiated body", () => {
    const structure = buildCelestialBodyStructure({
      bodyId: "planet-a",
      bodyKind: "planet",
      geometry: "spherical",
      totalMassKg: 100,
      layers: [
        { id: "core", massKg: 30, bulkDensityKgM3: 7_800, phase: "solid", composition: [{ materialId: "iron", massFraction: 1 }] },
        { id: "mantle", massKg: 70, bulkDensityKgM3: 3_500, phase: "solid", composition: [{ materialId: "silicates", massFraction: 1 }] }
      ]
    });
    expect(structure.massConservationErrorKg).toBe(0);
    expect(structure.layers[0].innerRadiusM).toBe(0);
    expect(structure.layers[1].innerRadiusM).toBe(structure.layers[0].outerRadiusM);
    expect(structure.equivalentRadiusM).toBeGreaterThan(0);
  });

  it("does not invent a radius for an annular ring system", () => {
    const structure = buildCelestialBodyStructure({
      bodyId: "ring-a",
      bodyKind: "ring-system",
      geometry: "annular",
      totalMassKg: 10,
      layers: [{ id: "icy-particles", massKg: 10, phase: "solid", composition: [{ materialId: "water-ice", massFraction: 1 }] }]
    });
    expect(structure.volumeM3).toBeNull();
    expect(structure.equivalentRadiusM).toBeNull();
  });

  it("rejects a missing mass budget", () => {
    expect(() => buildCelestialBodyStructure({
      bodyId: "moon-a",
      bodyKind: "moon",
      geometry: "spherical",
      totalMassKg: 10,
      layers: [{ id: "rock", massKg: 9, bulkDensityKgM3: 3_000, phase: "solid", composition: [{ materialId: "silicate", massFraction: 1 }] }]
    })).toThrow(/do not close/);
  });

  it("rejects unnormalized chemistry instead of silently normalizing it", () => {
    expect(() => buildCelestialBodyStructure({
      bodyId: "star-a",
      bodyKind: "star",
      geometry: "spherical",
      totalMassKg: 10,
      layers: [{ id: "plasma", massKg: 10, bulkDensityKgM3: 1, phase: "plasma", composition: [{ materialId: "hydrogen", massFraction: 0.7 }] }]
    })).toThrow(/sum to one/);
  });
});
