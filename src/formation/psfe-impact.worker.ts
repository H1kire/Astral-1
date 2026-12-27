import init, { simulate_giant_impact_json } from "./wasm/pkg/psfe_core.js";
import type { RustGiantImpactRequest, RustGiantImpactResult } from "./wasm-impact";

type ImpactWorkerResponse =
  | { ok: true; result: RustGiantImpactResult }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<RustGiantImpactRequest>) => void) | null;
  postMessage(message: ImpactWorkerResponse): void;
};
let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<RustGiantImpactRequest>) => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const json = simulate_giant_impact_json(JSON.stringify(event.data));
    const result = JSON.parse(json) as RustGiantImpactResult;
    scope.postMessage({ ok: true, result });
  } catch (error) {
    scope.postMessage({
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    });
  }
};
