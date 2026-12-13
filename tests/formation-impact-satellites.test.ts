import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, DISK_G } from "../src/formation/disk-model";
import { formSatelliteFromImpactDebris } from "../src/formation/impact-satellite-formation";

const parent = {
  id: "impact-moon",
  parentMassKg: 5.9722e24,
  parentRadiusM: 6.371e6,
  parentSemiMajorAxisM: ASTRONOMICAL_UNIT,
  stellarMassKg: 1.98847e30,
  satelliteBulkDensityKgM3: 3000,
  debrisMassKg: 7e22,
  boundDebrisFraction: 0.7,
  specificAngularMomentumM2PerSecond: 1.1e11,
  specificOrbitalEnergyJPerKg: -1e6,
  satelliteAccretionEfficiency: 0.65
} as const;

describe("PSFE stage 8B impact-generated satellites", () => {
  it("forms a moon from bound debris outside the Roche limit", () => {
    const result = formSatelliteFromImpactDebris(parent);
    expect(result.boundDebrisMassKg).toBeGreaterThan(0);
    expect(result.circularizationRadiusM).toBeGreaterThan(result.fluidRocheLimitM);
    expect(result.satellite).not.toBeNull();
    expect(result.satelliteMassKg).toBeGreaterThan(0);
    expect(result.satellite?.origin).toBe("giant-impact-debris");
  });

  it("keeps bound debris inside the Roche limit in a ring reservoir", () => {
    const result = formSatelliteFromImpactDebris({
      ...parent, specificAngularMomentumM2PerSecond: 5e10
    });
    expect(result.satellite).toBeNull();
    expect(result.ringMassKg).toBeGreaterThan(0);
  });

  it("does not create a moon from unbound impact debris", () => {
    const result = formSatelliteFromImpactDebris({
      ...parent, specificOrbitalEnergyJPerKg: 1e5
    });
    expect(result.satellite).toBeNull();
    expect(result.unboundDebrisMassKg).toBe(parent.debrisMassKg);
    expect(result.boundDebrisMassKg).toBe(0);
  });

  it("conserves debris mass across all outcomes", () => {
    const result = formSatelliteFromImpactDebris(parent);
    const accounted = result.unboundDebrisMassKg + result.reaccretedMassKg +
      result.ringMassKg + result.satelliteMassKg + result.residualDebrisMassKg +
      result.unstableDebrisMassKg;
    expect(Math.abs(parent.debrisMassKg - accounted) / parent.debrisMassKg).toBeLessThan(1e-12);
    expect(Math.abs(result.massConservationErrorKg) / parent.debrisMassKg).toBeLessThan(1e-12);
  });

  it("rejects invalid debris fractions and angular momentum", () => {
    expect(() => formSatelliteFromImpactDebris({
      ...parent, boundDebrisFraction: 1.5
    })).toThrow(RangeError);
    expect(() => formSatelliteFromImpactDebris({
      ...parent, specificAngularMomentumM2PerSecond: 0
    })).toThrow(RangeError);
  });
});
