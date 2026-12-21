/** Typed browser bridge for Rust CPD supply, satellite formation and capacity analysis. */
import {
  estimate_satellite_system_capacity_json,
  form_circumplanetary_satellite_systems_json
} from "./wasm/pkg/psfe_core.js";

export interface RustCircumplanetaryParent {
  id: string; massKg: number; radiusM: number; semiMajorAxisM: number;
  eccentricity: number; satelliteBulkDensityKgM3?: number;
}
export interface RustCircumplanetaryFormationInput {
  stellarMassKg: number; meanMolecularWeight?: number; feedingZoneHillRadii?: number;
  radialEdgesM: number[]; gasSurfaceDensityKgM2: number[]; dustSurfaceDensityKgM2: number[];
  temperatureK: number[]; dustStokesNumber: number[]; waterSnowLineRadiusM: number | null;
  planets: RustCircumplanetaryParent[]; diskLifetimeSeconds: number;
  minimumSatelliteMassKg?: number; solidCaptureEfficiency?: number;
}
export interface RustSatelliteCapacityPlanet {
  id: string; massKg: number; radiusM: number; semiMajorAxisM: number; eccentricity: number;
}
export interface RustSatelliteCapacityInput {
  stellarMassKg: number; satelliteBulkDensityKgM3: number; radialEdgesM: number[];
  residualDustSurfaceDensityKgM2: number[]; planets: RustSatelliteCapacityPlanet[];
  feedingZoneHillRadii?: number; mutualHillSpacingFactor?: number; minimumSatelliteMassesKg?: number[];
}
export interface RustSatelliteCapacityResult {
  status: "upper-bound-only"; residualDiskSolidMassKg: number;
  allocatedFeedingZoneSolidMassKg: number; unallocatedResidualSolidMassKg: number;
  planets: Array<{
    planetId: string; hillRadiusM: number; fluidRocheLimitM: number; stableOuterRadiusM: number;
    feedingZoneInnerRadiusM: number; feedingZoneOuterRadiusM: number;
    optimisticLocalSolidReservoirKg: number; stableOrbitalWidthM: number;
    packingCapacityByThreshold: Array<{
      minimumSatelliteMassKg: number; massBudgetCount: number;
      orbitalPackingCount: number; maximumCount: number;
    }>;
  }>;
  thresholds: Array<{
    minimumSatelliteMassKg: number; minimumSatelliteRadiusM: number;
    perPlanetCounts: Record<string, number>; systemMaximumCount: number;
  }>;
  assumptions: string[];
}
export function runRustCircumplanetaryFormation(input: RustCircumplanetaryFormationInput): unknown {
  return JSON.parse(form_circumplanetary_satellite_systems_json(JSON.stringify(input)));
}
export function runRustSatelliteSystemCapacity(input: RustSatelliteCapacityInput): RustSatelliteCapacityResult {
  return JSON.parse(estimate_satellite_system_capacity_json(JSON.stringify(input))) as RustSatelliteCapacityResult;
}

type Request =
  | { operation: "cpd-formation"; input: RustCircumplanetaryFormationInput }
  | { operation: "satellite-capacity"; input: RustSatelliteCapacityInput };
export function runRustCircumplanetaryPhysicsInWorker(request: Request): Promise<unknown> {
  if (typeof Worker === "undefined") return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  const worker = new Worker(new URL("./psfe-cpd-formation.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<{ ok: true; result: unknown } | { ok: false; error: string }>) => {
      if ("result" in event.data) finish(() => resolve(event.data.result));
      else finish(() => reject(new Error(event.data.error)));
    };
    worker.onerror = event => finish(() => reject(new Error(event.message || "PSFE Rust CPD worker failed.")));
    worker.postMessage(request);
  });
}
