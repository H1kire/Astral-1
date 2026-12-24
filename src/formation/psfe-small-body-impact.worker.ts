import init, { resolve_small_body_impact_json } from "./wasm/pkg/psfe_core.js";
import type {
  RustSmallBodyImpactRequest,
  RustSmallBodyImpactResult
} from "./wasm-small-body-impact";

type WorkerResponse =
  | { ok: true; result: RustSmallBodyImpactResult }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<RustSmallBodyImpactRequest>) => void) | null;
  postMessage(message: WorkerResponse): void;
};
let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<RustSmallBodyImpactRequest>) => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const json = resolve_small_body_impact_json(JSON.stringify(event.data));
    const result = JSON.parse(json) as RustSmallBodyImpactResult;
    scope.postMessage({ ok: true, result });
  } catch (error) {
    scope.postMessage({
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    });
  }
};
