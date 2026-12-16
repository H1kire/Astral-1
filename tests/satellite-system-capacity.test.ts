import { describe, expect, it } from "vitest";
import { estimateSatelliteSystemCapacity } from "../src/formation/satellite-system-capacity";

describe("system-wide satellite capacity upper bound", () => {
  const base = {
    stellarMassKg: 1.98847e30,
    satelliteBulkDensityKgM3: 3000,
    radialEdgesM: [1e10, 2e10, 3e10, 4e10, 5e10],
    residualDustSurfaceDensityKgM2: [100, 100, 100, 100],
    planets: [
      { id: "inner", massKg: 5.9722e24, radiusM: 6.371e6, semiMajorAxisM: 2.5e10, eccentricity: 0.01 },
      { id: "outer", massKg: 1.898e27, radiusM: 7.1492e7, semiMajorAxisM: 4.5e10, eccentricity: 0.02 }
    ]
  } as const;

  it("returns explicit resolution-dependent system maxima without inventing formed moons", () => {
    const result = estimateSatelliteSystemCapacity(base);
    expect(result.status).toBe("upper-bound-only");
    expect(result.thresholds).toHaveLength(4);
    expect(result.thresholds.every(item => Number.isInteger(item.systemMaximumCount))).toBe(true);
    expect(result.thresholds[0].systemMaximumCount).toBeGreaterThanOrEqual(
      result.thresholds[1].systemMaximumCount
    );
    expect(result.allocatedFeedingZoneSolidMassKg).toBeLessThanOrEqual(
      result.residualDiskSolidMassKg * (1 + 1e-12)
    );
    expect(result.planets).toHaveLength(2);
  });

  it("does not double-count overlapping feeding zones", () => {
    const result = estimateSatelliteSystemCapacity({
      ...base,
      planets: [
        { ...base.planets[0], semiMajorAxisM: 2.5e10 },
        { ...base.planets[1], semiMajorAxisM: 2.6e10 }
      ]
    });
    expect(result.allocatedFeedingZoneSolidMassKg).toBeLessThanOrEqual(
      result.residualDiskSolidMassKg * (1 + 1e-12)
    );
  });

  it("returns zero capacity when no residual solids remain", () => {
    const result = estimateSatelliteSystemCapacity({
      ...base,
      residualDustSurfaceDensityKgM2: [0, 0, 0, 0]
    });
    expect(result.thresholds.every(item => item.systemMaximumCount === 0)).toBe(true);
  });
});
