/** Typed browser bridge for Rust circumplanetary-disk reservoirs and satellite formation. */
import {
  accrete_circumplanetary_disk_json,
  evolve_circumplanetary_disk_json,
  form_satellites_from_circumplanetary_disk_json
} from "./wasm/pkg/psfe_core.js";

export interface RustCircumplanetaryAccretionInput {
  id: string; initialDiskMassKg: number; incomingCircumstellarMassKg: number;
  captureFraction: number; diskRetentionFraction: number; directPlanetAccretionFraction: number;
}
export interface RustCircumplanetaryDiskEvolutionInput {
  id: string; initialDiskMassKg: number; durationSeconds: number;
  planetAccretionRateKgPerSecond: number; photoevaporationRateKgPerSecond: number;
  tidalStrippingRateKgPerSecond: number; transferToOtherDiskRateKgPerSecond: number;
  returnToCircumstellarDiskFraction: number;
}
export interface RustSatelliteDiskInput {
  id: string; parentMassKg: number; parentRadiusM: number; parentSemiMajorAxisM: number;
  stellarMassKg: number; satelliteBulkDensityKgM3: number; radialEdgesM: number[];
  solidSurfaceDensityKgM2: number[]; diskLifetimeSeconds: number; evolutionDurationSeconds: number;
  satelliteAccretionEfficiency?: number; minimumSatelliteMassKg?: number;
  mutualHillSpacingFactor?: number; migrationTimescaleSeconds?: number;
}
export interface RustFormedSatellite {
  id: string; massKg: number; physicalRadiusM: number; semiMajorAxisM: number;
  orbitalPeriodSeconds: number; eccentricity: number; inclinationRad: number;
  sourceAnnulusIndex: number; origin: "circumplanetary-disk";
}
export interface RustSatelliteFormationSnapshot {
  id: string; parentMassKg: number; parentRadiusM: number; parentBulkDensityKgM3: number;
  hillRadiusM: number; stableOuterRadiusM: number; fluidRocheLimitM: number;
  activeDiskLifetimeSeconds: number; initialDiskSolidMassKg: number; stableRegionSolidMassKg: number;
  ringReservoirMassKg: number; formedSatelliteMassKg: number; remainingDiskSolidMassKg: number;
  massConservationErrorKg: number; candidateAnnulusCount: number; rejectedByHillSpacingCount: number;
  migratedIntoRingCount: number; satellites: RustFormedSatellite[]; caveats: string[];
}
export function runRustCircumplanetaryAccretion(input: RustCircumplanetaryAccretionInput): unknown {
  return JSON.parse(accrete_circumplanetary_disk_json(JSON.stringify(input)));
}
export function runRustCircumplanetaryDiskEvolution(input: RustCircumplanetaryDiskEvolutionInput): unknown {
  return JSON.parse(evolve_circumplanetary_disk_json(JSON.stringify(input)));
}
export function runRustSatelliteFormation(input: RustSatelliteDiskInput): RustSatelliteFormationSnapshot {
  return JSON.parse(form_satellites_from_circumplanetary_disk_json(JSON.stringify(input))) as RustSatelliteFormationSnapshot;
}

type WorkerRequest =
  | { operation: "cpd-accretion"; input: RustCircumplanetaryAccretionInput }
  | { operation: "cpd-evolution"; input: RustCircumplanetaryDiskEvolutionInput }
  | { operation: "satellite-formation"; input: RustSatelliteDiskInput };
type WorkerResult = { operation: WorkerRequest["operation"]; result: unknown };
export function runRustSatellitePhysicsInWorker(request: WorkerRequest): Promise<WorkerResult["result"]> {
  if (typeof Worker === "undefined") return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  const worker = new Worker(new URL("./psfe-satellite-formation.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<{ ok: true; response: WorkerResult } | { ok: false; error: string }>) => {
      const response = event.data;
      if (response.ok) {
        const result = response.response.result;
        finish(() => resolve(result));
      } else {
        const message = response.error;
        finish(() => reject(new Error(message)));
      }
    };
    worker.onerror = event => finish(() => reject(new Error(event.message || "PSFE Rust satellite worker failed.")));
    worker.postMessage(request);
  });
}
