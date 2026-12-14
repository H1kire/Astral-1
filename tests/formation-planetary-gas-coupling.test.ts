import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, ProtoplanetaryDisk } from "../src/formation/disk-model";
import { ProtoplanetaryDiskEvolution } from "../src/formation/disk-evolution";
import {
  calculateKelvinHelmholtzTimescaleSeconds,
  calculateRunawayAccretionFactor,
  MINIMUM_KELVIN_HELMHOLTZ_TIMESCALE_SECONDS,
  retainRadiallyOrderedResonances,
  evolveDiskPlanetGasCoupling
} from "../src/formation/planetary-gas-coupling";
import { evolveDustGrowth } from "../src/formation/dust-growth";

const makeDisk = () => new ProtoplanetaryDisk({
  stellarMassKg: 1.98847e30, stellarLuminosityW: 3.828e26, stellarRadiusM: 6.957e8,
  diskMassKg: 0.02 * 1.98847e30,
  innerRadiusM: 0.1 * ASTRONOMICAL_UNIT, outerRadiusM: 80 * ASTRONOMICAL_UNIT,
  characteristicRadiusM: 25 * ASTRONOMICAL_UNIT, alphaViscosity: 1e-3,
  dustStokesNumber: 1e-3
});

describe("PSFE stage 10C-2 time-resolved disk/planet gas coupling", () => {
  it("releases stale resonance locks when the named bodies cross", () => {
    const locks = [
      { innerBodyId: "a", outerBodyId: "b", periodRatio: 2 },
      { innerBodyId: "c", outerBodyId: "d", periodRatio: 1.5 }
    ];
    const result = retainRadiallyOrderedResonances(locks, [
      { id: "a", semiMajorAxisM: 3 * ASTRONOMICAL_UNIT },
      { id: "b", semiMajorAxisM: 2 * ASTRONOMICAL_UNIT },
      { id: "c", semiMajorAxisM: 4 * ASTRONOMICAL_UNIT },
      { id: "d", semiMajorAxisM: 8 * ASTRONOMICAL_UNIT }
    ]);
    expect(result.resonances).toEqual([locks[1]]);
    expect(result.releasedCount).toBe(1);
  });

  it("accelerates Kelvin–Helmholtz contraction as the envelope approaches runaway", () => {
    const coreMassKg = 10 * 5.9722e24;
    const baseTimescale = 1e7 * 365.25 * 24 * 60 * 60;
    expect(calculateRunawayAccretionFactor(0, coreMassKg)).toBe(1);
    expect(calculateRunawayAccretionFactor(coreMassKg, coreMassKg)).toBeCloseTo(0.25, 12);
    expect(calculateRunawayAccretionFactor(9 * coreMassKg, coreMassKg)).toBeCloseTo(0.01, 12);
    expect(calculateRunawayAccretionFactor(9 * coreMassKg, coreMassKg, 1)).toBeCloseTo(0.1, 12);
    expect(calculateRunawayAccretionFactor(9 * coreMassKg, coreMassKg, 0)).toBe(1);
    const noEnvelope = calculateKelvinHelmholtzTimescaleSeconds(baseTimescale, coreMassKg, coreMassKg, 0);
    const equalEnvelope = calculateKelvinHelmholtzTimescaleSeconds(baseTimescale, coreMassKg, coreMassKg, coreMassKg);
    const massiveEnvelope = calculateKelvinHelmholtzTimescaleSeconds(baseTimescale, coreMassKg, coreMassKg, 9 * coreMassKg);
    expect(equalEnvelope).toBe(noEnvelope / 4);
    expect(massiveEnvelope).toBe(noEnvelope / 100);
    expect(calculateKelvinHelmholtzTimescaleSeconds(1, coreMassKg, coreMassKg, 100 * coreMassKg))
      .toBe(MINIMUM_KELVIN_HELMHOLTZ_TIMESCALE_SECONDS);
  });


  it("captures gas from the live disk and closes the combined mass ledger", () => {
    const disk = makeDisk();
    const evolution = new ProtoplanetaryDiskEvolution(disk, {
      maximumTimeStepSeconds: 1e7
    });
    const result = evolveDiskPlanetGasCoupling(disk, evolution, [{
      id: "embryo-a",
      semiMajorAxisM: 5 * ASTRONOMICAL_UNIT,
      coreMassKg: 5.9722e24,
      kelvinHelmholtzTimescaleSeconds: 1e6,
      maximumEnvelopeToCoreMassRatio: 10
    }], {
      durationSeconds: 2e7,
      couplingStepSeconds: 1e7
    });
    expect(result.stepCount).toBe(2);
    expect(result.capturedGasMassKg).toBeGreaterThan(0);
    expect(result.bodies[0].finalEnvelopeMassKg)
      .toBe(result.bodies[0].capturedGasMassKg);
    expect(result.bodies[0].finalAccretionRateKgPerSecond)
      .toBeLessThanOrEqual(result.bodies[0].finalDiskSupplyLimitKgPerSecond);
    expect(result.bodies[0].finalAccretionRateKgPerSecond)
      .toBeLessThanOrEqual(result.bodies[0].finalMachida3DRateKgPerSecond);
    expect(result.bodies[0].finalAccretionRateKgPerSecond)
      .toBeLessThanOrEqual(result.bodies[0].finalMachida2DRateKgPerSecond);
    expect(result.finalDiskGasMassKg).toBeLessThan(result.initialDiskGasMassKg);
    expect(Math.abs(result.gasMassConservationErrorKg) /
      result.initialDiskGasMassKg).toBeLessThan(1e-12);
    expect(Math.abs(result.finalDiskSnapshot.planetAccretedGasKg - result.capturedGasMassKg) /
      result.capturedGasMassKg).toBeLessThan(1e-12);
  });

  it("migrates embryos on the live disk clock and feeds their updated orbits into later steps", () => {
    const disk = makeDisk();
    const evolution = new ProtoplanetaryDiskEvolution(disk, { maximumTimeStepSeconds: 1e7 });
    const initialAxis = 5 * ASTRONOMICAL_UNIT;
    const result = evolveDiskPlanetGasCoupling(disk, evolution, [{
      id: "migrating-embryo",
      semiMajorAxisM: initialAxis,
      coreMassKg: 5.9722e24,
      kelvinHelmholtzTimescaleSeconds: 1e8
    }], {
      durationSeconds: 2e7,
      couplingStepSeconds: 1e7,
      enableOrbitalMigration: true
    });
    expect(result.migrationSubstepCount).toBeGreaterThan(0);
    expect(result.migrationHistory).toHaveLength(2);
    expect(result.bodies[0].finalSemiMajorAxisM).toBeLessThan(initialAxis);
    expect(result.bodies[0].netMigrationM).toBeLessThan(0);
    expect(result.migrationHistory[1].semiMajorAxesM[0])
      .toBe(result.bodies[0].finalSemiMajorAxisM);
    expect(result.migrationHistory.every(frame =>
      frame.localGasFractions[0] > 0 && frame.localGasFractions[0] <= 1
    )).toBe(true);
  });

  it("records collective resonance state in every live-disk migration frame", () => {
    const disk = makeDisk();
    const evolution = new ProtoplanetaryDiskEvolution(disk, { maximumTimeStepSeconds: 1e7 });
    const result = evolveDiskPlanetGasCoupling(disk, evolution, [
      {
        id: "inner-resonant",
        semiMajorAxisM: 5 * ASTRONOMICAL_UNIT,
        coreMassKg: 5.9722e24,
        kelvinHelmholtzTimescaleSeconds: 1e8
      },
      {
        id: "outer-resonant",
        semiMajorAxisM: 6.7 * ASTRONOMICAL_UNIT,
        coreMassKg: 3 * 5.9722e24,
        kelvinHelmholtzTimescaleSeconds: 1e8
      }
    ], {
      durationSeconds: 2e7,
      couplingStepSeconds: 1e7,
      enableOrbitalMigration: true,
      enableResonanceCapture: true
    });
    expect(result.migrationHistory).toHaveLength(2);
    expect(result.migrationHistory.every(frame => Array.isArray(frame.activeResonances))).toBe(true);
    expect(result.migrationResonanceCaptures.every(item =>
      Number.isFinite(item.capturedAtSeconds)
    )).toBe(true);
  });

  it("keeps orbital migration disabled when the coupling option is off", () => {
    const disk = makeDisk();
    const evolution = new ProtoplanetaryDiskEvolution(disk, { maximumTimeStepSeconds: 1e7 });
    const initialAxis = 5 * ASTRONOMICAL_UNIT;
    const result = evolveDiskPlanetGasCoupling(disk, evolution, [{
      id: "stationary-embryo",
      semiMajorAxisM: initialAxis,
      coreMassKg: 5.9722e24,
      kelvinHelmholtzTimescaleSeconds: 1e8
    }], { durationSeconds: 2e7, couplingStepSeconds: 1e7 });
    expect(result.bodies[0].finalSemiMajorAxisM).toBe(initialAxis);
    expect(result.migrationSubstepCount).toBe(0);
  });

  it("caps shared accretion with the measured finite-volume radial gas flux", () => {
    const diskForReference = makeDisk();
    const referenceEvolution = new ProtoplanetaryDiskEvolution(diskForReference, {
      maximumTimeStepSeconds: 1e7
    });
    referenceEvolution.advance(1e7);
    const referenceSnapshot = referenceEvolution.snapshot();
    const radiusM = 5 * ASTRONOMICAL_UNIT;
    const edges = diskForReference.summary.radialGrid;
    const cell = edges.findIndex((edge, index) =>
      index < edges.length - 1 && radiusM >= edge && radiusM < edges[index + 1]
    );
    const expectedRate = Math.max(0, 0.5 * (
      referenceSnapshot.gasRadialFluxKgPerSecond[cell] +
      referenceSnapshot.gasRadialFluxKgPerSecond[cell + 1]
    ));

    const disk = makeDisk();
    const evolution = new ProtoplanetaryDiskEvolution(disk, {
      maximumTimeStepSeconds: 1e7
    });
    const fraction = 0.5;
    const result = evolveDiskPlanetGasCoupling(disk, evolution, [{
      id: "flux-limited-embryo",
      semiMajorAxisM: radiusM,
      coreMassKg: 5.9722e24,
      kelvinHelmholtzTimescaleSeconds: 1e9
    }], {
      durationSeconds: 1e7,
      couplingStepSeconds: 1e7,
      gasSupplyMode: "shared-throughput",
      globalFlowBudgetFraction: fraction
    });
    expect(result.peakInwardDiskFlowRateKgPerSecond).toBeCloseTo(expectedRate, 8);
    expect(result.globalDiskFlowBudgetKg).toBeCloseTo(expectedRate * 1e7 * fraction, 5);
  });

  it("shares a depleted annulus between planets without exceeding its inventory", () => {
    const disk = makeDisk();
    const evolution = new ProtoplanetaryDiskEvolution(disk, {
      maximumTimeStepSeconds: 1e7
    });
    const result = evolveDiskPlanetGasCoupling(disk, evolution, [
      {
        id: "inner",
        semiMajorAxisM: 5 * ASTRONOMICAL_UNIT,
        coreMassKg: 1e25,
        kelvinHelmholtzTimescaleSeconds: 1e5
      },
      {
        id: "outer",
        semiMajorAxisM: 5 * ASTRONOMICAL_UNIT,
        coreMassKg: 2e25,
        kelvinHelmholtzTimescaleSeconds: 1e5
      }
    ], {
      durationSeconds: 2e7,
      couplingStepSeconds: 1e7
    });
    expect(result.capturedGasMassKg).toBeLessThanOrEqual(
      result.initialDiskGasMassKg
    );
    expect(Math.abs(result.finalDiskSnapshot.planetAccretedGasKg - result.capturedGasMassKg) /
      result.capturedGasMassKg).toBeLessThan(1e-12);
    expect(result.bodies.every(body => body.capturedGasMassKg >= 0)).toBe(true);
    expect(Math.abs(result.gasMassConservationErrorKg) /
      result.initialDiskGasMassKg).toBeLessThan(1e-12);
  });

  it("is deterministic for identical initial conditions", () => {
    const run = () => {
      const disk = makeDisk();
      const evolution = new ProtoplanetaryDiskEvolution(disk, {
        maximumTimeStepSeconds: 1e7
      });
      return evolveDiskPlanetGasCoupling(disk, evolution, [{
        id: "embryo-a",
        semiMajorAxisM: 5 * ASTRONOMICAL_UNIT,
        coreMassKg: 5.9722e24,
        kelvinHelmholtzTimescaleSeconds: 1e6
      }], {
        durationSeconds: 2e7,
        couplingStepSeconds: 1e7
      });
    };
    expect(run().bodies).toEqual(run().bodies);
  });

  it("rejects invalid body radii, duplicate IDs and excessive step counts", () => {
    const disk = makeDisk();
    const create = () => new ProtoplanetaryDiskEvolution(disk);
    expect(() => evolveDiskPlanetGasCoupling(disk, create(), [{
      id: "outside", semiMajorAxisM: 100 * ASTRONOMICAL_UNIT,
      coreMassKg: 1e24, kelvinHelmholtzTimescaleSeconds: 1e6
    }], { durationSeconds: 1, couplingStepSeconds: 1 })).toThrow(RangeError);
    expect(() => evolveDiskPlanetGasCoupling(disk, create(), [
      { id: "same", semiMajorAxisM: ASTRONOMICAL_UNIT, coreMassKg: 1e24, kelvinHelmholtzTimescaleSeconds: 1e6 },
      { id: "same", semiMajorAxisM: 2 * ASTRONOMICAL_UNIT, coreMassKg: 1e24, kelvinHelmholtzTimescaleSeconds: 1e6 }
    ], { durationSeconds: 1, couplingStepSeconds: 1 })).toThrow(RangeError);
    expect(() => evolveDiskPlanetGasCoupling(disk, create(), [], {
      durationSeconds: 2, couplingStepSeconds: 1, maximumCouplingSteps: 1
    })).toThrow(RangeError);
    expect(() => evolveDiskPlanetGasCoupling(disk, create(), [], {
      durationSeconds: 1, couplingStepSeconds: 1, globalFlowBudgetFraction: 0
    })).toThrow(RangeError);
    expect(() => evolveDiskPlanetGasCoupling(disk, create(), [], {
      durationSeconds: 1, couplingStepSeconds: 1, globalFlowBudgetFraction: 1.1
    })).toThrow(RangeError);
  });

  it("accretes pebbles and gas concurrently on one disk clock", () => {
    const disk = makeDisk();
    const evolution = new ProtoplanetaryDiskEvolution(disk, {
      maximumTimeStepSeconds: 1e7
    });
    const growth = evolveDustGrowth(disk, evolution.snapshot(), 1e7);
    const result = evolveDiskPlanetGasCoupling(disk, evolution, [{
      id: "coupled-embryo",
      semiMajorAxisM: 5 * ASTRONOMICAL_UNIT,
      coreMassKg: 1e25,
      kelvinHelmholtzTimescaleSeconds: 1e8,
      maximumEnvelopeToCoreMassRatio: 10
    }], {
      durationSeconds: 2e7,
      couplingStepSeconds: 1e7,
      pebbleGrowthSnapshot: growth
    });
    expect(result.stepCount).toBe(2);
    expect(result.capturedPebbleMassKg).toBeGreaterThan(0);
    expect(result.capturedGasMassKg).toBeGreaterThan(0);
    expect(result.bodies[0].coreMassKg).toBeGreaterThan(1e25);
    expect(result.bodies[0].finalEnvelopeMassKg).toBeLessThanOrEqual(
      result.bodies[0].coreMassKg * 10
    );
    expect(result.bodies[0].pebbleAccretedMassKg).toBeGreaterThan(0);
    expect(Math.abs(result.dustMassConservationErrorKg) /
      result.initialDiskDustMassKg).toBeLessThan(1e-10);
    expect(Math.abs(result.gasMassConservationErrorKg) /
      result.initialDiskGasMassKg).toBeLessThan(1e-10);
  });
  it("shares one global viscous-flow budget across planets at different radii", () => {
    const disk = new ProtoplanetaryDisk({
      stellarMassKg: 1.98847e30, stellarLuminosityW: 3.828e26, stellarRadiusM: 6.957e8,
      diskMassKg: 0.02 * 1.98847e30,
      innerRadiusM: 0.1 * ASTRONOMICAL_UNIT, outerRadiusM: 80 * ASTRONOMICAL_UNIT,
      characteristicRadiusM: 25 * ASTRONOMICAL_UNIT, alphaViscosity: 1e-2,
      dustStokesNumber: 1e-3
    });
    const evolution = new ProtoplanetaryDiskEvolution(disk, {
      maximumTimeStepSeconds: 1e7
    });
    const result = evolveDiskPlanetGasCoupling(disk, evolution, [
      { id: "outer", semiMajorAxisM: 15 * ASTRONOMICAL_UNIT,
        coreMassKg: 10 * 5.9722e24, kelvinHelmholtzTimescaleSeconds: 1e4,
        maximumEnvelopeToCoreMassRatio: 100 },
      { id: "middle", semiMajorAxisM: 8 * ASTRONOMICAL_UNIT,
        coreMassKg: 10 * 5.9722e24, kelvinHelmholtzTimescaleSeconds: 1e4,
        maximumEnvelopeToCoreMassRatio: 100 },
      { id: "inner", semiMajorAxisM: 3 * ASTRONOMICAL_UNIT,
        coreMassKg: 10 * 5.9722e24, kelvinHelmholtzTimescaleSeconds: 1e4,
        maximumEnvelopeToCoreMassRatio: 100 }
    ], { durationSeconds: 2e7, couplingStepSeconds: 1e7, globalFlowBudgetFraction: 0.01, gasSupplyMode: "shared-throughput" });
    expect(result.globalFlowRequestedMassKg).toBeGreaterThan(0);
    expect(result.globalDiskFlowBudgetKg).toBeGreaterThan(0);
    expect(result.globalFlowLimitedStepCount).toBeGreaterThan(0);
    expect(result.globalFlowRejectedDemandKg).toBeGreaterThan(0);
    expect(result.capturedGasMassKg).toBeLessThanOrEqual(
      result.globalDiskFlowBudgetKg * (1 + 1e-12)
    );
    expect(Math.abs(result.gasMassConservationErrorKg) /
      result.initialDiskGasMassKg).toBeLessThan(1e-10);
    const localDisk = new ProtoplanetaryDisk({
      stellarMassKg: 1.98847e30, stellarLuminosityW: 3.828e26, stellarRadiusM: 6.957e8,
      diskMassKg: 0.02 * 1.98847e30,
      innerRadiusM: 0.1 * ASTRONOMICAL_UNIT, outerRadiusM: 80 * ASTRONOMICAL_UNIT,
      characteristicRadiusM: 25 * ASTRONOMICAL_UNIT, alphaViscosity: 1e-2,
      dustStokesNumber: 1e-3
    });
    const localEvolution = new ProtoplanetaryDiskEvolution(localDisk, {
      maximumTimeStepSeconds: 1e7
    });
    const localResult = evolveDiskPlanetGasCoupling(localDisk, localEvolution, [
      { id: "outer", semiMajorAxisM: 15 * ASTRONOMICAL_UNIT, coreMassKg: 10 * 5.9722e24,
        kelvinHelmholtzTimescaleSeconds: 1e4, maximumEnvelopeToCoreMassRatio: 100 },
      { id: "middle", semiMajorAxisM: 8 * ASTRONOMICAL_UNIT, coreMassKg: 10 * 5.9722e24,
        kelvinHelmholtzTimescaleSeconds: 1e4, maximumEnvelopeToCoreMassRatio: 100 },
      { id: "inner", semiMajorAxisM: 3 * ASTRONOMICAL_UNIT, coreMassKg: 10 * 5.9722e24,
        kelvinHelmholtzTimescaleSeconds: 1e4, maximumEnvelopeToCoreMassRatio: 100 }
    ], { durationSeconds: 2e7, couplingStepSeconds: 1e7, globalFlowBudgetFraction: 0.01 });
    expect(localResult.gasSupplyMode).toBe("local-annulus");
    expect(localResult.globalFlowLimitedStepCount).toBe(0);
    expect(localResult.globalFlowRejectedDemandKg).toBe(0);
    expect(localResult.capturedGasMassKg).toBeGreaterThan(result.globalDiskFlowBudgetKg);
    expect(Math.abs(localResult.gasMassConservationErrorKg) /
      localResult.initialDiskGasMassKg).toBeLessThan(1e-10);

  });

});
