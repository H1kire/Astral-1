/** Typed opt-in browser adapters for Rust gas-reservoir and pebble-demand stages. */
export interface RustGasReservoirBody {
  id: string;
  massKg: number;
  semiMajorAxisM: number;
}
export interface RustGasReservoirAllocationRequest {
  stellarMassKg: number;
  radialEdgesM: number[];
  gasSurfaceDensityKgM2: number[];
  bodies: RustGasReservoirBody[];
  feedingZoneHillRadii?: number;
}
export interface RustGasReservoirBodyAllocation {
  bodyId: string;
  availableGasMassKg: number;
  feedingZoneInnerRadiusM: number;
  feedingZoneOuterRadiusM: number;
}
export interface RustGasReservoirAllocationResult {
  initialGasMassKg: number;
  allocatedGasMassKg: number;
  unallocatedGasMassKg: number;
  massConservationErrorKg: number;
  allocations: RustGasReservoirBodyAllocation[];
}
export interface RustPebbleBodyState {
  id: string;
  semiMajorAxisM: number;
  coreMassKg: number;
}
export interface RustPebbleAccretionRequest {
  stellarMassKg: number;
  meanMolecularWeight: number;
  alphaViscosity: number;
  radialEdgesM: number[];
  dustSurfaceDensityKgM2: number[];
  temperatureK: number[];
  pressureGradient: number[];
  particleStokesNumber: number[];
  bodies: RustPebbleBodyState[];
  durationSeconds: number;
  feedingZoneHillRadii?: number;
  minimumStokesNumber?: number;
}
export interface RustDiskDustAccretionRequest {
  id: string;
  cellIndex: number;
  requestedMassKg: number;
}
export interface RustPebbleAccretionStepPlan {
  requests: RustDiskDustAccretionRequest[];
  requestOwners: Array<{ requestId: string; bodyId: string }>;
  diagnostics: Array<{
    bodyId: string;
    pebbleIsolationMassKg: number;
    stokesNumber: number;
    accretionRateKgPerSecond: number;
  }>;
}
type Request =
  | { operation: "allocate-gas"; input: RustGasReservoirAllocationRequest }
  | { operation: "plan-pebbles"; input: RustPebbleAccretionRequest };
type Response =
  | { ok: true; operation: "allocate-gas"; result: RustGasReservoirAllocationResult }
  | { ok: true; operation: "plan-pebbles"; result: RustPebbleAccretionStepPlan }
  | { ok: false; error: string };

function execute<T>(request: Request): Promise<T> {
  if (typeof Worker === "undefined") return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  const worker = new Worker(new URL("./psfe-reservoirs.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<Response>) => {
      const response = event.data;
      if (!response.ok) finish(() => reject(new Error(response.error)));
      else finish(() => resolve(response.result as T));
    };
    worker.onerror = event => finish(() => reject(new Error(event.message || "PSFE reservoir worker failed.")));
    worker.postMessage(request);
  });
}

/** Allocate a finite gas inventory among all overlapping embryo feeding zones. */
export function allocateNebularGasInRustWorker(
  input: RustGasReservoirAllocationRequest
): Promise<RustGasReservoirAllocationResult> {
  return execute<RustGasReservoirAllocationResult>({ operation: "allocate-gas", input });
}

/** Build simultaneous, finite-annulus pebble demands; the disk solver applies the allocation. */
export function createPebbleAccretionRequestsInRustWorker(
  input: RustPebbleAccretionRequest
): Promise<RustPebbleAccretionStepPlan> {
  return execute<RustPebbleAccretionStepPlan>({ operation: "plan-pebbles", input });
}
