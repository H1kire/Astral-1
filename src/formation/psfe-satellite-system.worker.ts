import init, { run_satellite_system_pipeline_json } from "./wasm/pkg/psfe_core.js";
import type { RustSatelliteSystemPipelineInput, RustSatelliteSystemPipelineResult } from "./wasm-satellite-system";

type Response = { result: RustSatelliteSystemPipelineResult } | { error: string };
const scope = self as unknown as {
  onmessage: ((event: MessageEvent<RustSatelliteSystemPipelineInput>) => void) | null;
  postMessage(message: Response): void;
};
let wasmReady: Promise<unknown> | undefined;
scope.onmessage = async event => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const result = JSON.parse(run_satellite_system_pipeline_json(JSON.stringify(event.data))) as RustSatelliteSystemPipelineResult;
    scope.postMessage({ result });
  } catch (error) {
    scope.postMessage({ error: error instanceof Error ? error.message : String(error) });
  }
};
