import init, { run_planetary_generation_pipeline_json, run_planetary_giant_generation_pipeline_json } from "./wasm/pkg/psfe_core.js";
import type { RustGiantPlanetGenerationPipelineInput, RustPlanetaryGenerationPipelineInput } from "./wasm-planetary-generation";

type Request =
  | { operation: "generate-planet"; input: RustPlanetaryGenerationPipelineInput }
  | { operation: "generate-giant-planet"; input: RustGiantPlanetGenerationPipelineInput };
type Response =
  | { ok: true; operation: Request["operation"]; result: unknown }
  | { ok: false; error: string };

const scope = self as unknown as {
  onmessage: ((event: MessageEvent<Request>) => void) | null;
  postMessage(message: Response): void;
};

let ready: Promise<unknown> | undefined;
scope.onmessage = async (event) => {
  try {
    ready ??= init();
    await ready;
    const result = JSON.parse(
      event.data.operation === "generate-giant-planet"
        ? run_planetary_giant_generation_pipeline_json(JSON.stringify(event.data.input))
        : run_planetary_generation_pipeline_json(JSON.stringify(event.data.input))
    );
    scope.postMessage({ ok: true, operation: event.data.operation, result });
  } catch (error) {
    scope.postMessage({
      ok: false,
      error: error instanceof Error ? error.message : String(error)
    });
  }
};
