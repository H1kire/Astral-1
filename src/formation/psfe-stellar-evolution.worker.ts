import init, { evolve_star_to_endpoint_json } from "./wasm/pkg/psfe_core.js";
import type {
  RustStellarEvolutionInput,
  RustStellarEvolutionSnapshot
} from "./wasm-stellar-evolution";

type WorkerResponse =
  | { ok: true; result: RustStellarEvolutionSnapshot }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<RustStellarEvolutionInput>) => void) | null;
  postMessage(message: WorkerResponse): void;
};
let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<RustStellarEvolutionInput>) => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const json = evolve_star_to_endpoint_json(JSON.stringify(event.data));
    const result = JSON.parse(json) as RustStellarEvolutionSnapshot;
    scope.postMessage({ ok: true, result });
  } catch (error) {
    scope.postMessage({
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    });
  }
};
