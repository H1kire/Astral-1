import init, { evolve_small_body_population_json } from "./wasm/pkg/psfe_core.js";
import type {
  RustSmallBodyPopulationEvolutionRequest,
  RustSmallBodyPopulationEvolutionResult
} from "./wasm-small-body-population-evolution";

type WorkerResponse =
  | { ok: true; result: RustSmallBodyPopulationEvolutionResult }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<RustSmallBodyPopulationEvolutionRequest>) => void) | null;
  postMessage(message: WorkerResponse): void;
};

let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<RustSmallBodyPopulationEvolutionRequest>) => {
  try {
    wasmReady ??= init();
    await wasmReady;

    const json = evolve_small_body_population_json(JSON.stringify(event.data));
    const result = JSON.parse(json) as RustSmallBodyPopulationEvolutionResult;
    scope.postMessage({ ok: true, result });
  } catch (error) {
    scope.postMessage({
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    });
  }
};
