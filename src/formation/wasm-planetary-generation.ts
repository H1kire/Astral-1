import { run_planetary_generation_pipeline_json } from "./wasm/pkg/psfe_core.js";

/** JSON-compatible input for the unified, generation-time planetary pipeline. */
export interface RustPlanetaryGenerationPipelineInput {
  structure: Record<string, unknown>;
  volatileGeology?: Record<string, unknown> | null;
  atmosphereClouds?: Record<string, unknown> | null;
  atmosphereRadiative?: Record<string, unknown> | null;
  thermalColumn?: Record<string, unknown> | null;
}

/** Run the complete Rust pipeline and return its immutable game-ready passport. */
export function runRustPlanetaryGenerationPipeline(
  input: RustPlanetaryGenerationPipelineInput
): unknown {
  return JSON.parse(run_planetary_generation_pipeline_json(JSON.stringify(input)));
}
