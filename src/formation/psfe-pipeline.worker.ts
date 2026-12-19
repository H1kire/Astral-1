import init, { run_formation_pipeline_json } from "./wasm/pkg/psfe_core.js";
import type { RustFormationRequest, RustFormationResultEnvelope } from "./wasm-pipeline";

type PipelineWorkerResponse =
  | { ok: true; result: RustFormationResultEnvelope }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<RustFormationRequest>) => void) | null;
  postMessage(message: PipelineWorkerResponse): void;
};
let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<RustFormationRequest>) => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const json = run_formation_pipeline_json(JSON.stringify(event.data));
    const result = JSON.parse(json) as RustFormationResultEnvelope;
    const response: PipelineWorkerResponse = { ok: true, result };
    scope.postMessage(response);
  } catch (error) {
    const response: PipelineWorkerResponse = {
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    };
    scope.postMessage(response);
  }
};
