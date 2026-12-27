/** Browser bridge for the composed Rust satellite-system lifecycle pipeline. */
import { form_circumplanetary_satellite_systems_json, run_satellite_system_pipeline_json } from "./wasm/pkg/psfe_core.js";
/** Input DTO consumed by the Rust CPD formation WASM adapter (not a TS solver). */
export interface CircumplanetarySatelliteSystemInput {
  stellarMassKg: number;
  meanMolecularWeight?: number;
  feedingZoneHillRadii?: number;
  radialEdgesM: readonly number[];
  gasSnapshot: {
    gasSurfaceDensityKgM2: readonly number[];
    dustSurfaceDensityKgM2: readonly number[];
    temperatureK: readonly number[];
    dustStokesNumber: readonly number[];
    waterSnowLineRadiusM: number | null;
  };
  planets: ReadonlyArray<{
    id: string; massKg: number; radiusM: number; semiMajorAxisM: number;
    eccentricity: number; satelliteBulkDensityKgM3?: number;
  }>;
  diskLifetimeSeconds: number;
  minimumSatelliteMassKg?: number;
  solidCaptureEfficiency?: number;
}

export interface RustSatelliteSystemPipelineInput {
  circumplanetaryFormation?: unknown | null;
  satelliteCaptures?: Array<{ parentId: string; input: unknown }>;
  encounterCaptures?: Array<{ parentId: string; planetary: boolean; input: unknown }>;
  ringEvolutions?: Array<{ parentId: string; input: unknown }>;
  tidalEvolutions?: unknown[];
  circumplanetaryAccretion?: unknown[];
  circumplanetaryDiskEvolution?: unknown[];
  satelliteDynamics?: unknown | null;
  satelliteCollisionResolution?: { materialStrengthPa: number; fragmentBins?: number; maximumCollisionEvents?: number } | null;
}
export interface RustSatelliteLifecycleRecord {
  id: string; parentId: string; massKg: number; physicalRadiusM: number;
  initialSemiMajorAxisM: number; finalSemiMajorAxisM: number;
  eccentricity: number; origin: string; tidalEvolutionIndex: number | null;
}
export interface RustSatelliteSystemPipelineResult {
  status: "no-satellites" | "formed-no-tidal-evolution" | "formed-and-tidally-evolved";
  satellites: RustSatelliteLifecycleRecord[];
  satelliteCollisionEvolution?: unknown | null;
  massLedger: {
    circumplanetaryFormedSatelliteMassKg: number;
    dissipativeCaptureMassKg: number;
    encounterCaptureMassKg: number;
    ringAccretedSatelliteMassKg: number;
    totalSatelliteMassKg: number;
    satelliteCount: number;
    massSourcesRequireIndependentInputs: boolean;
  };
  caveats: string[];
  [key: string]: unknown;
}

export interface RustCircumplanetaryFormationResult {
  status: string;
  totalFeedingZoneSolidMassKg: number;
  totalCapturedSolidMassKg: number;
  totalSatelliteMassKg: number;
  satelliteCount: number;
  planets: Array<{
    parentId: string;
    feedingZoneSolidMassKg: number;
    capturedSolidMassKg: number;
    satelliteCount: number;
    satellites: Array<{ id: string; massKg: number; semiMajorAxisM: number; sourceAnnulusIndex: number }>;
    formation: {
      candidateAnnulusCount: number;
      rejectedByHillSpacingCount: number;
      migratedIntoRingCount: number;
      satellites: Array<{ id: string; massKg: number; semiMajorAxisM: number; sourceAnnulusIndex: number }>;
    } | null;
  }>;
  caveats: string[];
}

/** Convert the TypeScript reference-stage input to the Rust/WASM JSON contract. */
export function buildRustCircumplanetaryFormationInput(
  input: CircumplanetarySatelliteSystemInput
): Record<string, unknown> {
  return {
    stellarMassKg: input.stellarMassKg,
    meanMolecularWeight: input.meanMolecularWeight ?? null,
    feedingZoneHillRadii: input.feedingZoneHillRadii ?? null,
    radialEdgesM: [...input.radialEdgesM],
    gasSurfaceDensityKgM2: [...input.gasSnapshot.gasSurfaceDensityKgM2],
    dustSurfaceDensityKgM2: [...input.gasSnapshot.dustSurfaceDensityKgM2],
    temperatureK: [...input.gasSnapshot.temperatureK],
    dustStokesNumber: [...input.gasSnapshot.dustStokesNumber],
    waterSnowLineRadiusM: input.gasSnapshot.waterSnowLineRadiusM,
    planets: input.planets.map(parent => ({
      id: parent.id,
      massKg: parent.massKg,
      radiusM: parent.radiusM,
      semiMajorAxisM: parent.semiMajorAxisM,
      eccentricity: parent.eccentricity,
      satelliteBulkDensityKgM3: parent.satelliteBulkDensityKgM3 ?? null
    })),
    diskLifetimeSeconds: input.diskLifetimeSeconds,
    minimumSatelliteMassKg: input.minimumSatelliteMassKg ?? null,
    solidCaptureEfficiency: input.solidCaptureEfficiency ?? null
  };
}

/** Synchronous call; the generated WASM module must be initialized by the caller first. */
export function runRustCircumplanetaryFormation(
  input: CircumplanetarySatelliteSystemInput
): RustCircumplanetaryFormationResult {
  const request = buildRustCircumplanetaryFormationInput(input);
  return JSON.parse(form_circumplanetary_satellite_systems_json(JSON.stringify(request))) as
    RustCircumplanetaryFormationResult;
}

export function runRustSatelliteSystemPipeline(
  input: RustSatelliteSystemPipelineInput
): RustSatelliteSystemPipelineResult {
  return JSON.parse(run_satellite_system_pipeline_json(JSON.stringify(input))) as RustSatelliteSystemPipelineResult;
}
export function runRustSatelliteSystemPipelineInWorker(
  input: RustSatelliteSystemPipelineInput
): Promise<RustSatelliteSystemPipelineResult> {
  if (typeof Worker === "undefined") return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  const worker = new Worker(new URL("./psfe-satellite-system.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<{ result?: RustSatelliteSystemPipelineResult; error?: string }>) => {
      const response = event.data;
      const result = response.result;
      const error = response.error;
      if (typeof error === "string") finish(() => reject(new Error(error)));
      else if (result !== undefined) finish(() => resolve(result));
      else finish(() => reject(new Error("Rust satellite pipeline returned an empty response.")));
    };
    worker.onerror = event => finish(() => reject(new Error(event.message || "PSFE Rust satellite worker failed.")));
    worker.postMessage(input);
  });
}
