import init, {
  accrete_circumplanetary_disk_json,
  evolve_circumplanetary_disk_json,
  form_satellites_from_circumplanetary_disk_json
} from "./wasm/pkg/psfe_core.js";
import type {
  RustCircumplanetaryAccretionInput,
  RustCircumplanetaryDiskEvolutionInput,
  RustSatelliteDiskInput
} from "./wasm-satellite-formation";

type Request =
  | { operation: "cpd-accretion"; input: RustCircumplanetaryAccretionInput }
  | { operation: "cpd-evolution"; input: RustCircumplanetaryDiskEvolutionInput }
  | { operation: "satellite-formation"; input: RustSatelliteDiskInput };
type Response = { ok: true; response: { operation: Request["operation"]; result: unknown } } | { ok: false; error: string };
const scope = self as unknown as {
  onmessage: ((event: MessageEvent<Request>) => void) | null;
  postMessage(message: Response): void;
};
let wasmReady: Promise<unknown> | undefined;
scope.onmessage = async event => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const { operation, input } = event.data;
    const json = JSON.stringify(input);
    const result = operation === "cpd-accretion"
      ? JSON.parse(accrete_circumplanetary_disk_json(json))
      : operation === "cpd-evolution"
        ? JSON.parse(evolve_circumplanetary_disk_json(json))
        : JSON.parse(form_satellites_from_circumplanetary_disk_json(json));
    scope.postMessage({ ok: true, response: { operation, result } });
  } catch (error) {
    scope.postMessage({ ok: false, error: error instanceof Error ? error.message : String(error) });
  }
};
