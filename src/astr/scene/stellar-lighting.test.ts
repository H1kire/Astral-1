import { describe, expect, it } from "vitest";
import { viewAdjustedStellarIntensity } from "./stellar-lighting";

describe("viewAdjustedStellarIntensity", () => {
  it("preserves the reference illumination at the current target", () => {
    for (const distanceAU of [1, 5.2, 9.54, 19.2, 30.1]) {
      const intensity = viewAdjustedStellarIntensity(distanceAU);
      expect(intensity / (distanceAU * distanceAU)).toBeCloseTo(4, 8);
    }
  });

  it("does not compensate below one AU or beyond its safety ceiling", () => {
    expect(viewAdjustedStellarIntensity(0.4)).toBe(4);
    expect(viewAdjustedStellarIntensity(100)).toBe(10_000);
  });

  it("returns a safe reference for invalid distances", () => {
    expect(viewAdjustedStellarIntensity(Number.NaN)).toBe(4);
    expect(viewAdjustedStellarIntensity(0)).toBe(4);
  });
});
