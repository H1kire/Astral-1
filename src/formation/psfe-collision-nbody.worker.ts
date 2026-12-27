import init, { integrate_n_body_with_collisions_json } from "./wasm/pkg/psfe_core.js";
import type {
  RustCollisionAwareNBodyRequest,
  RustCollisionAwareNBodyResult
} from "./wasm-impact";

type WorkerResponse =
  | { ok: true; result: RustCollisionAwareNBodyResult }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<RustCollisionAwareNBodyRequest>) => void) | null;
  postMessage(message: WorkerResponse): void;
};
let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<RustCollisionAwareNBodyRequest>) => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const json = integrate_n_body_with_collisions_json(JSON.stringify(event.data));
    const result = JSON.parse(json) as RustCollisionAwareNBodyResult;
    scope.postMessage({ ok: true, result });
  } catch (error) {
    scope.postMessage({
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    });
  }
};
