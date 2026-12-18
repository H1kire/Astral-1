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

  it("initializes radial profiles and preserves the configured molecular weight", () => {
    const solver = new PolarProtoplanetaryHydro({ ...base, radialCells: 4 }, {
      surfaceDensityKgM2: 1, temperatureK: 100, meanMolecularWeight: 28,
      surfaceDensityProfileKgM2: [2, 3, 4, 5],
      temperatureProfileK: [100, 200, 300, 400],
      azimuthalVelocityProfileMPerSecond: [10, 20, 30, 40]
    });
    expect(solver.radialAverageSurfaceDensityKgM2()).toEqual([2, 3, 4, 5]);
    expect(solver.cell(2, 0).temperatureK).toBeCloseTo(300, 8);
    expect(solver.cell(3, 4).azimuthalVelocityMPerSecond).toBeCloseTo(40, 8);
  });

  it("rejects radial profiles with the wrong length or invalid density", () => {
    expect(() => new PolarProtoplanetaryHydro({ ...base, radialCells: 4 }, {
      surfaceDensityKgM2: 1, temperatureK: 100,
      surfaceDensityProfileKgM2: [1, 2]
    })).toThrow(/match radialCells/);
    expect(() => new PolarProtoplanetaryHydro({ ...base, radialCells: 4 }, {
      surfaceDensityKgM2: 1, temperatureK: 100,
      surfaceDensityProfileKgM2: [1, 2, 0, 4]
    })).toThrow(/invalid value/);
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
  it("evolves a separate dust fluid and closes its radial boundary mass ledger", () => {
    const solver = new PolarProtoplanetaryHydro({ ...base, stellarMassKg: 1e20, dustStokesNumber: 0.1 }, {
      surfaceDensityKgM2: 10, temperatureK: 100,
      dustSurfaceDensityProfileKgM2: Array(8).fill(2),
      dustRadialVelocityProfileMPerSecond: Array(8).fill(0),
      dustAzimuthalVelocityProfileMPerSecond: Array(8).fill(0)
    });
    const before = solver.diagnostics.initialDustMassKg;
    const after = solver.advance(10);
    expect(after.dustMassKg).toBeGreaterThan(0);
    expect(Math.abs(after.dustMassConservationErrorKg)).toBeLessThan(before * 1e-9);
    expect(after.maximumDustToGasRatio).toBeGreaterThan(0);
  });

  it("accounts for viscous shear heating and radiative relaxation", () => {
    const radii = Array.from({ length: 8 }, (_, i) =>
      1e10 * Math.pow(2, (i + 0.5) / 8));
    const keplerian = radii.map(radius => Math.sqrt(6.6743e-11 * 1e20 / radius));
    const solver = new PolarProtoplanetaryHydro({
      ...base, stellarMassKg: 1e20, alphaViscosity: 1e-3,
      coolingTimeOrbits: 10, irradiationTemperatureK: 50
    }, {
      surfaceDensityKgM2: 10, temperatureK: 500,
      azimuthalVelocityProfileMPerSecond: keplerian,
      dustSurfaceDensityProfileKgM2: Array(8).fill(0.1)
    });
    const result = solver.advance(100);
    expect(result.viscousHeatingEnergyJ).toBeGreaterThan(0);
    expect(result.radiatedEnergyJ).toBeGreaterThan(0);
    expect(Number.isFinite(result.dragDissipationEnergyJ)).toBe(true);
  });

  it("transfers drag momentum back to gas and thermalizes lost mixture kinetic energy", () => {
    const solver = new PolarProtoplanetaryHydro({
      ...base, stellarMassKg: 1e20, dustStokesNumber: 0.2
    }, {
      surfaceDensityKgM2: 10, temperatureK: 100,
      radialVelocityMPerSecond: 0,
      azimuthalVelocityMPerSecond: 100,
      dustSurfaceDensityProfileKgM2: Array(8).fill(5),
      dustRadialVelocityProfileMPerSecond: Array(8).fill(20),
      dustAzimuthalVelocityProfileMPerSecond: Array(8).fill(0)
    });
    const result = solver.advance(10);
    expect(result.dragDissipationEnergyJ).toBeGreaterThan(0);
    expect(result.dustMassKg).toBeGreaterThan(0);
    expect(Math.abs(result.dustMassConservationErrorKg)).toBeLessThan(result.initialDustMassKg * 1e-8);
  });

  it("rejects dust profiles with invalid dimensions or negative surface density", () => {
    expect(() => new PolarProtoplanetaryHydro({ ...base, radialCells: 4 }, {
      surfaceDensityKgM2: 1, temperatureK: 100,
      dustSurfaceDensityProfileKgM2: [1, 2]
    })).toThrow(/match radialCells/);
    expect(() => new PolarProtoplanetaryHydro({ ...base, radialCells: 4 }, {
      surfaceDensityKgM2: 1, temperatureK: 100,
      dustSurfaceDensityProfileKgM2: [1, 2, -1, 4]
    })).toThrow(/invalid value/);
  });

});
