import init, { resolve_collision_impact_closure_json } from "./wasm/pkg/psfe_core.js";
import type {
  RustCollisionImpactClosureRequest,
  RustCollisionImpactClosureResult
} from "./wasm-collision-impact";

type WorkerResponse =
  | { ok: true; result: RustCollisionImpactClosureResult }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<RustCollisionImpactClosureRequest>) => void) | null;
  postMessage(message: WorkerResponse): void;
};
let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<RustCollisionImpactClosureRequest>) => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const json = resolve_collision_impact_closure_json(JSON.stringify(event.data));
    const result = JSON.parse(json) as RustCollisionImpactClosureResult;
    scope.postMessage({ ok: true, result });
  } catch (error) {
    scope.postMessage({
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    });
  }
};
