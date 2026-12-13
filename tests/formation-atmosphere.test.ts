import { describe, expect, it } from "vitest";
import { evolvePlanetaryAtmosphere } from "../src/formation/atmosphere-evolution";

const earthLike = {
  id: "atmosphere-test",
  solidMassKg: 5.9722e24,
  solidRadiusM: 6.371e6,
  semiMajorAxisM: 149_597_870_700,
  stellarLuminosityW: 3.828e26,
  stellarAgeAtStartSeconds: 1e6 * 365.25 * 24 * 3600,
  evolutionDurationSeconds: 1e9 * 365.25 * 24 * 3600,
  initialAtmosphereMassKg: 5e18,
  initialAtmosphereComposition: {
    hydrogenHelium: 0.01, waterVapour: 0.05, carbonDioxide: 0.14, nitrogen: 0.8
  },
  diskGasAvailableKg: 1e25,
  diskGasLifetimeSeconds: 3e6 * 365.25 * 24 * 3600,
  solidVolatileReservoirKg: 1e22,
  outgassingFraction: 0.02,
  outgassedVolatileComposition: {
    waterVapour: 0.7, carbonDioxide: 0.2, nitrogen: 0.1
  },
  xuvSaturatedLuminosityW: 3.828e23,
  integrationSteps: 256
} as const;

describe("PSFE stage 7B atmosphere evolution", () => {
  it("captures a bounded amount of disk gas and conserves atmospheric mass", () => {
    const result = evolvePlanetaryAtmosphere(earthLike);
    expect(result.gasCapturedKg).toBeGreaterThan(0);
    expect(result.gasCapturedKg).toBeLessThanOrEqual(earthLike.diskGasAvailableKg);
    expect(Math.abs(result.massConservationErrorKg) /
      Math.max(result.atmosphericMassKg, 1)).toBeLessThan(1e-10);
    expect(result.finalPlanetMassKg).toBeGreaterThan(result.solidMassKg);
  });

  it("caps each integration step by the supplied viscous gas flow rate", () => {
    const rateLimitKgPerSecond = 1e8;
    const diskGasLifetimeSeconds = 1e6;
    const result = evolvePlanetaryAtmosphere({
      ...earthLike,
      evolutionDurationSeconds: 2e6,
      diskGasLifetimeSeconds,
      diskGasAvailableKg: 1e25,
      kelvinHelmholtzTimescaleSeconds: 1e3,
      gasAccretionRateLimitKgPerSecond: rateLimitKgPerSecond
    });
    expect(result.gasCapturedKg).toBeGreaterThan(0);
    expect(result.gasCapturedKg).toBeLessThanOrEqual(
      rateLimitKgPerSecond * diskGasLifetimeSeconds * (1 + 1e-12)
    );
    expect(Math.abs(result.massConservationErrorKg) / earthLike.solidMassKg).toBeLessThan(1e-12);
  });

  it("does not accrete nebular gas when the local supply rate is zero", () => {
    const result = evolvePlanetaryAtmosphere({
      ...earthLike,
      gasAccretionRateLimitKgPerSecond: 0
    });
    expect(result.gasCapturedKg).toBe(0);
  });

  it("accounts for volatile outgassing and exposes secondary atmosphere species", () => {
    const result = evolvePlanetaryAtmosphere(earthLike);
    expect(result.outgassedVolatileMassKg).toBe(2e20);
    expect(result.secondaryAtmosphereMassKg).toBeGreaterThan(0);
    expect(result.speciesMassKg.waterVapourKg).toBeGreaterThan(0);
    expect(result.speciesMassKg.carbonDioxideKg).toBeGreaterThan(0);
  });

  it("transfers outgassed volatiles from the solid reservoir without creating mass", () => {
    const result = evolvePlanetaryAtmosphere(earthLike);
    expect(result.solidMassKg).toBeLessThan(earthLike.solidMassKg);
    const initialMass = earthLike.solidMassKg + earthLike.initialAtmosphereMassKg;
    const finalAndLostMass = result.solidMassKg + result.atmosphericMassKg +
      result.massEscapedKg + result.massStrippedByImpactKg;
    const suppliedMass = initialMass + result.gasCapturedKg;
    expect(Math.abs(suppliedMass - finalAndLostMass) / suppliedMass).toBeLessThan(1e-12);
  });

  it("applies impact stripping as a bounded atmospheric mass sink", () => {
    const baseline = evolvePlanetaryAtmosphere({ ...earthLike, impactEnergyJ: 0 });
    const impacted = evolvePlanetaryAtmosphere({
      ...earthLike,
      impactEnergyJ: 1e28,
      impactElapsedTimeSeconds: 0,
      impactCouplingEfficiency: 0.5
    });
    expect(impacted.massStrippedByImpactKg).toBeGreaterThan(0);
    expect(impacted.massStrippedByImpactKg).toBeLessThanOrEqual(
      impacted.atmosphericMassKg + impacted.massStrippedByImpactKg
    );
    expect(impacted.atmosphericMassKg).toBeLessThan(baseline.atmosphericMassKg);
  });

  it("produces deterministic bounded history, pressure, scale height and escape diagnostics", () => {
    const first = evolvePlanetaryAtmosphere(earthLike);
    const second = evolvePlanetaryAtmosphere(earthLike);
    expect(first).toEqual(second);
    expect(first.history).toHaveLength(earthLike.integrationSteps + 1);
    expect(first.surfacePressurePa).toBeGreaterThan(0);
    expect(first.atmosphericScaleHeightM).toBeGreaterThan(0);
    expect(first.jeansParameter.hydrogenHelium).toBeGreaterThan(0);
    expect(first.jeansParameter.carbonDioxide).toBeGreaterThan(first.jeansParameter.hydrogenHelium);
    expect(first.integrationStepCount).toBe(earthLike.integrationSteps);
  });

  it("retains a heavier atmosphere more readily when XUV forcing is weaker", () => {
    const strong = evolvePlanetaryAtmosphere({
      ...earthLike, xuvSaturatedLuminosityW: 1e26
    });
    const weak = evolvePlanetaryAtmosphere({
      ...earthLike, xuvSaturatedLuminosityW: 1e20
    });
    expect(weak.atmosphericMassKg).toBeGreaterThan(strong.atmosphericMassKg);
  });

  it("rejects invalid inventories, fractions, times and unbounded integration", () => {
    expect(() => evolvePlanetaryAtmosphere({ ...earthLike, solidMassKg: 0 })).toThrow(RangeError);
    expect(() => evolvePlanetaryAtmosphere({
      ...earthLike,
      initialAtmosphereComposition: {
        hydrogenHelium: 0.5, waterVapour: 0.5, carbonDioxide: 0.5, nitrogen: 0
      }
    })).toThrow(RangeError);
    expect(() => evolvePlanetaryAtmosphere({
      ...earthLike, diskGasLifetimeSeconds: earthLike.evolutionDurationSeconds * 1.1
    })).toThrow(RangeError);
    expect(() => evolvePlanetaryAtmosphere({ ...earthLike, integrationSteps: 100_000 })).toThrow(RangeError);
  });
});
