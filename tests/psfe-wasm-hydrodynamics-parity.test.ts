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

interface ParityScenario {
  name: string;
  radialCells: number;
  azimuthalCells: number;
  alphaViscosity: number;
  coolingTimeOrbits: number;
  irradiationTemperatureK: number;
  dustStokesNumber: number;
  gasToDustRatio: number;
  durationSeconds: number;
  densityNormalizationKgM2: number;
  temperatureNormalizationK: number;
  gasRadialVelocityMPerSecond: number;
  dustRadialVelocityMPerSecond: number;
  orbitalVelocityFactor: number;
}

const scenarios: ParityScenario[] = [
  {
    name: "reference low-viscosity disk",
    radialCells: 8,
    azimuthalCells: 8,
    alphaViscosity: 1e-4,
    coolingTimeOrbits: 8,
    irradiationTemperatureK: 20,
    dustStokesNumber: 0.05,
    gasToDustRatio: 100,
    durationSeconds: 6_000,
    densityNormalizationKgM2: 500,
    temperatureNormalizationK: 80,
    gasRadialVelocityMPerSecond: -0.2,
    dustRadialVelocityMPerSecond: -0.1,
    orbitalVelocityFactor: 0.995
  },
  {
    name: "viscous disk with stronger dust coupling",
    radialCells: 12,
    azimuthalCells: 8,
    alphaViscosity: 5e-3,
    coolingTimeOrbits: 4,
    irradiationTemperatureK: 18,
    dustStokesNumber: 0.2,
    gasToDustRatio: 50,
    durationSeconds: 4_000,
    densityNormalizationKgM2: 700,
    temperatureNormalizationK: 100,
    gasRadialVelocityMPerSecond: -0.1,
    dustRadialVelocityMPerSecond: -0.4,
    orbitalVelocityFactor: 0.99
  },
  {
    name: "weakly coupled low-dust disk",
    radialCells: 8,
    azimuthalCells: 12,
    alphaViscosity: 3e-4,
    coolingTimeOrbits: 12,
    irradiationTemperatureK: 15,
    dustStokesNumber: 0.01,
    gasToDustRatio: 200,
    durationSeconds: 8_000,
    densityNormalizationKgM2: 350,
    temperatureNormalizationK: 60,
    gasRadialVelocityMPerSecond: -0.05,
    dustRadialVelocityMPerSecond: -0.08,
    orbitalVelocityFactor: 0.998
  }
];

function createScenarioInputs(scenario: ParityScenario): {
  config: PolarHydroConfig;
  initial: PolarHydroInitialState;
} {
  const config: PolarHydroConfig = {
    radialCells: scenario.radialCells,
    azimuthalCells: scenario.azimuthalCells,
    innerRadiusM: 5e10,
    outerRadiusM: 1.5e11,
    stellarMassKg: STAR_MASS,
    adiabaticIndex: 1.4,
    cfl: 0.3,
    maximumTimeStepSeconds: 200,
    alphaViscosity: scenario.alphaViscosity,
    coolingTimeOrbits: scenario.coolingTimeOrbits,
    irradiationTemperatureK: scenario.irradiationTemperatureK,
    dustStokesNumber: scenario.dustStokesNumber,
    gasToDustRatio: scenario.gasToDustRatio
  };
  const radialCentres = Array.from({ length: scenario.radialCells }, (_, i) =>
    config.innerRadiusM * Math.pow(
      config.outerRadiusM / config.innerRadiusM,
      (i + 0.5) / scenario.radialCells
    )
  );
  const gasDensity = (radiusM: number): number =>
    scenario.densityNormalizationKgM2 * Math.pow(radiusM / 1e11, -1);
  const orbitalVelocity = (radiusM: number): number =>
    scenario.orbitalVelocityFactor * Math.sqrt(G * STAR_MASS / radiusM);

  const initial: PolarHydroInitialState = {
    surfaceDensityKgM2: scenario.densityNormalizationKgM2,
    temperatureK: scenario.temperatureNormalizationK,
    meanMolecularWeight: 2.34,
    surfaceDensityProfileKgM2: radialCentres.map(gasDensity),
    temperatureProfileK: radialCentres.map(radiusM =>
      scenario.temperatureNormalizationK * Math.pow(radiusM / 1e11, -0.5)
    ),
    radialVelocityProfileMPerSecond: radialCentres.map(() => scenario.gasRadialVelocityMPerSecond),
    azimuthalVelocityProfileMPerSecond: radialCentres.map(orbitalVelocity),
    dustSurfaceDensityProfileKgM2: radialCentres.map(radiusM =>
      gasDensity(radiusM) / scenario.gasToDustRatio
    ),
    dustRadialVelocityProfileMPerSecond: radialCentres.map(() => scenario.dustRadialVelocityMPerSecond),
    dustAzimuthalVelocityProfileMPerSecond: radialCentres.map(orbitalVelocity)
  };
  return { config, initial };
}

