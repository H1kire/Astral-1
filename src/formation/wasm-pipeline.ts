import type { RustGiantImpactRequest } from "./wasm-impact";

/** Versioned request contract for the Rust PSFE pipeline WASM boundary. */
export interface RustFormationRequest {
  schemaVersion: number;
  seed: string;
  modelVersion: string;
  star: {
    id: string;
    massKg: number;
    radiusM: number;
    luminosityW: number;
    metallicitySolar: number;
  };
  disk: {
    id: string;
    massKg: number;
    innerRadiusM: number;
    outerRadiusM: number;
    characteristicRadiusM: number;
    metallicityDex: number;
    alphaViscosity: number;
    gasToDustRatio: number;
    dustStokesNumber?: number | null;
    photoevaporationRateKgPerSecond: number;
  };
  impactEvents?: RustGiantImpactRequest[];
  /** Optional, explicitly configured statistical asteroid/comet reservoirs. */
  smallBodyRegions?: Array<{
    id: string;
    kind: "asteroid-belt" | "classical-kuiper-belt" | "scattered-disk" | "detached-comet-reservoir";
    innerRadiusM: number;
    outerRadiusM: number;
    retentionFraction: number;
    bulkDensityKgM3: number;
    minimumBodyRadiusM: number;
    maximumBodyRadiusM: number;
    differentialSizeExponent: number;
    sizeBinCount?: number | null;
    composition: {
      silicates: number;
      carbonaceous: number;
      waterIce: number;
      metals: number;
    };
  }>;
  collisionRadiiM?: Record<string, number>;
  collisionImpactSettings?: Array<{
    targetBodyId: string;
    disruptionSpecificEnergyJPerKg: number;
    parentSemiMajorAxisM: number;
    debrisBulkDensityKgM3: number;
    ejectaSpeedFractionOfEscape?: number | null;
    postImpactRemnantRadiusM?: number | null;
    postImpactSatelliteBody?: {
      id: string;
      massKg: number;
      positionM: [number, number, number];
      velocityMPerSecond: [number, number, number];
    } | null;
    postImpactDebrisBodies?: Array<{
      id: string;
      massKg: number;
      positionM: [number, number, number];
      velocityMPerSecond: [number, number, number];
    }>;
  }>;
  scenario: {
    id: string;
    diskLifetimeSeconds: number;
    solidGrowthDurationSeconds: number;
    embryoAccretionDurationSeconds: number;
    endpointAgeSeconds: number;
    encounterIntegrationSeconds: number;
    maximumEmbryos: number;
  };
  solvers?: {
    radialCells?: number;
    azimuthalCells?: number;
    cfl?: number;
    maximumTimeStepSeconds?: number;
    enableHydrodynamics?: boolean;
    enableMigration?: boolean;
    enableEncounters?: boolean;
  };
}

export interface RustFormationStageDiagnostics {
  stage: string;
  wallTimeMilliseconds: number;
  stepCount: number;
  meshCellCount: number | null;
  conservation: {
    initialMassKg: number | null;
    finalMassKg: number | null;
    massBoundaryLossKg: number | null;
    massResidualKg: number | null;
    angularMomentumResidual: number | null;
    energyResidualJ: number | null;
  } | null;
  warnings: string[];
  caveats: string[];
}

export interface RustFormationResultEnvelope {
  schemaVersion: number;
  seed: string;
  modelVersion: string;
  completed: boolean;
  diagnostics: RustFormationStageDiagnostics[];
  stageSnapshots: Array<Record<string, unknown>>;
  finalSystem: Record<string, unknown> | null;
  caveats: string[];
}

/** Execute the Rust pipeline in a dedicated worker, keeping physics off the UI thread. */
export function runRustFormationPipelineInWorker(
  request: RustFormationRequest
): Promise<RustFormationResultEnvelope> {
  if (typeof Worker === "undefined") {
    return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  }
  const worker = new Worker(new URL("./psfe-pipeline.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<
      | { ok: true; result: RustFormationResultEnvelope }
      | { ok: false; error: string }
    >) => {
      const response = event.data;
      if (response.ok) finish(() => resolve(response.result));
      else finish(() => reject(new Error(response.error)));
    };
    worker.onerror = event => {
      finish(() => reject(new Error(event.message || "PSFE Rust pipeline worker failed.")));
    };
    worker.postMessage(request);
  });
}
