import { describe, expect, it } from "vitest";
import { applyAtmosphericAlbedo, atmosphereProfileForTests, hasAtmosphere } from "./planetary-atmosphere";

describe("planetary atmosphere profiles", () => {
  it("enables a separate atmosphere only for supported solar-system bodies", () => {
    for (const id of ["earth", "venus", "mars", "jupiter", "saturn", "uranus", "neptune", "titan"]) {
      expect(hasAtmosphere(id)).toBe(true);
      expect(atmosphereProfileForTests(id)).not.toBeNull();
    }
    for (const id of ["mercury", "moon", "phobos", "europa", "pluto"]) {
      expect(hasAtmosphere(id)).toBe(false);
    }
  });

  it("increases chroma around the original luminance without changing neutral pixels", () => {
    const source: [number, number, number] = [0.12, 0.32, 0.78];
    const graded = applyAtmosphericAlbedo(source, "earth");
    const luminance = (v: readonly number[]) => v[0] * 0.2126 + v[1] * 0.7152 + v[2] * 0.0722;
    expect(luminance(graded)).toBeCloseTo(luminance(source), 6);
    expect(graded[0]).toBeLessThan(source[0]);
    expect(graded[1]).toBeLessThan(source[1]);
    expect(graded[2]).toBeGreaterThan(source[2]);
    expect(applyAtmosphericAlbedo([0.4, 0.4, 0.4], "earth")).toEqual([0.4, 0.4, 0.4]);
  });

  it("leaves bodies without an atmosphere unchanged", () => {
    expect(applyAtmosphericAlbedo([0.2, 0.4, 0.6], "mercury")).toEqual([0.2, 0.4, 0.6]);
  });
});
