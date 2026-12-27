/** Typed browser-worker boundary for the Rust small-body impact closure. */

export interface RustDisruptionStrengthLaw {
  strengthRegimeJPerKg: number;
  gravityRegimeJPerKg: number;
  transitionRadiusM: number;
  strengthExponent: number;
  gravityExponent: number;
}

export interface RustSmallBodyImpactRequest {
  targetMassKg: number;
  impactorMassKg: number;
  relativeSpeedMPerSecond: number;
  bulkDensityKgM3: number;
  strengthLaw: RustDisruptionStrengthLaw;
  minimumFragmentRadiusM: number;
  fragmentSizeExponent: number;
  fragmentSizeBinCount: number;
}

export interface RustSmallBodyFragmentBin {
  minimumRadiusM: number;
  maximumRadiusM: number;
  expectedObjectCount: number;
  massKg: number;
}

export interface RustSmallBodyImpactResult {
  totalMassBeforeKg: number;
  impactSpecificEnergyJPerKg: number;
  catastrophicDisruptionThresholdJPerKg: number;
  disruptionRatio: number;
  largestRemnantMassKg: number;
  fragmentMassKg: number;
  largestRemnantRadiusM: number;
  fragments: RustSmallBodyFragmentBin[];
  massConservationErrorKg: number;
  caveats: string[];
}

type WorkerResponse =
  | { ok: true; result: RustSmallBodyImpactResult }
  | { ok: false; error: string };

/** Resolve one explicitly parameterized collision in Rust/WASM, off the UI thread. */
export function resolveRustSmallBodyImpactInWorker(
  input: RustSmallBodyImpactRequest
): Promise<RustSmallBodyImpactResult> {
  if (typeof Worker === "undefined") {
    return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  }
  const worker = new Worker(
    new URL("./psfe-small-body-impact.worker.ts", import.meta.url),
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
    worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
      const response = event.data;
      if (response.ok) finish(() => resolve(response.result));
      else finish(() => reject(new Error(response.error)));
    };
    worker.onerror = event => {
      finish(() => reject(new Error(event.message || "PSFE small-body impact worker failed.")));
    };
    worker.postMessage(input);
  });
}
