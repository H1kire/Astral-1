import { describe, expect, it } from "vitest";
import { PolarProtoplanetaryHydro } from "../src/formation/polar-hydrodynamics";

const base = {
  radialCells: 8, azimuthalCells: 12, innerRadiusM: 1e10,
  outerRadiusM: 2e10, stellarMassKg: 1.989e30,
  maximumTimeStepSeconds: 100
};
describe("2-D polar protoplanetary hydrodynamics", () => {
  it("constructs a conservative annular mesh with positive thermodynamic state", () => {
    const solver = new PolarProtoplanetaryHydro(base, {
      surfaceDensityKgM2: 100, temperatureK: 150,
      azimuthalVelocityMPerSecond: 2_000
    });
    const d = solver.diagnostics;
    expect(d.gasMassKg).toBeCloseTo(d.initialGasMassKg, 10);
    expect(d.minimumSurfaceDensityKgM2).toBeGreaterThan(0);
    expect(d.minimumPressurePa).toBeGreaterThan(0);
    expect(d.radialCells).toBe(8);
    expect(d.azimuthalCells).toBe(12);
  });

  it("keeps a uniform zero-velocity state mass-conservative with periodic phi", () => {
    const solver = new PolarProtoplanetaryHydro({ ...base, stellarMassKg: 1e20 }, {
      surfaceDensityKgM2: 10, temperatureK: 100
    });
    const before = solver.diagnostics.gasMassKg;
    const after = solver.advance(1).gasMassKg;
    expect(after).toBeCloseTo(before, 9);
    expect(Math.abs(solver.diagnostics.massConservationErrorKg)).toBeLessThan(before * 1e-10);
  });

  it("rejects invalid mesh and thermodynamic inputs", () => {
    expect(() => new PolarProtoplanetaryHydro({ ...base, radialCells: 2 }, {
      surfaceDensityKgM2: 1, temperatureK: 100
    })).toThrow(/radialCells/);
    expect(() => new PolarProtoplanetaryHydro(base, {
      surfaceDensityKgM2: 1, temperatureK: 0
    })).toThrow(/temperatureK/);
  });

  it("exposes a stable CFL-limited time integration interface", () => {
    const solver = new PolarProtoplanetaryHydro(base, {
      surfaceDensityKgM2: 1, temperatureK: 80,
      azimuthalVelocityMPerSecond: 100
    });
    expect(solver.advance(0.01).elapsedTimeSeconds).toBeCloseTo(0.01, 10);
  });
});
