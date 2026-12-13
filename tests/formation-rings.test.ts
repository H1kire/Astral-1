import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT } from "../src/formation/disk-model";
import { evolvePlanetaryRing } from "../src/formation/ring-system";

const base = {
  id: "saturn-like-ring",
  parentMassKg: 5.6834e26,
  parentRadiusM: 5.8232e7,
  parentSemiMajorAxisM: 9.58 * ASTRONOMICAL_UNIT,
  stellarMassKg: 1.98847e30,
  satelliteBulkDensityKgM3: 1000,
  initialRingMassKg: 1e21,
  ringInnerRadiusM: 8e7,
  ringOuterRadiusM: 1.1e8,
  particleBulkDensityKgM3: 900,
  characteristicParticleRadiusM: 1,
  particleVelocityDispersionMPerSecond: 1,
  effectiveViscosityAlpha: 1e-4,
  evolutionDurationSeconds: 1e13,
  satelliteAccretionEfficiency: 0.65
} as const;

describe("PSFE stage 8D planetary ring evolution", () => {
  it("computes Roche/Hill limits, particle scale height and optical depth", () => {
    const result = evolvePlanetaryRing(base);
    expect(result.fluidRocheLimitM).toBeGreaterThan(base.ringOuterRadiusM);
    expect(result.stableOuterRadiusM).toBeGreaterThan(result.fluidRocheLimitM);
    expect(result.particleScaleHeightM).toBeGreaterThan(0);
    expect(result.initialVerticalOpticalDepth).toBeGreaterThan(0);
    expect(result.effectiveKinematicViscosityM2PerSecond).toBeGreaterThan(0);
  });

  it("transfers ring material beyond the Roche limit and may form a moon", () => {
    const result = evolvePlanetaryRing(base);
    expect(result.massTransferredBeyondRocheKg).toBeGreaterThan(0);
    expect(result.finalRingMassKg).toBeLessThan(base.initialRingMassKg);
    expect(result.finalVerticalOpticalDepth).toBeLessThan(result.initialVerticalOpticalDepth);
    expect(result.finalOuterRingRadiusM).toBeGreaterThan(base.ringOuterRadiusM);
    expect(result.satellite).not.toBeNull();
    expect(result.satellite?.semiMajorAxisM).toBeGreaterThan(result.fluidRocheLimitM);
    expect(result.satellite?.semiMajorAxisM).toBeLessThan(result.stableOuterRadiusM);
  });

  it("conserves mass across remaining ring, moon and residual debris", () => {
    const result = evolvePlanetaryRing(base);
    const accounted = result.finalRingMassKg + result.satelliteMassFormedKg +
      result.residualDebrisMassKg;
    expect(Math.abs(accounted - base.initialRingMassKg) / base.initialRingMassKg).toBeLessThan(1e-12);
    expect(Math.abs(result.massConservationErrorKg) / base.initialRingMassKg).toBeLessThan(1e-12);
  });

  it("retains all transferred material as debris when moon formation is disabled", () => {
    const result = evolvePlanetaryRing({
      ...base, satelliteAccretionEfficiency: 0
    });
    expect(result.satellite).toBeNull();
    expect(result.satelliteMassFormedKg).toBe(0);
    expect(result.residualDebrisMassKg).toBe(result.massTransferredBeyondRocheKg);
  });

  it("rejects a ring extending outside Roche and invalid physical inputs", () => {
    expect(() => evolvePlanetaryRing({
      ...base, ringOuterRadiusM: 2e8
    })).toThrow(RangeError);
    expect(() => evolvePlanetaryRing({
      ...base, effectiveViscosityAlpha: 0
    })).toThrow(RangeError);
    expect(() => evolvePlanetaryRing({
      ...base, ringInnerRadiusM: base.parentRadiusM - 1
    })).toThrow(RangeError);
  });
});
