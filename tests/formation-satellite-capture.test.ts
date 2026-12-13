import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, DISK_G } from "../src/formation/disk-model";
import { captureSatelliteWithDissipation } from "../src/formation/satellite-capture";

const base = {
  id: "captured-moon",
  parentMassKg: 1.89813e27,
  parentRadiusM: 6.9911e7,
  parentSemiMajorAxisM: 5.2 * ASTRONOMICAL_UNIT,
  stellarMassKg: 1.98847e30,
  satelliteBulkDensityKgM3: 3000,
  incomingMassKg: 1e22,
  incomingPericenterM: 5e8,
  hyperbolicExcessSpeedMPerSecond: 100,
  dissipatedEnergyJ: 1e25
} as const;

describe("PSFE stage 8B dissipative satellite capture", () => {
  it("captures a passing body when energy loss creates a stable bound orbit", () => {
    const result = captureSatelliteWithDissipation(base);
    expect(result.minimumDissipationForCaptureJ).toBeGreaterThan(0);
    expect(result.captured).toBe(true);
    expect(result.failureReason).toBeNull();
    expect(result.satellite?.specificOrbitalEnergyJPerKg).toBeLessThan(0);
    expect(result.satellite?.pericenterM).toBeGreaterThan(result.fluidRocheLimitM);
    expect(result.satellite?.apocenterM).toBeLessThan(result.stableOuterRadiusM);
  });

  it("rejects capture when dissipated energy is insufficient", () => {
    const result = captureSatelliteWithDissipation({
      ...base, dissipatedEnergyJ: 1
    });
    expect(result.captured).toBe(false);
    expect(result.failureReason).toBe("insufficient-energy-loss");
  });

  it("rejects an orbit whose post-capture pericenter lies inside the Roche limit", () => {
    const result = captureSatelliteWithDissipation({
      ...base,
      incomingPericenterM: 1e8,
      hyperbolicExcessSpeedMPerSecond: 100,
      dissipatedEnergyJ: 1e25
    });
    expect(result.captured).toBe(false);
    expect(result.failureReason).toBe("inside-roche-limit");
  });

  it("rejects an orbit that extends beyond the stable Hill region", () => {
    const result = captureSatelliteWithDissipation({
      ...base,
      incomingPericenterM: 1e10,
      hyperbolicExcessSpeedMPerSecond: 100,
      dissipatedEnergyJ: 1e25
    });
    expect(result.captured).toBe(false);
    expect(result.failureReason).toBe("outside-stable-region");
  });

  it("rejects impossible energy loss at fixed angular momentum and parent impact", () => {
    expect(() => captureSatelliteWithDissipation({
      ...base, dissipatedEnergyJ: 1e40
    })).toThrow(RangeError);
    const impact = captureSatelliteWithDissipation({
      ...base, incomingPericenterM: base.parentRadiusM * 0.5
    });
    expect(impact.failureReason).toBe("parent-impact");
  });
});
