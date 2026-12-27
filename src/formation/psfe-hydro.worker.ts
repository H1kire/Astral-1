import init, { run_polar_hydrodynamics_json } from "./wasm/pkg/psfe_core.js";
import type { RustPolarHydroConfig, RustPolarHydroInitial, RustPolarHydroSnapshot } from "./wasm-hydrodynamics";

interface HydroWorkerRequest {
  config: RustPolarHydroConfig;
  initial: RustPolarHydroInitial;
  durationSeconds: number;
}
type HydroWorkerResponse =
  | { ok: true; result: RustPolarHydroSnapshot }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<HydroWorkerRequest>) => void) | null;
  postMessage(message: HydroWorkerResponse): void;
};
let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<HydroWorkerRequest>) => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const request = event.data;
    const json = run_polar_hydrodynamics_json(
      JSON.stringify(request.config),
      JSON.stringify(request.initial),
      request.durationSeconds
    );
    const result = JSON.parse(json) as RustPolarHydroSnapshot;
    const response: HydroWorkerResponse = { ok: true, result };
    scope.postMessage(response);
  } catch (error) {
    const response: HydroWorkerResponse = {
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    };
    scope.postMessage(response);
  }
};
