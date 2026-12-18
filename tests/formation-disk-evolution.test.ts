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
  it("bounds dust drift in a nearly gas-free annulus", () => {
    const disk = new ProtoplanetaryDisk({
      stellarMassKg: 1.98847e30,
      stellarLuminosityW: 3.828e26,
      stellarRadiusM: 6.957e8,
      diskMassKg: 0.02 * 1.98847e30,
      innerRadiusM: 0.1 * ASTRONOMICAL_UNIT,
      outerRadiusM: 100 * ASTRONOMICAL_UNIT,
      characteristicRadiusM: 30 * ASTRONOMICAL_UNIT
    });
    const edges = disk.summary.radialGrid;
    const cells = edges.length - 1;
    const gas = Array.from({ length: cells }, (_, index) => {
      const radius = Math.sqrt(edges[index] * edges[index + 1]);
      return disk.surfaceDensityAt(radius).gasKgM2;
    });
    const dust = Array.from({ length: cells }, (_, index) => {
      const radius = Math.sqrt(edges[index] * edges[index + 1]);
      return disk.surfaceDensityAt(radius).dustKgM2;
    });
    const depletedIndex = Math.floor(cells / 2);
    gas[depletedIndex] = 1e-200;
    const evolution = new ProtoplanetaryDiskEvolution(disk, {
      initialGasSurfaceDensityKgM2: gas,
      initialDustSurfaceDensityKgM2: dust
    });
    const state = evolution.snapshot();
    const temperature = state.temperatureK[depletedIndex];
    const soundSpeed = Math.sqrt(1.380649e-23 * temperature / (2.34 * 1.67262192369e-27));
    expect(Math.abs(state.dustRadialVelocityMPerSecond[depletedIndex])).toBeLessThanOrEqual(soundSpeed);
    const advanced = evolution.advance(1e7);
    expect(advanced.dustSurfaceDensityKgM2.every(value => Number.isFinite(value) && value >= 0)).toBe(true);
  });

  it("keeps depleted annuli numerically finite without losing disk mass", () => {
    const disk = new ProtoplanetaryDisk({
      stellarMassKg: 1.98847e30,
      stellarLuminosityW: 3.828e26,
      stellarRadiusM: 6.957e8,
      diskMassKg: 0.02 * 1.98847e30,
      innerRadiusM: 0.1 * ASTRONOMICAL_UNIT,
      outerRadiusM: 100 * ASTRONOMICAL_UNIT,
      characteristicRadiusM: 30 * ASTRONOMICAL_UNIT
    });
    const edges = disk.summary.radialGrid;
    const cells = edges.length - 1;
    const gas = Array.from({ length: cells }, (_, index) => {
      const radius = Math.sqrt(edges[index] * edges[index + 1]);
      return disk.surfaceDensityAt(radius).gasKgM2;
    });
    const dust = Array.from({ length: cells }, (_, index) => {
      const radius = Math.sqrt(edges[index] * edges[index + 1]);
      return disk.surfaceDensityAt(radius).dustKgM2;
    });
    gas[ Math.floor(cells / 2) ] = 1e-300;
    const evolution = new ProtoplanetaryDiskEvolution(disk, {
      initialGasSurfaceDensityKgM2: gas,
      initialDustSurfaceDensityKgM2: dust
    });
    const before = evolution.summary;
    const snapshot = evolution.advance(1e8);
    expect(snapshot.gasSurfaceDensityKgM2.every(value => Number.isFinite(value) && value >= 0)).toBe(true);
    expect(snapshot.dustSurfaceDensityKgM2.every(value => Number.isFinite(value) && value >= 0)).toBe(true);
    expect(Number.isFinite(evolution.summary.gasMassConservationErrorKg)).toBe(true);
    expect(Math.abs(evolution.summary.gasMassConservationErrorKg))
      .toBeLessThan(before.initialGasMassKg * 1e-12);
  });

  it("advances a viscous disk with implicit diffusion and a conservative mass ledger", () => {
    const disk = new ProtoplanetaryDisk({
      stellarMassKg: 1.98847e30,
      stellarLuminosityW: 3.828e26,
      stellarRadiusM: 6.957e8,
      diskMassKg: 0.02 * 1.98847e30,
      innerRadiusM: 0.1 * ASTRONOMICAL_UNIT,
      outerRadiusM: 100 * ASTRONOMICAL_UNIT,
      characteristicRadiusM: 30 * ASTRONOMICAL_UNIT,
      alphaViscosity: 0.1
    });
    const evolution = new ProtoplanetaryDiskEvolution(disk, { maximumSubsteps: 5_000 });
    const initialGasMass = evolution.summary.initialGasMassKg;
    const initialDustMass = evolution.summary.initialDustMassKg;
    const state = evolution.advance(1e11);
    expect(state.gasSurfaceDensityKgM2.every(value => Number.isFinite(value) && value >= 0)).toBe(true);
    expect(state.dustSurfaceDensityKgM2.every(value => Number.isFinite(value) && value >= 0)).toBe(true);
    expect(Math.abs(evolution.summary.gasMassConservationErrorKg)).toBeLessThan(initialGasMass * 1e-11);
    expect(Math.abs(evolution.summary.dustMassConservationErrorKg)).toBeLessThan(initialDustMass * 1e-11);
    expect(state.elapsedTimeSeconds).toBeCloseTo(1e11, 2);
  });

});
