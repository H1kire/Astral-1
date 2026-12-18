import { describe, expect, it } from "vitest";
import {
  toRustPolarHydroConfig,
  toRustPolarHydroInitial
} from "../src/formation/wasm-hydrodynamics";

describe("PSFE Rust WASM boundary normalization", () => {
  it("fills Rust-required configuration defaults consistently with the TS reference", () => {
    const result = toRustPolarHydroConfig({
      radialCells: 128,
      azimuthalCells: 8,
      innerRadiusM: 1e10,
      outerRadiusM: 1e12,
      stellarMassKg: 1.98847e30
    });
    expect(result).toMatchObject({
      adiabaticIndex: 1.4,
      cfl: 0.35,
      densityFloorKgM2: 1e-12,
      pressureFloorPa: 1e-12,
      alphaViscosity: 0,
      coolingTimeOrbits: 1,
      irradiationTemperatureK: 10,
      dustStokesNumber: 0.01,
      gasToDustRatio: 100,
      irradiationTemperatureProfileK: []
    });
    expect(Number.isFinite(result.maximumTimeStepSeconds)).toBe(true);
  });

  it("copies supplied profiles and preserves explicit solver settings", () => {
    const profile = [10, 20, 30, 40];
    const result = toRustPolarHydroConfig({
      radialCells: 4,
      azimuthalCells: 8,
      innerRadiusM: 1e10,
      outerRadiusM: 1e12,
      stellarMassKg: 1e30,
      cfl: 0.2,
      irradiationTemperatureProfileK: profile
    });
    expect(result.cfl).toBe(0.2);
    expect(result.irradiationTemperatureProfileK).toEqual(profile);
    expect(result.irradiationTemperatureProfileK).not.toBe(profile);
  });

  it("normalizes optional initial velocities and profiles for serde", () => {
    const result = toRustPolarHydroInitial({
      surfaceDensityKgM2: 100,
      temperatureK: 80
    });
    expect(result).toEqual({
      surfaceDensityKgM2: 100,
      temperatureK: 80,
      radialVelocityMPerSecond: 0,
      azimuthalVelocityMPerSecond: 0,
      surfaceDensityProfileKgM2: [],
      temperatureProfileK: [],
      radialVelocityProfileMPerSecond: [],
      azimuthalVelocityProfileMPerSecond: [],
      dustSurfaceDensityProfileKgM2: [],
      dustRadialVelocityProfileMPerSecond: [],
      dustAzimuthalVelocityProfileMPerSecond: [],
      meanMolecularWeight: 2.34
    });
  });
});
