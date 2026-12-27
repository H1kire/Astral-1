import init, { continue_post_impact_nbody_json } from "./wasm/pkg/psfe_core.js";
import type {
  RustPostImpactContinuationRequest,
  RustPostImpactContinuationResult
} from "./wasm-impact";

type WorkerResponse =
  | { ok: true; result: RustPostImpactContinuationResult }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<RustPostImpactContinuationRequest>) => void) | null;
  postMessage(message: WorkerResponse): void;
};
let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<RustPostImpactContinuationRequest>) => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const json = continue_post_impact_nbody_json(JSON.stringify(event.data));
    const result = JSON.parse(json) as RustPostImpactContinuationResult;
    scope.postMessage({ ok: true, result });
  } catch (error) {
    scope.postMessage({
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    });
  }
};
