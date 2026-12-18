/** Browser-side client for the optional local Python/Numba/Cython PSFE worker. */
export const PSFE_PYTHON_PROTOCOL_VERSION = 1;
export const PSFE_PYTHON_DEFAULT_ENDPOINT = "http://127.0.0.1:8765";

export interface PythonHydroConfig {
  radialCells: number;
  azimuthalCells: number;
  innerRadiusM: number;
  outerRadiusM: number;
  stellarMassKg: number;
  adiabaticIndex?: number;
  cfl?: number;
  densityFloorKgM2?: number;
  pressureFloorPa?: number;
  maximumTimeStepSeconds?: number;
  alphaViscosity?: number;
  coolingTimeOrbits?: number;
  irradiationTemperatureK?: number;
  irradiationTemperatureProfileK?: readonly number[];
  dustStokesNumber?: number;
  gasToDustRatio?: number;
}
export interface PythonHydroInitialState {
  surfaceDensityKgM2: number;
  radialVelocityMPerSecond?: number;
  azimuthalVelocityMPerSecond?: number;
  temperatureK: number;
  meanMolecularWeight?: number;
  surfaceDensityProfileKgM2?: readonly number[];
  temperatureProfileK?: readonly number[];
  radialVelocityProfileMPerSecond?: readonly number[];
  azimuthalVelocityProfileMPerSecond?: readonly number[];
  dustSurfaceDensityProfileKgM2?: readonly number[];
  dustRadialVelocityProfileMPerSecond?: readonly number[];
  dustAzimuthalVelocityProfileMPerSecond?: readonly number[];
}
export interface PythonHydroDiagnostics {
  elapsedTimeSeconds: number;
  gasMassKg: number;
  initialGasMassKg: number;
  innerBoundaryMassLossKg: number;
  outerBoundaryMassLossKg: number;
  massConservationErrorKg: number;
  totalEnergyJ: number;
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
}
export interface PythonHydroResult {
  protocolVersion: number;
  backend: "python-numba-cython";
  diagnostics: PythonHydroDiagnostics;
  radialGasSurfaceDensityKgM2: number[];
  radialDustSurfaceDensityKgM2: number[];
}
export interface PythonHydroRequest {
  config: PythonHydroConfig;
  initial: PythonHydroInitialState;
  durationSeconds: number;
}
export class PythonHydroBridgeError extends Error {
  constructor(message: string) {
    super(message);
    this.name = "PythonHydroBridgeError";
  }
}
function assertProfile(values: readonly number[], expected: number, label: string): void {
  if (values.length !== expected || values.some(value => !Number.isFinite(value))) {
    throw new PythonHydroBridgeError(`${label} must contain ${expected} finite values.`);
  }
}
export async function checkPythonHydroBridge(
  endpoint = PSFE_PYTHON_DEFAULT_ENDPOINT,
  fetcher: typeof fetch = fetch
): Promise<boolean> {
  try {
    const response = await fetcher(`${endpoint}/health`, { method: "GET", mode: "cors" });
    if (!response.ok) return false;
    const value = await response.json() as { protocolVersion?: number; status?: string };
    return value.protocolVersion === PSFE_PYTHON_PROTOCOL_VERSION && value.status === "ready";
  } catch {
    return false;
  }
}
export async function advanceHydrodynamicsWithPython(
  request: PythonHydroRequest,
  endpoint = PSFE_PYTHON_DEFAULT_ENDPOINT,
  fetcher: typeof fetch = fetch
): Promise<PythonHydroResult> {
  const { config, initial, durationSeconds } = request;
  if (!Number.isInteger(config.radialCells) || config.radialCells < 4 ||
      !Number.isInteger(config.azimuthalCells) || config.azimuthalCells < 4) {
    throw new PythonHydroBridgeError("Hydrodynamics mesh dimensions are invalid.");
  }
  if (!Number.isFinite(durationSeconds) || durationSeconds <= 0) {
    throw new PythonHydroBridgeError("durationSeconds must be finite and positive.");
  }
  for (const [name, values] of Object.entries({
    surfaceDensityProfileKgM2: initial.surfaceDensityProfileKgM2,
    temperatureProfileK: initial.temperatureProfileK,
    radialVelocityProfileMPerSecond: initial.radialVelocityProfileMPerSecond,
    azimuthalVelocityProfileMPerSecond: initial.azimuthalVelocityProfileMPerSecond,
    dustSurfaceDensityProfileKgM2: initial.dustSurfaceDensityProfileKgM2,
    dustRadialVelocityProfileMPerSecond: initial.dustRadialVelocityProfileMPerSecond,
    dustAzimuthalVelocityProfileMPerSecond: initial.dustAzimuthalVelocityProfileMPerSecond,
    irradiationTemperatureProfileK: config.irradiationTemperatureProfileK
  })) {
    if (values !== undefined) assertProfile(values, config.radialCells, name);
  }
  let response: Response;
  try {
    response = await fetcher(`${endpoint}/v1/hydrodynamics/advance`, {
      method: "POST",
      mode: "cors",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ protocolVersion: PSFE_PYTHON_PROTOCOL_VERSION, ...request })
    });
  } catch (error) {
    throw new PythonHydroBridgeError(
      `Cannot reach the local PSFE Python worker at ${endpoint}. Start it with: python -m psfe_compute.service. ${String(error)}`
    );
  }
  const payload = await response.json() as Partial<PythonHydroResult> & { error?: string };
  if (!response.ok) throw new PythonHydroBridgeError(payload.error ?? `Python worker returned HTTP ${response.status}.`);
  if (payload.protocolVersion !== PSFE_PYTHON_PROTOCOL_VERSION ||
      payload.backend !== "python-numba-cython" || !payload.diagnostics ||
      !Array.isArray(payload.radialGasSurfaceDensityKgM2) ||
      !Array.isArray(payload.radialDustSurfaceDensityKgM2)) {
    throw new PythonHydroBridgeError("Python worker returned an incompatible response.");
  }
  assertProfile(payload.radialGasSurfaceDensityKgM2, config.radialCells, "radialGasSurfaceDensityKgM2");
  assertProfile(payload.radialDustSurfaceDensityKgM2, config.radialCells, "radialDustSurfaceDensityKgM2");
  return payload as PythonHydroResult;
}
