import init, { transition_to_post_impact_state_json } from "./wasm/pkg/psfe_core.js";
import type {
  RustPostImpactTransitionRequest,
  RustPostImpactTransitionResult
} from "./wasm-impact";

type WorkerResponse =
  | { ok: true; result: RustPostImpactTransitionResult }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<RustPostImpactTransitionRequest>) => void) | null;
  postMessage(message: WorkerResponse): void;
};
let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<RustPostImpactTransitionRequest>) => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const json = transition_to_post_impact_state_json(JSON.stringify(event.data));
    const result = JSON.parse(json) as RustPostImpactTransitionResult;
    scope.postMessage({ ok: true, result });
  } catch (error) {
    scope.postMessage({
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    });
  }
};
