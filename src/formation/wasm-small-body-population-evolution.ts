/** Typed browser-worker boundary for Rust small-body population evolution. */

export interface RustDisruptionStrengthLaw {
  strengthRegimeJPerKg: number;
  gravityRegimeJPerKg: number;
  transitionRadiusM: number;
  strengthExponent: number;
  gravityExponent: number;
}

export interface RustCollisionalPopulationBin {
  id: string;
  expectedObjectCount: number;
  totalMassKg: number;
  bulkDensityKgM3: number;
}

export interface RustCollisionPairKernel {
  binAId: string;
  binBId: string;
  intrinsicCollisionProbabilityPerM2Second: number;
  relativeSpeedMPerSecond: number;
}

export interface RustSmallBodyCollisionRateInput {
  timeStepSeconds: number;
  populationBins: RustCollisionalPopulationBin[];
  pairKernels: RustCollisionPairKernel[];
}

export interface RustSmallBodyPopulationEvolutionRequest {
  collisionInput: RustSmallBodyCollisionRateInput;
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

export interface RustCollisionalPopulationBinResult {
  id: string;
  expectedObjectCount: number;
  totalMassKg: number;
  bulkDensityKgM3: number;
}

export interface RustCollisionProductSpectrum {
  binAId: string;
  binBId: string;
  expectedCollisionCount: number;
  largestRemnantMassKg: number;
  largestRemnantRadiusM: number;
  expectedLargestRemnantCount: number;
  fragmentMassKg: number;
  fragments: RustSmallBodyFragmentBin[];
  impactSpecificEnergyJPerKg: number;
  disruptionRatio: number;
}

export interface RustSmallBodyPopulationEvolutionResult {
  timeStepSeconds: number;
  initialPopulationMassKg: number;
  survivingPopulationMassKg: number;
  collisionProductMassKg: number;
  finalPopulationMassKg: number;
  massConservationErrorKg: number;
  expectedCollisionCount: number;
  survivingPopulationBins: RustCollisionalPopulationBinResult[];
  collisionProducts: RustCollisionProductSpectrum[];
  caveats: string[];
}

type WorkerResponse =
  | { ok: true; result: RustSmallBodyPopulationEvolutionResult }
  | { ok: false; error: string };

/** Evolve size-binned small-body populations in Rust/WASM off the UI thread. */
export function evolveRustSmallBodyPopulationInWorker(
  input: RustSmallBodyPopulationEvolutionRequest
): Promise<RustSmallBodyPopulationEvolutionResult> {
  if (typeof Worker === "undefined") {
    return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  }

  const worker = new Worker(
    new URL("./psfe-small-body-population-evolution.worker.ts", import.meta.url),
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
      finish(() => reject(new Error(event.message || "PSFE small-body population worker failed.")));
    };

    worker.postMessage(input);
  });
}
