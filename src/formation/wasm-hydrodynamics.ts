/** Browser request types for the Rust polar-hydrodynamics WASM boundary. */
export interface PolarHydroConfig {
  radialCells: number; azimuthalCells: number; innerRadiusM: number; outerRadiusM: number; stellarMassKg: number;
  adiabaticIndex?: number; cfl?: number; densityFloorKgM2?: number; pressureFloorPa?: number;
  maximumTimeStepSeconds?: number; alphaViscosity?: number; coolingTimeOrbits?: number;
  irradiationTemperatureK?: number; irradiationTemperatureProfileK?: readonly number[];
  dustStokesNumber?: number; gasToDustRatio?: number;
}
export interface PolarHydroInitialState {
  surfaceDensityKgM2: number; radialVelocityMPerSecond?: number; azimuthalVelocityMPerSecond?: number;
  temperatureK: number; meanMolecularWeight?: number; surfaceDensityProfileKgM2?: readonly number[];
  temperatureProfileK?: readonly number[]; radialVelocityProfileMPerSecond?: readonly number[];
  azimuthalVelocityProfileMPerSecond?: readonly number[]; dustSurfaceDensityProfileKgM2?: readonly number[];
  dustRadialVelocityProfileMPerSecond?: readonly number[]; dustAzimuthalVelocityProfileMPerSecond?: readonly number[];
}

export interface RustPolarHydroConfig {
  radialCells: number;
  azimuthalCells: number;
  innerRadiusM: number;
  outerRadiusM: number;
  stellarMassKg: number;
  adiabaticIndex: number;
  cfl: number;
  densityFloorKgM2: number;
  pressureFloorPa: number;
  maximumTimeStepSeconds: number;
  alphaViscosity: number;
  coolingTimeOrbits: number;
  irradiationTemperatureK: number;
  irradiationTemperatureProfileK: number[];
  dustStokesNumber: number;
  gasToDustRatio: number;
}

export interface RustPolarHydroInitial {
  surfaceDensityKgM2: number;
  temperatureK: number;
  radialVelocityMPerSecond: number;
  azimuthalVelocityMPerSecond: number;
  surfaceDensityProfileKgM2: number[];
  temperatureProfileK: number[];
  radialVelocityProfileMPerSecond: number[];
  azimuthalVelocityProfileMPerSecond: number[];
  dustSurfaceDensityProfileKgM2: number[];
  dustRadialVelocityProfileMPerSecond: number[];
  dustAzimuthalVelocityProfileMPerSecond: number[];
  meanMolecularWeight: number;
}

export interface RustPolarHydroSnapshot {
  diagnostics: {
    elapsedTimeSeconds: number;
    gasMassKg: number;
    initialGasMassKg: number;
    innerBoundaryMassLossKg: number;
    outerBoundaryMassLossKg: number;
    massConservationErrorKg: number;
    totalEnergyJ: number;
    initialTotalEnergyJ: number;
    innerBoundaryEnergyLossJ: number;
    outerBoundaryEnergyLossJ: number;
    stellarGravityWorkJ: number;
    energyBudgetResidualJ: number;
    minimumSurfaceDensityKgM2: number;
    minimumPressurePa: number;
    maximumMachNumber: number;
    radialCells: number;
    azimuthalCells: number;
    dustMassKg: number;
    initialDustMassKg: number;
    dustMassConservationErrorKg: number;
    innerDustBoundaryMassLossKg: number;
    outerDustBoundaryMassLossKg: number;
    maximumDustToGasRatio: number;
    viscousHeatingEnergyJ: number;
    radiatedEnergyJ: number;
    dragDissipationEnergyJ: number;
    dragEnergyTransferToGasJ: number;
    substeps: number;
  };
  radialAverageSurfaceDensityKgM2: number[];
  radialAverageDustSurfaceDensityKgM2: number[];
}

/** Materialize every Rust-required field at the browser/WASM boundary. */
export function toRustPolarHydroConfig(config: PolarHydroConfig): RustPolarHydroConfig {
  return {
    radialCells: config.radialCells,
    azimuthalCells: config.azimuthalCells,
    innerRadiusM: config.innerRadiusM,
    outerRadiusM: config.outerRadiusM,
    stellarMassKg: config.stellarMassKg,
    adiabaticIndex: config.adiabaticIndex ?? 1.4,
    cfl: config.cfl ?? 0.35,
    densityFloorKgM2: config.densityFloorKgM2 ?? 1e-12,
    pressureFloorPa: config.pressureFloorPa ?? 1e-12,
    maximumTimeStepSeconds: config.maximumTimeStepSeconds ?? Number.MAX_VALUE,
    alphaViscosity: config.alphaViscosity ?? 0,
    coolingTimeOrbits: config.coolingTimeOrbits ?? 1,
    irradiationTemperatureK: config.irradiationTemperatureK ?? 10,
    irradiationTemperatureProfileK: [...(config.irradiationTemperatureProfileK ?? [])],
    dustStokesNumber: config.dustStokesNumber ?? 0.01,
    gasToDustRatio: config.gasToDustRatio ?? 100
  };
}

/** Materialize empty optional profiles explicitly for the serde JSON boundary. */
export function toRustPolarHydroInitial(initial: PolarHydroInitialState): RustPolarHydroInitial {
  return {
    surfaceDensityKgM2: initial.surfaceDensityKgM2,
    temperatureK: initial.temperatureK,
    radialVelocityMPerSecond: initial.radialVelocityMPerSecond ?? 0,
    azimuthalVelocityMPerSecond: initial.azimuthalVelocityMPerSecond ?? 0,
    surfaceDensityProfileKgM2: [...(initial.surfaceDensityProfileKgM2 ?? [])],
    temperatureProfileK: [...(initial.temperatureProfileK ?? [])],
    radialVelocityProfileMPerSecond: [...(initial.radialVelocityProfileMPerSecond ?? [])],
    azimuthalVelocityProfileMPerSecond: [...(initial.azimuthalVelocityProfileMPerSecond ?? [])],
    dustSurfaceDensityProfileKgM2: [...(initial.dustSurfaceDensityProfileKgM2 ?? [])],
    dustRadialVelocityProfileMPerSecond: [...(initial.dustRadialVelocityProfileMPerSecond ?? [])],
    dustAzimuthalVelocityProfileMPerSecond: [...(initial.dustAzimuthalVelocityProfileMPerSecond ?? [])],
    meanMolecularWeight: initial.meanMolecularWeight ?? 2.34
  };
}

type WorkerResponse =
  | { ok: true; result: RustPolarHydroSnapshot }
  | { ok: false; error: string };

/** Execute the Rust solver off the UI thread through its dedicated WASM worker. */
export function runPolarHydrodynamicsInWorker(
  config: PolarHydroConfig,
  initial: PolarHydroInitialState,
  durationSeconds: number
): Promise<RustPolarHydroSnapshot> {
  if (!Number.isFinite(durationSeconds) || durationSeconds <= 0) {
    return Promise.reject(new RangeError("durationSeconds must be finite and positive."));
  }
  if (typeof Worker === "undefined") {
    return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  }

  const worker = new Worker(new URL("./psfe-hydro.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
      const response = event.data;
      if (response.ok) finish(() => resolve(response.result));
      else finish(() => reject(new Error(response.error)));
    };
    worker.onerror = event => {
      finish(() => reject(new Error(event.message || "PSFE WASM worker failed.")));
    };
    worker.postMessage({
      config: toRustPolarHydroConfig(config),
      initial: toRustPolarHydroInitial(initial),
      durationSeconds
    });
  });
}
