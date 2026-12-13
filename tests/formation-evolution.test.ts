import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, ProtoplanetaryDisk } from "../src/formation/disk-model";
import { ProtoplanetaryDiskEvolution } from "../src/formation/disk-evolution";

const makeDisk = (overrides: Record<string, number> = {}) => new ProtoplanetaryDisk({
  stellarMassKg: 1.98847e30, stellarLuminosityW: 3.828e26, stellarRadiusM: 6.957e8,
  diskMassKg: 0.02 * 1.98847e30,
  innerRadiusM: 0.1 * ASTRONOMICAL_UNIT, outerRadiusM: 80 * ASTRONOMICAL_UNIT,
  characteristicRadiusM: 25 * ASTRONOMICAL_UNIT, alphaViscosity: 1e-3,
  dustStokesNumber: 1e-3, ...overrides
});

describe("PSFE stage 2 disk evolution", () => {
  it("starts from the stage 1 gas and dust profiles", () => {
    const disk = makeDisk();
    const snapshot = new ProtoplanetaryDiskEvolution(disk).snapshot();
    expect(snapshot.gasSurfaceDensityKgM2).toHaveLength(128);
    expect(snapshot.dustSurfaceDensityKgM2).toHaveLength(128);
    expect(snapshot.gasMassKg).toBeGreaterThan(snapshot.dustMassKg);
    expect(Math.abs(snapshot.gasMassKg - disk.gasMassKg) / disk.gasMassKg).toBeLessThan(1e-6);
    expect(Math.abs(snapshot.dustMassKg - disk.dustMassKg) / disk.dustMassKg).toBeLessThan(1e-6);
    expect(snapshot.toomreQ).toHaveLength(128);
    expect(snapshot.toomreQ.every(value => Number.isFinite(value) || value === Number.POSITIVE_INFINITY)).toBe(true);
  });

  it("conserves gas and dust mass with no wind or boundary loss", () => {
    const evolution = new ProtoplanetaryDiskEvolution(makeDisk(), { maximumTimeStepSeconds: 1e7 });
    const initial = evolution.summary;
    evolution.advance(2e7);
    const final = evolution.summary;
    expect(Math.abs(final.gasMassConservationErrorKg) / final.initialGasMassKg).toBeLessThan(1e-12);
    expect(Math.abs(final.dustMassConservationErrorKg) / final.initialDustMassKg).toBeLessThan(1e-12);
    expect(final.elapsedTimeSeconds).toBeCloseTo(2e7, 4);
    expect(final.gasMassKg).toBeLessThan(initial.gasMassKg);
  });

  it("accounts for gas and dust accreted by the star", () => {
    const evolution = new ProtoplanetaryDiskEvolution(makeDisk({
      accretionRateKgPerSecond: 1e-8 * 1.98847e30 / (365.25 * 86400)
    }));
    evolution.advance(1e7);
    const summary = evolution.summary;
    expect(summary.accretedGasKg).toBeGreaterThan(0);
    expect(Math.abs(summary.gasMassConservationErrorKg) / summary.initialGasMassKg).toBeLessThan(1e-12);
    expect(Math.abs(summary.dustMassConservationErrorKg) / summary.initialDustMassKg).toBeLessThan(1e-12);
  });

  it("removes gas and entrained dust through a normalized photoevaporative wind", () => {
    const evolution = new ProtoplanetaryDiskEvolution(makeDisk(), {
      photoevaporationRateKgPerSecond: 1e10,
      photoevaporationRadiusM: 10 * ASTRONOMICAL_UNIT,
      photoevaporationLogWidth: 0.4
    });
    evolution.advance(1e7);
    expect(evolution.summary.photoevaporatedGasKg).toBeGreaterThan(0);
    expect(Math.abs(evolution.summary.gasMassConservationErrorKg) / evolution.summary.initialGasMassKg).toBeLessThan(1e-12);
    expect(Math.abs(evolution.summary.dustMassConservationErrorKg) / evolution.summary.initialDustMassKg).toBeLessThan(1e-12);
  });

  it("removes gas captured by embryos from the live annulus without overdraw", () => {
    const disk = makeDisk();
    const evolution = new ProtoplanetaryDiskEvolution(disk);
    const snapshot = evolution.snapshot();
    const radiusM = 5 * ASTRONOMICAL_UNIT;
    const edges = disk.summary.radialGrid;
    const cellIndex = edges.findIndex((edge, index) =>
      index < edges.length - 1 && radiusM >= edge && radiusM < edges[index + 1]);
    const availableMassKg = snapshot.gasSurfaceDensityKgM2[cellIndex] *
      Math.PI * (edges[cellIndex + 1] ** 2 - edges[cellIndex] ** 2);
    const result = evolution.accreteGasAtRadii([
      { id: "embryo-a", radiusM, requestedMassKg: availableMassKg },
      { id: "embryo-b", radiusM, requestedMassKg: 3 * availableMassKg }
    ]);
    expect(result.totalRequestedMassKg / availableMassKg).toBeCloseTo(4, 10);
    expect(result.totalAccretedMassKg / availableMassKg).toBeCloseTo(1, 10);
    expect(result.allocations[1].accretedMassKg /
      result.allocations[0].accretedMassKg).toBeCloseTo(3, 10);
    expect(evolution.snapshot().gasSurfaceDensityKgM2[cellIndex]).toBe(0);
    expect(evolution.summary.planetAccretedGasKg / availableMassKg).toBeCloseTo(1, 10);
    expect(Math.abs(evolution.summary.gasMassConservationErrorKg) /
      evolution.summary.initialGasMassKg).toBeLessThan(1e-12);
  });

  it("rejects duplicate or out-of-disk gas accretion requests", () => {
    const evolution = new ProtoplanetaryDiskEvolution(makeDisk());
    expect(() => evolution.accreteGasAtRadii([
      { id: "same", radiusM: ASTRONOMICAL_UNIT, requestedMassKg: 1 },
      { id: "same", radiusM: 2 * ASTRONOMICAL_UNIT, requestedMassKg: 1 }
    ])).toThrow(RangeError);
    expect(() => evolution.accreteGasAtRadii([
      { id: "outside", radiusM: 100 * ASTRONOMICAL_UNIT, requestedMassKg: 1 }
    ])).toThrow(RangeError);
  });

  it("models pressure bumps as dust traps during radial transport", () => {
    const disk = makeDisk();
    const baseline = new ProtoplanetaryDiskEvolution(disk);
    const trapped = new ProtoplanetaryDiskEvolution(disk, {
      pressureBumps: [{ radiusM: 5 * ASTRONOMICAL_UNIT, widthM: 0.8 * ASTRONOMICAL_UNIT, amplitude: 1.2 }]
    });
    baseline.advance(1e7);
    trapped.advance(1e7);
    expect(trapped.snapshot().dustSurfaceDensityKgM2).not.toEqual(baseline.snapshot().dustSurfaceDensityKgM2);
  });

  it("rejects invalid durations, wind parameters and pressure bumps", () => {
    const disk = makeDisk();
    expect(() => new ProtoplanetaryDiskEvolution(disk, { stabilityFactor: 0.9 })).toThrow(RangeError);
    expect(() => new ProtoplanetaryDiskEvolution(disk, {
      pressureBumps: [{ radiusM: 0, widthM: 1, amplitude: 1 }]
    })).toThrow(RangeError);
    expect(() => new ProtoplanetaryDiskEvolution(disk, {
      photoevaporationRateKgPerSecond: 1, photoevaporationRadiusM: 1e20
    })).toThrow(RangeError);
    expect(() => new ProtoplanetaryDiskEvolution(disk).advance(0)).toThrow(RangeError);
  });

  it("enforces the adaptive-substep ceiling", () => {
    const evolution = new ProtoplanetaryDiskEvolution(makeDisk(), { maximumSubsteps: 1 });
    expect(() => evolution.advance(1e15)).toThrow(RangeError);
  });
});
