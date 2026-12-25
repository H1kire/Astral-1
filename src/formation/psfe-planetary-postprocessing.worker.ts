import init, { post_process_planetary_system_json } from "./wasm/pkg/psfe_core.js";
import type { RustPlanetaryPostProcessingInput } from "./wasm-planetary-postprocessing";

type Request = { operation: "planetary-postprocessing"; input: RustPlanetaryPostProcessingInput };
type Response = { ok: true; operation: Request["operation"]; result: unknown } | { ok: false; error: string };
const scope = self as unknown as {
  onmessage: ((event: MessageEvent<Request>) => void) | null;
  postMessage(message: Response): void;
};
let ready: Promise<unknown> | undefined;
scope.onmessage = async (event) => {
  try {
    ready ??= init();
    await ready;
    const result = JSON.parse(post_process_planetary_system_json(JSON.stringify(event.data.input)));
    scope.postMessage({ ok: true, operation: event.data.operation, result });
  } catch (error) {
    scope.postMessage({ ok: false, error: error instanceof Error ? error.message : String(error) });
  }
};