describe("PSFE Rust/WASM versus TypeScript hydrodynamics parity", () => {
  beforeAll(() => {
    const wasmBytes = readFileSync(new URL("../src/formation/wasm/pkg/psfe_core_bg.wasm", import.meta.url));
    initSync(wasmBytes);
  });

  it.each(scenarios)("matches diagnostics and radial profiles: $name", scenario => {
    const { config, initial } = createScenarioInputs(scenario);
    const rustSnapshot = JSON.parse(run_polar_hydrodynamics_json(
      JSON.stringify(toRustPolarHydroConfig(config)),
      JSON.stringify(toRustPolarHydroInitial(initial)),
      scenario.durationSeconds
    )) as {
      diagnostics: Record<string, number>;
      radialAverageSurfaceDensityKgM2: number[];
      radialAverageDustSurfaceDensityKgM2: number[];
    };

    const tsSolver = new PolarProtoplanetaryHydro(config, initial);
    const tsDiagnostics = tsSolver.advance(scenario.durationSeconds);
    const rustDiagnostics = rustSnapshot.diagnostics;

    // The integrators must take the same number of adaptive steps before
    // cumulative source-term energies can be compared meaningfully.
    expect(rustDiagnostics.substeps, "Rust/WASM and TypeScript must use the same substep count")
      .toBe(tsDiagnostics.substeps);

    const close = (actual: number, expected: number, label: string, relativeTolerance = 2e-7): void => {
      const scale = Math.max(Math.abs(actual), Math.abs(expected), 1e-30);
      const relativeError = Math.abs(actual - expected) / scale;
      expect(relativeError, `${scenario.name} / ${label}: actual=${actual}, expected=${expected}, relativeError=${relativeError}`)
        .toBeLessThan(relativeTolerance);
    };

    // Conservation residuals are differences between several ~1e25 kg
    // quantities. Their final few ulps are not meaningful cross-runtime
    // parity targets; validate each solver's normalized conservation budget
    // independently instead of comparing two cancellation-dominated residuals.
    expect(
      Math.abs(rustDiagnostics.massConservationErrorKg) / rustDiagnostics.initialGasMassKg,
      `${scenario.name} / Rust gas mass conservation`
    ).toBeLessThan(1e-10);
    expect(
      Math.abs(tsDiagnostics.massConservationErrorKg) / tsDiagnostics.initialGasMassKg,
      `${scenario.name} / TypeScript gas mass conservation`
    ).toBeLessThan(1e-10);
    expect(
      Math.abs(rustDiagnostics.dustMassConservationErrorKg) / rustDiagnostics.initialDustMassKg,
      `${scenario.name} / Rust dust mass conservation`
    ).toBeLessThan(1e-10);
    expect(
      Math.abs(tsDiagnostics.dustMassConservationErrorKg) / tsDiagnostics.initialDustMassKg,
      `${scenario.name} / TypeScript dust mass conservation`
    ).toBeLessThan(1e-10);

    for (const key of [
      "elapsedTimeSeconds",
      "gasMassKg",
      "initialGasMassKg",
      "innerBoundaryMassLossKg",
      "outerBoundaryMassLossKg",
      "totalEnergyJ",
      "initialTotalEnergyJ",
      "innerBoundaryEnergyLossJ",
      "outerBoundaryEnergyLossJ",
      "stellarGravityWorkJ",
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
      "dragDissipationEnergyJ",
      "dragEnergyTransferToGasJ"
    ] as const) {
      close(rustDiagnostics[key], tsDiagnostics[key], key);
    }

    // The residual is already at floating-point cancellation noise (~1e-15
    // of the disk energy). Cross-runtime relative parity is undefined near zero;
    // enforce the physical budget bound independently for each implementation.
    const rustEnergyScale = rustDiagnostics.initialTotalEnergyJ;
    const tsEnergyScale = tsDiagnostics.initialTotalEnergyJ;
    expect(Math.abs(rustDiagnostics.energyBudgetResidualJ) / rustEnergyScale,
      scenario.name + " / Rust normalized energy budget residual").toBeLessThan(5e-3);
    expect(Math.abs(tsDiagnostics.energyBudgetResidualJ) / tsEnergyScale,
      scenario.name + " / TypeScript normalized energy budget residual").toBeLessThan(5e-3);

    // Positive physical dissipation/cooling budgets must remain positive in every
    // configured scenario; parity alone could let two implementations share a sign bug.
    expect(rustDiagnostics.viscousHeatingEnergyJ, `${scenario.name} / viscous shear must thermalize`)
      .toBeGreaterThan(0);
    expect(rustDiagnostics.radiatedEnergyJ, `${scenario.name} / hot disk must radiate energy`)
      .toBeGreaterThan(0);
    expect(rustDiagnostics.dragDissipationEnergyJ, `${scenario.name} / gas-dust drag must dissipate relative motion`)
      .toBeGreaterThan(0);

    expect(rustDiagnostics.substeps).toBeGreaterThan(0);
    expect(rustDiagnostics.substeps).toBeLessThan(2_000_000);
    expect(rustSnapshot.radialAverageSurfaceDensityKgM2).toHaveLength(scenario.radialCells);
    expect(rustSnapshot.radialAverageDustSurfaceDensityKgM2).toHaveLength(scenario.radialCells);

    const tsGas = tsSolver.radialAverageSurfaceDensityKgM2();
    const tsDust = tsSolver.radialAverageDustSurfaceDensityKgM2();
    for (let i = 0; i < scenario.radialCells; i++) {
      close(rustSnapshot.radialAverageSurfaceDensityKgM2[i], tsGas[i], `gas radial profile[${i}]`);
      close(rustSnapshot.radialAverageDustSurfaceDensityKgM2[i], tsDust[i], `dust radial profile[${i}]`);
    }
  });
});
