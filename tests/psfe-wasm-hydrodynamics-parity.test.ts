import { beforeAll, describe, expect, it } from "vitest";
// @ts-expect-error -- Node built-ins are used only by this Vitest test, not by the browser app.
import { readFileSync } from "node:fs";
import { initSync, run_polar_hydrodynamics_json } from "../src/formation/wasm/pkg/psfe_core.js";
import {
  PolarProtoplanetaryHydro,
  type PolarHydroConfig,
  type PolarHydroInitialState
} from "../src/formation/polar-hydrodynamics";
import { toRustPolarHydroConfig, toRustPolarHydroInitial } from "../src/formation/wasm-hydrodynamics";

const G = 6.67430e-11;
const STAR_MASS = 1.98847e30;
const RADIAL_CELLS = 8;
const AZIMUTHAL_CELLS = 8;
const DURATION_SECONDS = 6_000;

const config: PolarHydroConfig = {
  radialCells: RADIAL_CELLS,
  azimuthalCells: AZIMUTHAL_CELLS,
  innerRadiusM: 5e10,
  outerRadiusM: 1.5e11,
  stellarMassKg: STAR_MASS,
  adiabaticIndex: 1.4,
  cfl: 0.3,
  maximumTimeStepSeconds: 200,
  alphaViscosity: 1e-4,
  coolingTimeOrbits: 8,
  irradiationTemperatureK: 20,
  dustStokesNumber: 0.05,
  gasToDustRatio: 100
};

const radialCentres = Array.from({ length: RADIAL_CELLS }, (_, i) =>
  config.innerRadiusM! * Math.pow(config.outerRadiusM! / config.innerRadiusM!, (i + 0.5) / RADIAL_CELLS)
);

const initial: PolarHydroInitialState = {
  surfaceDensityKgM2: 500,
  temperatureK: 80,
  meanMolecularWeight: 2.34,
  surfaceDensityProfileKgM2: radialCentres.map(r => 500 * Math.pow(r / 1e11, -1)),
  temperatureProfileK: radialCentres.map(r => 80 * Math.pow(r / 1e11, -0.5)),
  radialVelocityProfileMPerSecond: radialCentres.map(() => -0.2),
  azimuthalVelocityProfileMPerSecond: radialCentres.map(r => 0.995 * Math.sqrt(G * STAR_MASS / r)),
  dustSurfaceDensityProfileKgM2: radialCentres.map(r => 5 * Math.pow(r / 1e11, -1)),
  dustRadialVelocityProfileMPerSecond: radialCentres.map(() => -0.1),
  dustAzimuthalVelocityProfileMPerSecond: radialCentres.map(r => 0.995 * Math.sqrt(G * STAR_MASS / r))
};

describe("PSFE Rust/WASM versus TypeScript hydrodynamics parity", () => {
  beforeAll(async () => {
    const wasmBytes = readFileSync(new URL("../src/formation/wasm/pkg/psfe_core_bg.wasm", import.meta.url));
    initSync(wasmBytes);
  });

  it("matches gas/dust mass, energy diagnostics and radial profiles", () => {
    const rustSnapshot = JSON.parse(run_polar_hydrodynamics_json(
      JSON.stringify(toRustPolarHydroConfig(config)),
      JSON.stringify(toRustPolarHydroInitial(initial)),
      DURATION_SECONDS
    )) as {
      diagnostics: Record<string, number>;
      radialAverageSurfaceDensityKgM2: number[];
      radialAverageDustSurfaceDensityKgM2: number[];
    };

    const tsSolver = new PolarProtoplanetaryHydro(config, initial);
    const tsDiagnostics = tsSolver.advance(DURATION_SECONDS);
    const rustDiagnostics = rustSnapshot.diagnostics;

    // A different integration schedule can accumulate drag dissipation differently
    // even when the final bulk diagnostics remain close. Keep the schedules identical
    // before comparing cumulative source-term energies.
    expect(rustDiagnostics.substeps, "Rust/WASM and TypeScript must use the same substep count")
      .toBe(tsDiagnostics.substeps);

    const close = (actual: number, expected: number, label: string, relativeTolerance = 2e-7): void => {
      const scale = Math.max(Math.abs(actual), Math.abs(expected), 1e-30);
      const relativeError = Math.abs(actual - expected) / scale;
      expect(relativeError, `${label}: actual=${actual}, expected=${expected}, relativeError=${relativeError}`).toBeLessThan(relativeTolerance);
    };

    for (const key of [
      "elapsedTimeSeconds",
      "gasMassKg",
      "initialGasMassKg",
      "innerBoundaryMassLossKg",
      "outerBoundaryMassLossKg",
      "totalEnergyJ",
      "minimumSurfaceDensityKgM2",
      "minimumPressurePa",
      "maximumMachNumber",
      "dustMassKg",
      "initialDustMassKg",
      "innerDustBoundaryMassLossKg",
      "outerDustBoundaryMassLossKg",
      "maximumDustToGasRatio",
      "viscousHeatingEnergyJ",
      "radiatedEnergyJ",
      "dragDissipationEnergyJ"
    ] as const) {
      close(rustDiagnostics[key], tsDiagnostics[key], key);
    }

    expect(rustDiagnostics.substeps).toBeGreaterThan(0);
    expect(rustDiagnostics.substeps).toBeLessThan(2_000_000);
    expect(rustSnapshot.radialAverageSurfaceDensityKgM2).toHaveLength(RADIAL_CELLS);
    expect(rustSnapshot.radialAverageDustSurfaceDensityKgM2).toHaveLength(RADIAL_CELLS);

    const tsGas = tsSolver.radialAverageSurfaceDensityKgM2();
    const tsDust = tsSolver.radialAverageDustSurfaceDensityKgM2();
    for (let i = 0; i < RADIAL_CELLS; i++) {
      close(rustSnapshot.radialAverageSurfaceDensityKgM2[i], tsGas[i], `gas radial profile[${i}]`);
      close(rustSnapshot.radialAverageDustSurfaceDensityKgM2[i], tsDust[i], `dust radial profile[${i}]`);
    }
  });
});
