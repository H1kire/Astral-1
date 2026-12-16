import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT } from "../src/formation/disk-model";
import { formSatellitesFromCircumplanetaryDisk } from "../src/formation/satellite-formation";

const base = {
  id: "jovian-system",
  parentMassKg: 1.89813e27,
  parentRadiusM: 6.9911e7,
  parentSemiMajorAxisM: 5.2 * ASTRONOMICAL_UNIT,
  stellarMassKg: 1.98847e30,
  satelliteBulkDensityKgM3: 3000,
  radialEdgesM: [1e8, 2e8, 4e8, 8e8, 1.6e9, 3.2e9],
  solidSurfaceDensityKgM2: [1000, 5000, 1000, 10000, 1000],
  diskLifetimeSeconds: 1e6 * 365.25 * 24 * 3600,
  evolutionDurationSeconds: 5e6 * 365.25 * 24 * 3600
} as const;

describe("PSFE stage 8A circumplanetary satellite formation", () => {
  it("computes the Hill and fluid Roche limits and keeps moons in the stable region", () => {
    const result = formSatellitesFromCircumplanetaryDisk(base);
    expect(result.hillRadiusM).toBeGreaterThan(result.parentRadiusM);
    expect(result.stableOuterRadiusM).toBeCloseTo(0.4 * result.hillRadiusM, 10);
    expect(result.fluidRocheLimitM).toBeGreaterThan(result.parentRadiusM);
    for (const moon of result.satellites) {
      expect(moon.semiMajorAxisM).toBeGreaterThan(result.fluidRocheLimitM);
      expect(moon.semiMajorAxisM).toBeLessThanOrEqual(result.stableOuterRadiusM);
      expect(moon.physicalRadiusM).toBeGreaterThan(0);
      expect(moon.orbitalPeriodSeconds).toBeGreaterThan(0);
    }
  });

  it("conserves the circumplanetary solid mass across rings, moons and residual disk", () => {
    const result = formSatellitesFromCircumplanetaryDisk(base);
    expect(Math.abs(result.massConservationErrorKg) /
      result.initialDiskSolidMassKg).toBeLessThan(1e-12);
    const accountedMassKg = result.ringReservoirMassKg + result.formedSatelliteMassKg +
      result.remainingDiskSolidMassKg;
    expect(Math.abs(accountedMassKg - result.initialDiskSolidMassKg) /
      result.initialDiskSolidMassKg).toBeLessThan(1e-12);
    expect(result.formedSatelliteMassKg).toBeGreaterThan(0);
    expect(result.remainingDiskSolidMassKg).toBeGreaterThanOrEqual(0);
  });

  it("is deterministic and has no artificial satellite-count ceiling while enforcing mutual-Hill spacing", () => {
    const edges = Array.from({ length: 25 }, (_, index) => 1.5e8 * Math.pow(1.075, index));
    const density = Array.from({ length: 24 }, (_, index) => index % 2 === 0 ? 100 : 1000);
    const input = { ...base, radialEdgesM: edges, solidSurfaceDensityKgM2: density, mutualHillSpacingFactor: 2 };
    const first = formSatellitesFromCircumplanetaryDisk(input);
    const second = formSatellitesFromCircumplanetaryDisk(input);
    expect(first).toEqual(second);
    expect(first.candidateAnnulusCount).toBeGreaterThan(4);
    expect(first.satellites.length).toBeGreaterThan(4);
    for (let i = 1; i < first.satellites.length; i += 1) {
      const a = first.satellites[i - 1], b = first.satellites[i];
      const mutualHill = 0.5 * (a.semiMajorAxisM + b.semiMajorAxisM) *
        Math.cbrt((a.massKg + b.massKg) / (3 * base.parentMassKg));
      expect(b.semiMajorAxisM - a.semiMajorAxisM).toBeGreaterThan(5 * mutualHill);
    }
  });

  it("returns inward-migrated moons to the Roche ring reservoir when they cross the limit", () => {
    const result = formSatellitesFromCircumplanetaryDisk({
      ...base,
      migrationTimescaleSeconds: 1e4
    });
    expect(result.satellites).toHaveLength(0);
    expect(result.migratedIntoRingCount).toBeGreaterThan(0);
    expect(result.ringReservoirMassKg).toBeGreaterThan(0);
    expect(result.remainingDiskSolidMassKg).toBeGreaterThanOrEqual(0);
  });

  it("rejects malformed radial grids and negative density", () => {
    expect(() => formSatellitesFromCircumplanetaryDisk({
      ...base, radialEdgesM: [1e8, 2e8, 1.5e8]
    })).toThrow(RangeError);
    expect(() => formSatellitesFromCircumplanetaryDisk({
      ...base, solidSurfaceDensityKgM2: [1000, -1, 1000, 5000, 1000]
    })).toThrow(RangeError);
    expect(() => formSatellitesFromCircumplanetaryDisk({
      ...base, diskLifetimeSeconds: base.evolutionDurationSeconds * 2
    })).toThrow(RangeError);
  });
});
