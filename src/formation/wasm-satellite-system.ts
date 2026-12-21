/** Browser bridge for the composed Rust satellite-system lifecycle pipeline. */
import { run_satellite_system_pipeline_json } from "./wasm/pkg/psfe_core.js";

export interface RustSatelliteSystemPipelineInput {
  circumplanetaryFormation?: unknown | null;
  satelliteCaptures?: Array<{ parentId: string; input: unknown }>;
  encounterCaptures?: Array<{ parentId: string; planetary: boolean; input: unknown }>;
  ringEvolutions?: Array<{ parentId: string; input: unknown }>;
  tidalEvolutions?: unknown[];
  circumplanetaryAccretion?: unknown[];
  circumplanetaryDiskEvolution?: unknown[];
}
export interface RustSatelliteLifecycleRecord {
  id: string; parentId: string; massKg: number; physicalRadiusM: number;
  initialSemiMajorAxisM: number; finalSemiMajorAxisM: number;
  eccentricity: number; origin: string; tidalEvolutionIndex: number | null;
}
export interface RustSatelliteSystemPipelineResult {
  status: "no-satellites" | "formed-no-tidal-evolution" | "formed-and-tidally-evolved";
  satellites: RustSatelliteLifecycleRecord[];
  massLedger: {
    circumplanetaryFormedSatelliteMassKg: number;
    dissipativeCaptureMassKg: number;
    encounterCaptureMassKg: number;
    ringAccretedSatelliteMassKg: number;
    totalSatelliteMassKg: number;
    satelliteCount: number;
    massSourcesAreIndependent: boolean;
  };
  caveats: string[];
  [key: string]: unknown;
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
