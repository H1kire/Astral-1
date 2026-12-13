import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, DISK_G } from "../src/formation/disk-model";
import { evolveSatelliteTides } from "../src/formation/satellite-tidal-evolution";

const base = {
  id: "jupiter-io-tides",
  parentMassKg: 1.89813e27,
  parentRadiusM: 6.9911e7,
  parentSemiMajorAxisM: 5.2 * ASTRONOMICAL_UNIT,
  stellarMassKg: 1.98847e30,
  parentSpinAngularVelocityRadPerSecond: 2 * Math.PI / (9.9 * 3600),
  parentMomentOfInertiaFactor: 0.25,
  satelliteMassKg: 8.93e22,
  satelliteRadiusM: 1.8216e6,
  satelliteSemiMajorAxisM: 4.217e8,
  satelliteBulkDensityKgM3: 3528,
  loveNumberK2: 0.38,
  tidalQualityFactorQ: 1e5,
  evolutionDurationSeconds: 1e12,
  integrationSteps: 512
} as const;

describe("PSFE stage 8C satellite tidal evolution", () => {
  it("moves a moon outward when the parent spins faster than its orbit", () => {
    const result = evolveSatelliteTides(base);
    expect(result.finalSemiMajorAxisM).toBeGreaterThan(base.satelliteSemiMajorAxisM);
    expect(result.terminalEvent).not.toBe("roche-limit");
  });

  it("moves a moon inward when the parent spins slower than its orbit", () => {
    const result = evolveSatelliteTides({
      ...base, parentSpinAngularVelocityRadPerSecond: 1e-6
    });
    expect(result.finalSemiMajorAxisM).toBeLessThan(base.satelliteSemiMajorAxisM);
  });

  it("conserves total angular momentum while dissipating mechanical energy", () => {
    const result = evolveSatelliteTides(base);
    expect(Math.abs(result.angularMomentumConservationErrorKgM2PerSecond) /
      result.initialTotalAngularMomentumKgM2PerSecond).toBeLessThan(1e-12);
    expect(result.dissipatedMechanicalEnergyJ).toBeGreaterThanOrEqual(0);
    expect(result.finalMechanicalEnergyJ).toBeLessThanOrEqual(result.initialMechanicalEnergyJ);
  });

  it("stops immediately at synchronous rotation", () => {
    const n = Math.sqrt(DISK_G * base.parentMassKg / base.satelliteSemiMajorAxisM ** 3);
    const result = evolveSatelliteTides({
      ...base, parentSpinAngularVelocityRadPerSecond: n
    });
    expect(result.terminalEvent).toBe("synchronized");
    expect(result.finalSemiMajorAxisM).toBe(base.satelliteSemiMajorAxisM);
    expect(result.integrationStepCount).toBe(0);
  });

  it("rejects satellites outside the Roche/Hill stability interval and invalid bounds", () => {
    expect(() => evolveSatelliteTides({
      ...base, satelliteSemiMajorAxisM: base.parentRadiusM
    })).toThrow(RangeError);
    expect(() => evolveSatelliteTides({
      ...base, integrationSteps: 10_000
    })).toThrow(RangeError);
    expect(() => evolveSatelliteTides({
      ...base, tidalQualityFactorQ: 0
    })).toThrow(RangeError);
  });
});
