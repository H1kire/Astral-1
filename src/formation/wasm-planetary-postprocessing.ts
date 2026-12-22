import { post_process_planetary_system_json } from "./wasm/pkg/psfe_core.js";

export type RustPostProcessingComposition = {
  iron: number; silicates: number; waterIce: number; carbonaceous: number;
};
export type RustPostProcessingEmbryo = {
  id: string; massKg: number; semiMajorAxisM: number; eccentricity: number; inclinationRad: number;
  solidComposition: RustPostProcessingComposition;
};
export type RustPlanetaryPostProcessingInput = {
  stellarMassKg: number; stellarLuminosityW: number; stellarAgeAtStartSeconds: number;
  endpointAgeSeconds: number; remainingDiskLifetimeSeconds: number; diskAlphaViscosity: number;
  radialEdgesM: number[]; gasSurfaceDensityKgM2: number[]; temperatureK: number[];
  embryos: RustPostProcessingEmbryo[];
  preAccretedEnvelopeMassKgByBody?: Record<string, number>;
};
export function runRustPlanetaryPostProcessing(input: RustPlanetaryPostProcessingInput): unknown {
  return JSON.parse(post_process_planetary_system_json(JSON.stringify(input)));
}
