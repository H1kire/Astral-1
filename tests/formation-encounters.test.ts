import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT } from "../src/formation/disk-model";
import { resolveGravitationalEncounters } from "../src/formation/encounter-dynamics";
import type { EncounterBodyInput } from "../src/formation/encounter-dynamics";

const earth = (overrides: Partial<EncounterBodyInput> = {}): EncounterBodyInput => ({
  id: "earth",
  semiMajorAxisM: ASTRONOMICAL_UNIT,
  massKg: 5.9722e24,
  eccentricity: 0.0167,
  inclinationRad: 0,
  meanAnomalyRad: 0.2,
  physicalRadiusM: 6.371e6,
  ...overrides
});

describe("PSFE stage 6B direct encounter dynamics", () => {
  it("integrates a bound planet-star orbit with finite updated orbital elements", () => {
    const result = resolveGravitationalEncounters(1.98847e30, [earth()], 1e7, {
      maximumTimeStepSeconds: 1e5
    });
    expect(result.remainingBodies).toHaveLength(1);
    expect(result.remainingBodies[0].status).toBe("bound");
    expect(result.initialTotalMassKg).toBeCloseTo(1.98847e30 + earth().massKg, 12);
    expect(result.starState.id).toBe("star");
    expect(result.starState.massKg).toBe(result.starMassKg);
    expect([result.starState.positionM.x, result.starState.positionM.y,
      result.starState.positionM.z, result.starState.velocityMPerSecond.x,
      result.starState.velocityMPerSecond.y, result.starState.velocityMPerSecond.z]
      .every(Number.isFinite)).toBe(true);
    expect(Math.abs(result.remainingBodies[0].semiMajorAxisM! - ASTRONOMICAL_UNIT) / ASTRONOMICAL_UNIT).toBeLessThan(1e-4);
    expect(result.remainingBodies[0].eccentricity).toBeCloseTo(0.0167, 3);
    expect(result.substepCount).toBeGreaterThan(1);
  });

  it("merges physically overlapping embryos and conserves their combined mass", () => {
    const first = earth({
      id: "a", semiMajorAxisM: ASTRONOMICAL_UNIT, meanAnomalyRad: 0,
      physicalRadiusM: 0.02 * ASTRONOMICAL_UNIT
    });
    const second = earth({
      id: "b", semiMajorAxisM: ASTRONOMICAL_UNIT, meanAnomalyRad: 0.02,
      physicalRadiusM: 0.02 * ASTRONOMICAL_UNIT
    });
    const result = resolveGravitationalEncounters(1.98847e30, [first, second], 1e5);
    expect(result.mergerCount).toBe(1);
    expect(result.remainingBodies).toHaveLength(1);
    expect(result.remainingBodies[0].id).toBe("a+b");
    expect(result.remainingBodies[0].massKg).toBeCloseTo(2 * first.massKg, 8);
    expect(result.events[0].type).toBe("collision-merger");
    expect(result.events[0].impact).toBeDefined();
    expect(result.events[0].impact?.relativeSpeedMps).toBeGreaterThan(0);
    expect(result.events[0].impact?.targetMassKg).toBeGreaterThan(0);
    expect(result.events[0].impact?.disruptionSpecificEnergyJPerKg).toBeGreaterThan(0);
    expect(Math.hypot(
      result.remainingBodies[0].spinAngularMomentumKgM2PerSecond.x,
      result.remainingBodies[0].spinAngularMomentumKgM2PerSecond.y,
      result.remainingBodies[0].spinAngularMomentumKgM2PerSecond.z
    )).toBeGreaterThan(0);
    expect(result.angularMomentumErrorKgM2PerSecond).toBeLessThan(
      Math.hypot(
        result.initialAngularMomentumKgM2PerSecond.x,
        result.initialAngularMomentumKgM2PerSecond.y,
        result.initialAngularMomentumKgM2PerSecond.z
      ) * 1e-10
    );
  });

  it("accounts for stellar impacts by transferring mass to the star", () => {
    const impactor = earth({
      id: "falling-body",
      semiMajorAxisM: 0.004 * ASTRONOMICAL_UNIT,
      eccentricity: 0,
      physicalRadiusM: 7e6,
      meanAnomalyRad: 0
    });
    const result = resolveGravitationalEncounters(1.98847e30, [impactor], 1e4, {
      maximumTimeStepSeconds: 100,
      stellarRadiusM: 6.957e8
    });
    expect(result.stellarImpactCount).toBe(1);
    expect(result.starMassKg).toBeGreaterThan(1.98847e30);
    expect(result.remainingBodies).toHaveLength(0);
  });

  it("detects and integrates close mutual-Hill encounters instead of applying arbitrary kicks", () => {
    const result = resolveGravitationalEncounters(1.98847e30, [
      earth({ id: "near-a", massKg: 1e26, eccentricity: 0, meanAnomalyRad: 0, physicalRadiusM: 1e6 }),
      earth({ id: "near-b", massKg: 1e26, eccentricity: 0, meanAnomalyRad: 0.02, physicalRadiusM: 1e6 })
    ], 1e6, { maximumTimeStepSeconds: 1e5 });
    expect(result.closeEncounterCount).toBeGreaterThan(0);
    expect(result.events.some(event => event.type === "close-encounter")).toBe(true);
  });

  it("is deterministic and conserves total angular momentum across the encounter ledger", () => {
    const bodies = [
      earth({ id: "inner", semiMajorAxisM: 1 * ASTRONOMICAL_UNIT, meanAnomalyRad: 0.4 }),
      earth({ id: "outer", semiMajorAxisM: 1.7 * ASTRONOMICAL_UNIT, massKg: 2e25, meanAnomalyRad: 2.1, eccentricity: 0.12 })
    ];
    const first = resolveGravitationalEncounters(1.98847e30, bodies, 2e7, {
      maximumTimeStepSeconds: 2e5
    });
    const second = resolveGravitationalEncounters(1.98847e30, bodies, 2e7, {
      maximumTimeStepSeconds: 2e5
    });
    expect(first).toEqual(second);
    const initialAngularMomentum = Math.hypot(
      first.initialAngularMomentumKgM2PerSecond.x,
      first.initialAngularMomentumKgM2PerSecond.y,
      first.initialAngularMomentumKgM2PerSecond.z
    );
    expect(first.angularMomentumErrorKgM2PerSecond).toBeLessThan(initialAngularMomentum * 1e-6);
  });

  it("rejects invalid orbital inputs and bounded-step overflow", () => {
    expect(() => resolveGravitationalEncounters(0, [earth()], 1e6)).toThrow(RangeError);
    expect(() => resolveGravitationalEncounters(1.98847e30, [earth({ eccentricity: 1 })], 1e6)).toThrow(RangeError);
    expect(() => resolveGravitationalEncounters(1.98847e30, [earth()], 1e9, {
      maximumTimeStepSeconds: 1,
      maximumSubsteps: 1
    })).toThrow(RangeError);
  });
});
