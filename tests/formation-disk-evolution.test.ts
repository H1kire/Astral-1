import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, ProtoplanetaryDisk } from "../src/formation/disk-model";
import { ProtoplanetaryDiskEvolution } from "../src/formation/disk-evolution";

describe("PSFE disk-lifetime dispersal", () => {
  it("clears all residual gas, preserves solids and closes the gas ledger", () => {
    const disk = new ProtoplanetaryDisk({
      stellarMassKg: 1.98847e30,
      stellarLuminosityW: 3.828e26,
      stellarRadiusM: 6.957e8,
      diskMassKg: 0.02 * 1.98847e30,
      innerRadiusM: 0.1 * ASTRONOMICAL_UNIT,
      outerRadiusM: 100 * ASTRONOMICAL_UNIT,
      characteristicRadiusM: 30 * ASTRONOMICAL_UNIT
    });
    const evolution = new ProtoplanetaryDiskEvolution(disk);
    evolution.advance(1e12);
    const before = evolution.snapshot();
    expect(before.gasRadialFluxKgPerSecond).toHaveLength(disk.summary.radialGrid.length);
    expect(before.gasRadialFluxKgPerSecond.every(Number.isFinite)).toBe(true);
    expect(before.gasRadialFluxKgPerSecond.some(value => value > 0)).toBe(true);
    const after = evolution.disperseGas();
    expect(before.gasMassKg).toBeGreaterThan(0);
    expect(after.gasMassKg).toBe(0);
    expect(after.toomreQ.every(Number.isFinite)).toBe(true);
    expect(after.gasRadialFluxKgPerSecond.every(Number.isFinite)).toBe(true);
    expect(after.photoevaporatedGasKg - before.photoevaporatedGasKg)
      .toBeCloseTo(before.gasMassKg, 4);
    expect(after.dustMassKg).toBeCloseTo(before.dustMassKg, 4);
    expect(Math.abs(evolution.summary.gasMassConservationErrorKg))
      .toBeLessThan(evolution.summary.initialGasMassKg * 1e-12);
    expect(evolution.disperseGas()).toEqual(after);
  });
  it("feeds dust drag back into the gas radial accretion flow", () => {
    const makeDisk = (gasToDustRatio: number) => new ProtoplanetaryDisk({
      stellarMassKg: 1.98847e30,
      stellarLuminosityW: 3.828e26,
      stellarRadiusM: 6.957e8,
      diskMassKg: 0.02 * 1.98847e30,
      innerRadiusM: 0.1 * ASTRONOMICAL_UNIT,
      outerRadiusM: 100 * ASTRONOMICAL_UNIT,
      characteristicRadiusM: 30 * ASTRONOMICAL_UNIT,
      gasToDustRatio,
      dustStokesNumber: 0.1
    });
    const dustPoor = new ProtoplanetaryDiskEvolution(makeDisk(100)).snapshot();
    const dustRich = new ProtoplanetaryDiskEvolution(makeDisk(1)).snapshot();
    const difference = dustPoor.gasRadialFluxKgPerSecond.reduce(
      (sum, value, index) => sum + Math.abs(value - dustRich.gasRadialFluxKgPerSecond[index]), 0
    );
    expect(difference).toBeGreaterThan(0);
    expect(dustRich.dustRadialVelocityMPerSecond.some(Number.isFinite)).toBe(true);
  });

});
