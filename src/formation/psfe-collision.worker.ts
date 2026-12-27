import init, { detect_swept_collision_candidates_json } from "./wasm/pkg/psfe_core.js";
import type { RustSweptCollisionRequest, RustSweptCollisionResult } from "./wasm-impact";

type CollisionWorkerResponse =
  | { ok: true; result: RustSweptCollisionResult }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<RustSweptCollisionRequest>) => void) | null;
  postMessage(message: CollisionWorkerResponse): void;
};
let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<RustSweptCollisionRequest>) => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const json = detect_swept_collision_candidates_json(JSON.stringify(event.data));
    const result = JSON.parse(json) as RustSweptCollisionResult;
    scope.postMessage({ ok: true, result });
  } catch (error) {
    scope.postMessage({
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    });
  }
};
