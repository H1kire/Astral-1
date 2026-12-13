import { describe, expect, it } from "vitest";
import { evolvePlanetaryThermalState } from "../src/formation/planetary-thermal-evolution";

const earthLike = {
  id: "thermal-earth",
  solidMassKg: 5.9722e24,
  physicalRadiusM: 6.371e6,
  initialInteriorTemperatureK: 4000,
  equilibriumTemperatureK: 255,
  initialRadiogenicPowerW: 2e13,
  radiogenicHalfLifeSeconds: 1.5e9 * 365.25 * 24 * 3600,
  thermalRelaxationTimeSeconds: 4.5e9 * 365.25 * 24 * 3600,
  evolutionDurationSeconds: 4.5e9 * 365.25 * 24 * 3600,
  integrationSteps: 256
} as const;

describe("PSFE stage 7C planetary thermal evolution", () => {
  it("cools toward equilibrium when radiogenic heating is absent", () => {
    const result = evolvePlanetaryThermalState({
      ...earthLike,
      initialRadiogenicPowerW: 0
    });
    expect(result.finalInteriorTemperatureK).toBeLessThan(earthLike.initialInteriorTemperatureK);
    expect(result.finalInteriorTemperatureK).toBeGreaterThanOrEqual(earthLike.equilibriumTemperatureK);
    expect(result.finalSurfaceHeatFluxWm2).toBeGreaterThan(0);
  });

  it("radiogenic heating raises the final temperature relative to an unheated body", () => {
    const cold = evolvePlanetaryThermalState({ ...earthLike, initialRadiogenicPowerW: 0 });
    const heated = evolvePlanetaryThermalState(earthLike);
    expect(heated.finalInteriorTemperatureK).toBeGreaterThan(cold.finalInteriorTemperatureK);
    expect(heated.finalRadiogenicPowerW).toBeLessThan(earthLike.initialRadiogenicPowerW);
  });

  it("accounts for radiogenic energy, thermal storage and radiated energy", () => {
    const result = evolvePlanetaryThermalState(earthLike);
    expect(Math.abs(result.energyConservationErrorJ) /
      Math.max(result.radiogenicEnergyAddedJ, result.energyRadiatedJ, 1)).toBeLessThan(1e-10);
    expect(result.energyRadiatedJ).toBeGreaterThan(0);
    expect(result.history).toHaveLength(earthLike.integrationSteps + 1);
  });

  it("is deterministic and rejects invalid thermal states or unbounded resolution", () => {
    expect(evolvePlanetaryThermalState(earthLike)).toEqual(evolvePlanetaryThermalState(earthLike));
    expect(() => evolvePlanetaryThermalState({
      ...earthLike, initialInteriorTemperatureK: 100
    })).toThrow(RangeError);
    expect(() => evolvePlanetaryThermalState({
      ...earthLike, integrationSteps: 10_000
    })).toThrow(RangeError);
  });
});
