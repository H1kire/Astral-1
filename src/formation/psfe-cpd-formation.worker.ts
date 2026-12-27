import init, {
  estimate_satellite_system_capacity_json,
  form_circumplanetary_satellite_systems_json
} from "./wasm/pkg/psfe_core.js";
import type {
  RustCircumplanetaryFormationInput,
  RustSatelliteCapacityInput
} from "./wasm-cpd-formation";

type Request =
  | { operation: "cpd-formation"; input: RustCircumplanetaryFormationInput }
  | { operation: "satellite-capacity"; input: RustSatelliteCapacityInput };
type Response = { ok: true; result: unknown } | { ok: false; error: string };
const scope = self as unknown as {
  onmessage: ((event: MessageEvent<Request>) => void) | null;
  postMessage(message: Response): void;
};
let wasmReady: Promise<unknown> | undefined;
scope.onmessage = async event => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const json = JSON.stringify(event.data.input);
    const result = event.data.operation === "cpd-formation"
      ? JSON.parse(form_circumplanetary_satellite_systems_json(json))
      : JSON.parse(estimate_satellite_system_capacity_json(json));
    scope.postMessage({ ok: true, result });
  } catch (error) {
    scope.postMessage({ ok: false, error: error instanceof Error ? error.message : String(error) });
  }
};
