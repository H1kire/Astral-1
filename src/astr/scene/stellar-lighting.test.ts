import { describe, expect, it } from "vitest";
import { viewAdjustedStellarIntensity } from "./stellar-lighting";

describe("viewAdjustedStellarIntensity", () => {
  it("preserves reference illumination when viewing outer planets close-up", () => {
    for (const distanceAU of [1, 5.2, 9.54, 19.2, 30.1]) {
      const intensity = viewAdjustedStellarIntensity(distanceAU);
      expect(intensity / (distanceAU * distanceAU)).toBeCloseTo(1.25, 8);
    }
  });

  it("does not compensate below one AU or beyond its safety ceiling", () => {
    expect(viewAdjustedStellarIntensity(0.4)).toBe(1.25);
    expect(viewAdjustedStellarIntensity(100)).toBe(3125);
  });

  it("returns a safe reference for invalid distances", () => {
    expect(viewAdjustedStellarIntensity(Number.NaN)).toBe(1.25);
    expect(viewAdjustedStellarIntensity(0)).toBe(1.25);
  });
});
