import { describe, expect, it } from "vitest";
import { modelPlanetaryInterior } from "../src/formation/interior-model";

const earthLike = {
  id: "earth-like",
  totalMassKg: 5.9722e24,
  gasEnvelopeMassFraction: 0,
  solidComposition: { iron: 0.32, silicates: 0.58, waterIce: 0.05, carbonaceous: 0.05 },
  surfaceTemperatureK: 288
} as const;

describe("PSFE stage 7A differentiated interiors", () => {
  it("builds a differentiated core, mantle and volatile layer with ordered radii", () => {
    const result = modelPlanetaryInterior(earthLike);
    expect(result.layers.map(layer => layer.kind)).toEqual([
      "iron-core", "silicate-mantle", "volatile-rich-layer"
    ]);
    expect(result.layers[0].outerRadiusM).toBeLessThan(result.layers[1].outerRadiusM);
    expect(result.layers[1].outerRadiusM).toBeLessThan(result.layers[2].outerRadiusM);
    expect(result.physicalRadiusM).toBeGreaterThan(0);
    expect(result.centralPressurePa).toBeGreaterThan(0);
  });

  it("conserves solid mass and separates the gas-envelope mass", () => {
    const result = modelPlanetaryInterior({
      ...earthLike,
      totalMassKg: 6e24,
      gasEnvelopeMassFraction: 0.1
    });
    expect(result.solidMassKg + result.gasEnvelopeMassKg).toBeCloseTo(6e24, 8);
    expect(Math.abs(result.massConservationErrorKg)).toBeLessThan(1e10);
    expect(Math.abs(result.gasEnvelopeMassKg - 6e23) / 6e23).toBeLessThan(1e-14);
  });

  it("returns a deterministic bounded radial pressure-density-temperature profile", () => {
    const first = modelPlanetaryInterior(earthLike);
    const second = modelPlanetaryInterior(earthLike);
    expect(first).toEqual(second);
    expect(first.radialProfile.length).toBe(96);
    expect(first.radialProfile[0].pressurePa).toBeGreaterThan(
      first.radialProfile[first.radialProfile.length - 1].pressurePa
    );
    expect(first.radialProfile[0].temperatureK).toBeGreaterThan(
      first.radialProfile[first.radialProfile.length - 1].temperatureK
    );
    expect(first.radialProfile.every(sample =>
      sample.densityKgM3 > 0 && sample.pressurePa >= 0 && sample.temperatureK > 0
    )).toBe(true);
  });

  it("keeps multi-Earth-mass solid interiors within a finite planetary density range", () => {
    for (const massEarth of [5, 20]) {
      const result = modelPlanetaryInterior({
        ...earthLike,
        id: `solid-${massEarth}-earth-masses`,
        totalMassKg: massEarth * 5.9722e24
      });
      expect(Number.isFinite(result.physicalRadiusM)).toBe(true);
      expect(result.physicalRadiusM).toBeGreaterThan(0.5 * 6_371_008.4);
      expect(result.bulkDensityKgM3).toBeGreaterThan(1_000);
      expect(result.bulkDensityKgM3).toBeLessThan(25_000);
      expect(result.radialProfile.every(sample =>
        Number.isFinite(sample.densityKgM3) && sample.densityKgM3 > 0
      )).toBe(true);
    }
  });

  it("handles iron-free and volatile-free bodies without inventing absent layers", () => {
    const result = modelPlanetaryInterior({
      ...earthLike,
      solidComposition: { iron: 0, silicates: 1, waterIce: 0, carbonaceous: 0 }
    });
    expect(result.layers).toHaveLength(1);
    expect(result.layers[0].kind).toBe("silicate-mantle");
  });

  it("rejects invalid composition, mass, fractions and unbounded resolution", () => {
    expect(() => modelPlanetaryInterior({ ...earthLike, totalMassKg: 0 })).toThrow(RangeError);
    expect(() => modelPlanetaryInterior({ ...earthLike, gasEnvelopeMassFraction: 1 })).toThrow(RangeError);
    expect(() => modelPlanetaryInterior({
      ...earthLike, solidComposition: { iron: 0.5, silicates: 0.5, waterIce: 0.5, carbonaceous: 0 }
    })).toThrow(RangeError);
    expect(() => modelPlanetaryInterior({ ...earthLike, radialShellCountPerLayer: 1000 })).toThrow(RangeError);
  });
});