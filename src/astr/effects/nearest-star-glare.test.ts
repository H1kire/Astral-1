import { describe, expect, it } from "vitest";
import { apparentFlareScale } from "./nearest-star-glare";

describe("apparentFlareScale", () => {
  const solarRadiusAU = 0.00465047;

  it("grows when the camera approaches the star and shrinks when it moves away", () => {
    const near = apparentFlareScale(solarRadiusAU, 0.1, 1080);
    const reference = apparentFlareScale(solarRadiusAU, 1, 1080);
    const far = apparentFlareScale(solarRadiusAU, 10, 1080);

    expect(near).toBeGreaterThan(reference);
    expect(far).toBeLessThan(reference);
    expect(reference).toBeCloseTo(1, 5);
  });

  it("keeps the optical effect within viewport bounds at close range", () => {
    const scale = apparentFlareScale(solarRadiusAU, 0.001, 720);
    expect(scale).toBeLessThanOrEqual(1.36);
    expect(scale).toBeGreaterThan(0);
  });

  it("returns a small safe scale for invalid dimensions", () => {
    expect(apparentFlareScale(0, 1, 1080)).toBe(0.06);
    expect(apparentFlareScale(solarRadiusAU, 0, 1080)).toBe(0.06);
  });
});
