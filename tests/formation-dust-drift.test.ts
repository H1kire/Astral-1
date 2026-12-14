import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, ProtoplanetaryDisk } from "../src/formation/disk-model";
import { ProtoplanetaryDiskEvolution } from "../src/formation/disk-evolution";

const makeDisk = () => new ProtoplanetaryDisk({
  stellarMassKg: 1.98847e30,
  stellarLuminosityW: 3.828e26,
  stellarRadiusM: 6.957e8,
  diskMassKg: 0.02 * 1.98847e30,
  innerRadiusM: 0.1 * ASTRONOMICAL_UNIT,
  outerRadiusM: 80 * ASTRONOMICAL_UNIT,
  characteristicRadiusM: 25 * ASTRONOMICAL_UNIT,
  alphaViscosity: 1e-3,
  dustStokesNumber: 1e-3
});

describe("PSFE Stage 10D-3 grown-pebble radial drift", () => {
  it("uses the supplied per-annulus Stokes profile for drift and diffusion", () => {
    const slow = new ProtoplanetaryDiskEvolution(makeDisk(), {
      maximumTimeStepSeconds: 1e9
    });
    const fast = new ProtoplanetaryDiskEvolution(makeDisk(), {
      maximumTimeStepSeconds: 1e9
    });
    const initialDustMassKg = fast.snapshot().dustMassKg;
    fast.setDustStokesNumberProfile(Array.from({ length: 128 }, (_, index) =>
      index < 64 ? 0.05 : 0.01
    ));
    expect(fast.snapshot().dustStokesNumber[10]).toBe(0.05);
    expect(fast.snapshot().dustStokesNumber[100]).toBe(0.01);

    slow.advance(1e10);
    fast.advance(1e10);
    expect(fast.snapshot().dustSurfaceDensityKgM2)
      .not.toEqual(slow.snapshot().dustSurfaceDensityKgM2);
    expect(Math.abs(fast.summary.dustMassConservationErrorKg) /
      initialDustMassKg).toBeLessThan(1e-10);
  });

  it("rejects profiles with the wrong grid size or invalid Stokes values", () => {
    const evolution = new ProtoplanetaryDiskEvolution(makeDisk());
    expect(() => evolution.setDustStokesNumberProfile([1e-3])).toThrow(RangeError);
    expect(() => evolution.setDustStokesNumberProfile(
      Array.from({ length: 128 }, () => 0)
    )).toThrow(RangeError);
    expect(() => evolution.setDustStokesNumberProfile(
      Array.from({ length: 128 }, () => 1.1)
    )).toThrow(RangeError);
  });
});
