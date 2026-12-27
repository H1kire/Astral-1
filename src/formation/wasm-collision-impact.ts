import type { RustCollisionCandidate, RustGiantImpactResult } from "./wasm-impact";

export interface RustCollisionImpactClosureRequest {
  collision: RustCollisionCandidate;
  targetBodyId: string;
  disruptionSpecificEnergyJPerKg: number;
  parentSemiMajorAxisM: number;
  stellarMassKg: number;
  debrisBulkDensityKgM3: number;
  ejectaSpeedFractionOfEscape?: number | null;
}

export interface RustCollisionImpactClosureResult {
  collision: RustCollisionCandidate;
  impactAndSatellite: RustGiantImpactResult;
  couplingStatus: string;
  caveats: string[];
}

/** Convert a detected contact into a reduced-order impact result in a WASM Worker.
 * Material and orbital closure parameters are mandatory caller inputs.
 */
export function resolveRustCollisionImpactInWorker(
  request: RustCollisionImpactClosureRequest
): Promise<RustCollisionImpactClosureResult> {
  if (typeof Worker === "undefined") {
    return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  }
  const worker = new Worker(
    new URL("./psfe-collision-impact.worker.ts", import.meta.url),
    { type: "module" }
  );
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<
      | { ok: true; result: RustCollisionImpactClosureResult }
      | { ok: false; error: string }
    >) => {
      const response = event.data;
      if (response.ok) finish(() => resolve(response.result));
      else finish(() => reject(new Error(response.error)));
    };
    worker.onerror = event => {
      finish(() => reject(new Error(event.message || "PSFE collision-impact worker failed.")));
    };
    worker.postMessage(request);
  });
}
