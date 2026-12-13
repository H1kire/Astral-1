import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, ProtoplanetaryDisk } from "../src/formation/disk-model";
import { ProtoplanetaryDiskEvolution } from "../src/formation/disk-evolution";
import { evolveDustGrowth } from "../src/formation/dust-growth";
import { formPlanetesimals } from "../src/formation/planetesimal-formation";

const makeDisk = (overrides: Record<string, number> = {}) => new ProtoplanetaryDisk({
  stellarMassKg: 1.98847e30, stellarLuminosityW: 3.828e26, stellarRadiusM: 6.957e8,
  diskMassKg: 0.03 * 1.98847e30,
  innerRadiusM: 0.1 * ASTRONOMICAL_UNIT, outerRadiusM: 100 * ASTRONOMICAL_UNIT,
  characteristicRadiusM: 30 * ASTRONOMICAL_UNIT, ...overrides
});

describe("PSFE stage 3 solid body formation", () => {
  it("grows particles deterministically while respecting fragmentation and drift barriers", () => {
    const disk = makeDisk();
    const state = new ProtoplanetaryDiskEvolution(disk).snapshot();
    const first = evolveDustGrowth(disk, state, 1e10);
    const second = evolveDustGrowth(disk, state, 1e10);
    expect(first.particleStokesNumber).toEqual(second.particleStokesNumber);
    expect(first.particleStokesNumber).toHaveLength(128);
    first.particleStokesNumber.forEach((value, i) => {
      expect(value).toBeGreaterThan(0);
      expect(value).toBeLessThanOrEqual(first.effectiveBarrierStokes[i]);
      expect(first.particleRadiusM[i]).toBeGreaterThan(0);
    });
  });

  it("keeps the dust mass unchanged during the growth-only calculation", () => {
    const disk = makeDisk();
    const state = new ProtoplanetaryDiskEvolution(disk).snapshot();
    const growth = evolveDustGrowth(disk, state, 1e9);
    expect(growth.dustSurfaceDensityKgM2).toEqual(state.dustSurfaceDensityKgM2);
  });

  it("converts a bounded fraction of eligible solids and reports the mass ledger", () => {
    const disk = makeDisk({ dustStokesNumber: 0.1, alphaViscosity: 1e-4 });
    const state = new ProtoplanetaryDiskEvolution(disk, {
      pressureBumps: [{ radiusM: 5 * ASTRONOMICAL_UNIT, widthM: 0.8 * ASTRONOMICAL_UNIT, amplitude: 1.2 }]
    }).snapshot();
    const growth = evolveDustGrowth(disk, state, 1e12);
    const formed = formPlanetesimals(disk, growth, 1e12, {
      midplaneMetallicityThreshold: 0.001,
      conversionTimescaleSeconds: 1e12
    });
    expect(formed.streamingUnstableCellCount).toBeGreaterThan(0);
    expect(formed.formedMassKg).toBeGreaterThan(0);
    const initialMass = growth.dustSurfaceDensityKgM2.reduce((sum, sigma, i) => {
      const edges = disk.summary.radialGrid;
      return sum + sigma * Math.PI * (edges[i + 1] ** 2 - edges[i] ** 2);
    }, 0);
    expect(Math.abs(formed.formedMassKg + formed.remainingSolidMassKg - initialMass) / initialMass).toBeLessThan(1e-12);
  });

  it("allows dense dust rings on a pressure-trap shoulder to undergo streaming instability", () => {
    const disk = makeDisk();
    const state = new ProtoplanetaryDiskEvolution(disk).snapshot();
    const base = evolveDustGrowth(disk, state, 1e9);
    const dust = new Array<number>(128).fill(0);
    const gas = new Array<number>(128).fill(1000);
    const stokes = new Array<number>(128).fill(1e-6);
    const gradient = new Array<number>(128).fill(-10);
    dust[50] = 100;
    stokes[50] = 0.01;
    gradient[50] = -2;
    const ringSnapshot = {
      ...base,
      dustSurfaceDensityKgM2: dust,
      gasSurfaceDensityKgM2: gas,
      particleStokesNumber: stokes,
      pressureGradient: gradient
    };
    const strict = formPlanetesimals(disk, ringSnapshot, 1e12, {
      midplaneMetallicityThreshold: 0.001
    });
    const shoulder = formPlanetesimals(disk, ringSnapshot, 1e12, {
      midplaneMetallicityThreshold: 0.001,
      minimumPressureGradient: -5
    });
    expect(strict.streamingUnstableCellCount).toBe(0);
    expect(shoulder.streamingUnstableCellCount).toBe(1);
    expect(shoulder.planetesimalSurfaceDensityKgM2[50]).toBeGreaterThan(0);
  });

  it("does not form planetesimals when streaming conditions are not met", () => {
    const disk = makeDisk({ dustStokesNumber: 1e-4 });
    const state = new ProtoplanetaryDiskEvolution(disk).snapshot();
    const growth = evolveDustGrowth(disk, state, 1);
    const formed = formPlanetesimals(disk, growth, 1e6);
    expect(formed.formedMassKg).toBe(0);
    expect(formed.streamingUnstableCellCount).toBe(0);
  });

  it("rejects invalid duration and mismatched physical parameters", () => {
    const disk = makeDisk();
    const state = new ProtoplanetaryDiskEvolution(disk).snapshot();
    const growth = evolveDustGrowth(disk, state, 1e6);
    expect(() => evolveDustGrowth(disk, state, 0)).toThrow(RangeError);
    expect(() => formPlanetesimals(disk, growth, 0)).toThrow(RangeError);
    expect(() => formPlanetesimals(disk, growth, 1, { maximumStokesNumber: 1e-4 })).toThrow(RangeError);
  });
});
