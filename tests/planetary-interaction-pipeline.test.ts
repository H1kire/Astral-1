import { describe, expect, it } from "vitest";
import { runPlanetaryInteractionPipeline } from "../src/formation/planetary-interaction-pipeline";

describe("global planetary interaction pipeline", () => {
  it("archives a deterministic empty event set without inventing satellites", () => {
    const result = runPlanetaryInteractionPipeline();
    expect(result.eventCount).toBe(0);
    expect(result.satelliteCount).toBe(0);
    expect(result.capturedSmallBodyCount).toBe(0);
    expect(result.capturedPlanetCount).toBe(0);
    expect(result.survivingDiskCount).toBe(0);
    expect(result.depletedDiskCount).toBe(0);
  });

  it("routes supplied disk events through accretion and evolution solvers", () => {
    const result = runPlanetaryInteractionPipeline({
      circumplanetaryAccretion: [{
        id: "cpd-growth", initialDiskMassKg: 1e20, incomingCircumstellarMassKg: 1e19,
        captureFraction: 0.5, diskRetentionFraction: 0.8, directPlanetAccretionFraction: 0.5
      }],
      circumplanetaryEvolution: [{
        id: "cpd-survival", initialDiskMassKg: 1e20, durationSeconds: 1e10,
        planetAccretionRateKgPerSecond: 1, photoevaporationRateKgPerSecond: 0.1,
        tidalStrippingRateKgPerSecond: 0.1, transferToOtherDiskRateKgPerSecond: 0.1,
        returnToCircumstellarDiskFraction: 0.5
      }]
    });
    expect(result.eventCount).toBe(2);
    expect(result.circumplanetaryAccretion[0].finalDiskMassKg).toBeGreaterThan(1e20);
    expect(result.survivingDiskCount).toBe(1);
    // Floating-point summation at ~1e20 kg has an ULP far above 1e-5 kg.
    // Validate conservation relative to the reservoir scale, not with an impossible absolute tolerance.
    expect(Math.abs(result.circumplanetaryEvolution[0].massConservationErrorKg) / 1e20).toBeLessThan(1e-12);
  });
});
