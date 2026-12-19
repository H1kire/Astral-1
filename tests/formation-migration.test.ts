import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, ProtoplanetaryDisk } from "../src/formation/disk-model";
import {
  calculateGapOpeningParameter,
  evolveOrbitalMigration
} from "../src/formation/migration-engine";
import type { EmbryoBody } from "../src/formation/embryo-collisions";

const makeDisk = (overrides: Record<string, number> = {}) => new ProtoplanetaryDisk({
  stellarMassKg: 1.98847e30,
  stellarLuminosityW: 3.828e26,
  stellarRadiusM: 6.957e8,
  diskMassKg: 0.03 * 1.98847e30,
  innerRadiusM: 0.1 * ASTRONOMICAL_UNIT,
  outerRadiusM: 100 * ASTRONOMICAL_UNIT,
  characteristicRadiusM: 25 * ASTRONOMICAL_UNIT,
  alphaViscosity: 1e-3,
  ...overrides
});

const body = (id: string, aAU: number, massEarth: number, e = 0): EmbryoBody => ({
  id,
  semiMajorAxisM: aAU * ASTRONOMICAL_UNIT,
  massKg: massEarth * 5.9722e24,
  eccentricity: e,
  inclinationRad: 0
});

describe("PSFE stage 6A orbital migration", () => {
  it("moves low-mass embryos inward through Type-I migration", () => {
    const disk = makeDisk();
    const initial = body("embryo-a", 5, 0.01);
    const result = evolveOrbitalMigration(disk, [initial], 1e11, {
      maximumTimeStepSeconds: 1e10
    });
    expect(result.bodies[0].migrationRegime).toBe("type-I");
    expect(result.bodies[0].semiMajorAxisM).toBeLessThan(initial.semiMajorAxisM);
    expect(result.history.length).toBeGreaterThan(2);
  });

  it("uses the gas scale height to trap inward migrants outside the truncated inner disk", () => {
    const disk = makeDisk();
    const initial = body("inner-edge-migrant", 0.2, 1);
    const edge = disk.input.innerRadiusM;
    const scaleHeight = disk.stateAt(edge).gasScaleHeightM;
    const result = evolveOrbitalMigration(disk, [initial], 2e13, {
      // Deliberately permit one coarse step; the solver must subdivide it
      // while the body approaches the narrow inner-edge pressure maximum.
      maximumTimeStepSeconds: 2e13
    });
    const finalAxis = result.bodies[0].semiMajorAxisM;

    expect(finalAxis).toBeLessThan(initial.semiMajorAxisM);
    expect(finalAxis).toBeGreaterThan(edge + 0.5 * scaleHeight);
    expect(finalAxis).toBeLessThan(edge + 5 * scaleHeight);
    expect(finalAxis).not.toBe(edge);
    expect(result.substepCount).toBeGreaterThan(1);
  });

  it("traps Type-I embryos near a pressure maximum instead of sending them into the star", () => {
    const disk = makeDisk();
    const initial = body("trapped-embryo", 0.9, 1);
    const result = evolveOrbitalMigration(disk, [initial], 1e11, {
      maximumTimeStepSeconds: 1e9,
      migrationTraps: [{
        radiusM: ASTRONOMICAL_UNIT,
        widthM: 0.1 * ASTRONOMICAL_UNIT,
        strength: 4
      }]
    });
    expect(result.bodies[0].semiMajorAxisM).toBeGreaterThan(initial.semiMajorAxisM);
    expect(result.bodies[0].semiMajorAxisM).toBeLessThan(1.05 * ASTRONOMICAL_UNIT);
    expect(result.bodies[0].semiMajorAxisM).toBeGreaterThan(0.9 * ASTRONOMICAL_UNIT);
  });

  it("allows a pressure maximum to halt inward Type-II migration", () => {
    const disk = makeDisk();
    const initial = body("trapped-giant", 4.8, 300);
    const result = evolveOrbitalMigration(disk, [initial], 1e11, {
      maximumTimeStepSeconds: 1e9,
      migrationTraps: [{
        radiusM: 5 * ASTRONOMICAL_UNIT,
        widthM: 0.5 * ASTRONOMICAL_UNIT,
        strength: 5
      }]
    });
    expect(result.bodies[0].migrationRegime).toBe("type-II");
    expect(result.bodies[0].semiMajorAxisM).toBeGreaterThan(initial.semiMajorAxisM);
    expect(result.bodies[0].semiMajorAxisM).toBeLessThan(5.1 * ASTRONOMICAL_UNIT);
  });

  it("opens a gap and selects Type-II migration for a sufficiently massive planet", () => {
    const disk = makeDisk();
    const giant = body("giant", 5, 300);
    const parameter = calculateGapOpeningParameter(
      giant.massKg, disk.input.stellarMassKg, giant.semiMajorAxisM, disk
    );
    expect(parameter).toBeLessThan(1);
    const result = evolveOrbitalMigration(disk, [giant], 1e10);
    expect(result.bodies[0].migrationRegime).toBe("type-II");
  });

  it("does not move planets or capture resonances after the gas disk is cleared", () => {
    const disk = makeDisk();
    const initial = [body("inner", 1, 1), body("outer", 1.6, 2)];
    const result = evolveOrbitalMigration(disk, initial, 1e16, {
      initialGasFraction: 0,
      migrationTraps: [{ radiusM: ASTRONOMICAL_UNIT, widthM: 0.1 * ASTRONOMICAL_UNIT, strength: 8 }]
    });
    expect(result.bodies.map(item => item.semiMajorAxisM)).toEqual(
      initial.map(item => item.semiMajorAxisM)
    );
    expect(result.bodies.every(item => item.migrationRateMPerSecond === 0)).toBe(true);
    expect(result.resonanceCaptures).toHaveLength(0);
    expect(result.gasFractionRemaining).toBe(0);
    expect(result.elapsedTimeSeconds).toBe(1e16);
    expect(result.substepCount).toBe(0);
    expect(result.history).toHaveLength(2);
  });

  it("slows migration as the gas disk depletes", () => {
    const disk = makeDisk();
    const initial = body("embryo", 5, 0.1);
    const fullGas = evolveOrbitalMigration(disk, [initial], 1e11);
    const depleted = evolveOrbitalMigration(disk, [initial], 1e11, {
      initialGasFraction: 0.01
    });
    expect(depleted.bodies[0].semiMajorAxisM).toBeGreaterThan(fullGas.bodies[0].semiMajorAxisM);
  });

  it("includes the live radial gas-depletion gradient in Type-I migration torques", () => {
    const disk = makeDisk();
    const initial = body("gradient-sensitive", 5, 0.1);
    const radius = initial.semiMajorAxisM;
    const duration = 1e11;
    const outwardRisingGas = evolveOrbitalMigration(disk, [initial], duration, {
      gasFractionAtRadius: sampleRadius =>
        Math.min(1, 0.5 * Math.pow(sampleRadius / radius, 2))
    });
    const outwardFallingGas = evolveOrbitalMigration(disk, [initial], duration, {
      gasFractionAtRadius: sampleRadius =>
        Math.min(1, 0.5 * Math.pow(sampleRadius / radius, -2))
    });

    expect(outwardRisingGas.bodies[0].migrationTimescaleSeconds)
      .toBeGreaterThan(outwardFallingGas.bodies[0].migrationTimescaleSeconds);
    expect(outwardRisingGas.bodies[0].migrationRateMPerSecond)
      .toBeGreaterThan(outwardFallingGas.bodies[0].migrationRateMPerSecond);
  });

  it("resolves opposite live depletion gradients across actual finite-volume cells", () => {
    const disk = makeDisk();
    const grid = disk.summary.radialGrid;
    const centers = grid.slice(0, -1).map((edge, index) =>
      Math.sqrt(edge * grid[index + 1])
    );
    const referenceCell = 40;
    const referenceRadius = centers[referenceCell];
    const initial = body("finite-volume-gradient", referenceRadius / ASTRONOMICAL_UNIT, 0.1);
    const cellAt = (radiusM: number): number => {
      let low = 0;
      let high = grid.length - 1;
      while (low < high - 1) {
        const middle = Math.floor((low + high) / 2);
        if (grid[middle] <= radiusM) low = middle;
        else high = middle;
      }
      return low;
    };
    const profile = (exponent: number) => (radiusM: number): number => {
      const index = cellAt(radiusM);
      return Math.min(1, 0.5 * Math.pow(centers[index] / referenceRadius, exponent));
    };

    const outwardRisingGas = evolveOrbitalMigration(disk, [initial], 1e11, {
      gasFractionAtRadius: profile(2)
    });
    const outwardFallingGas = evolveOrbitalMigration(disk, [initial], 1e11, {
      gasFractionAtRadius: profile(-2)
    });

    // Both profiles have the same 0.5 gas fraction at the planet's cell,
    // but opposite values in the neighboring finite-volume cells.
    expect(profile(2)(referenceRadius)).toBe(0.5);
    expect(profile(-2)(referenceRadius)).toBe(0.5);
    expect(outwardRisingGas.bodies[0].migrationTimescaleSeconds)
      .toBeGreaterThan(outwardFallingGas.bodies[0].migrationTimescaleSeconds);
    expect(outwardRisingGas.bodies[0].migrationRateMPerSecond)
      .toBeGreaterThan(outwardFallingGas.bodies[0].migrationRateMPerSecond);
  });

  it("uses the live gas fraction independently at each orbital radius", () => {
    const disk = makeDisk();
    const inner = body("gas-free-inner", 2, 1);
    const outer = body("gas-rich-outer", 5, 1);
    const result = evolveOrbitalMigration(disk, [inner, outer], 1e11, {
      maximumTimeStepSeconds: 1e10,
      gasFractionAtRadius: radius => radius < 3 * ASTRONOMICAL_UNIT ? 0 : 1
    });
    expect(result.bodies[0].semiMajorAxisM).toBe(inner.semiMajorAxisM);
    expect(result.bodies[1].semiMajorAxisM).toBeLessThan(outer.semiMajorAxisM);
    expect(result.activeResonances).toEqual([]);
    expect(() => evolveOrbitalMigration(disk, [inner], 1e10, {
      gasFractionAtRadius: () => 1.5
    })).toThrow(RangeError);
  });

  it("preserves a resonance lock when migration is advanced in consecutive intervals", () => {
    const disk = makeDisk();
    const inner = body("inner", 5, 1);
    const outer = body("outer", 5 * Math.pow(1.5, 2 / 3), 3);
    const lock = { innerBodyId: "inner", outerBodyId: "outer", periodRatio: 1.5 };
    const first = evolveOrbitalMigration(disk, [inner, outer], 1e10, {
      initialGasFraction: 0,
      initialResonances: [lock]
    });
    const second = evolveOrbitalMigration(disk, first.bodies, 1e10, {
      initialGasFraction: 0,
      initialResonances: first.activeResonances,
      timeOffsetSeconds: 1e10
    });
    expect(first.activeResonances).toEqual([lock]);
    expect(second.activeResonances).toEqual([lock]);
    expect(second.bodies[1].semiMajorAxisM / second.bodies[0].semiMajorAxisM)
      .toBeCloseTo(Math.pow(1.5, 2 / 3), 10);
  });

  it("captures convergently migrating bodies into a first-order resonance", () => {
    const disk = makeDisk({ diskMassKg: 0.08 * 1.98847e30 });
    const inner = body("inner", 5, 1);
    const outer = body("outer", 6.7, 3);
    const result = evolveOrbitalMigration(disk, [inner, outer], 2e12, {
      maximumTimeStepSeconds: 2e10,
      resonanceCaptureWindow: 0.04
    });
    expect(result.resonanceCaptures.length).toBeGreaterThan(0);
    const pair = [...result.bodies].sort((a, b) => a.semiMajorAxisM - b.semiMajorAxisM);
    expect(pair[1].semiMajorAxisM / pair[0].semiMajorAxisM).toBeCloseTo(Math.pow(1.5, 2 / 3), 3);
  });

  it("preserves pair angular momentum during resonance projection", () => {
    const disk = makeDisk({ diskMassKg: 0.08 * 1.98847e30 });
    const result = evolveOrbitalMigration(disk, [
      body("inner", 5, 1),
      body("outer", 6.7, 3)
    ], 2e12, { maximumTimeStepSeconds: 2e10, resonanceCaptureWindow: 0.04 });
    expect(Math.abs(result.resonanceProjectionAngularMomentumErrorKgM2PerSecond)).toBeLessThan(
      result.initialOrbitalAngularMomentumKgM2PerSecond * 1e-12
    );
  });

  it("reports orbit-crossing and close-encounter candidates without fabricating scattering outcomes", () => {
    const disk = makeDisk();
    const result = evolveOrbitalMigration(disk, [
      body("inner", 5, 1, 0.1),
      body("outer", 5.8, 1, 0.1)
    ], 1e8);
    expect(result.encounterCandidates.length).toBeGreaterThan(0);
    expect(result.encounterCandidates[0].radialOrbitsOverlap).toBe(true);
  });

  it("is deterministic and rejects invalid bodies, durations and bounds", () => {
    const disk = makeDisk();
    const bodies = [body("planet", 3, 0.1)];
    expect(evolveOrbitalMigration(disk, bodies, 1e10)).toEqual(
      evolveOrbitalMigration(disk, bodies, 1e10)
    );
    expect(() => evolveOrbitalMigration(disk, bodies, 0)).toThrow(RangeError);
    expect(() => evolveOrbitalMigration(disk, [body("bad", 3, 0.1), body("bad", 4, 0.1)], 1e10)).toThrow(RangeError);
    expect(() => evolveOrbitalMigration(disk, bodies, 1e15, { maximumSubsteps: 1 })).toThrow(RangeError);
    expect(() => evolveOrbitalMigration(disk, bodies, 1e10, { initialGasFraction: 2 })).toThrow(RangeError);
  });
});
