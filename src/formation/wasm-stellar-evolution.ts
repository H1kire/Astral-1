/** Typed browser adapter for the Rust stellar endpoint-evolution stage. */
export type RustStellarEndpointState =
  | "main-sequence" | "subgiant" | "giant" | "supergiant"
  | "white-dwarf" | "neutron-star" | "black-hole" | "compact-remnant-excluded";
export type RustStellarMassLossRegime = "none" | "adiabatic" | "impulsive";
export type RustStellarRemnant = "none" | "white-dwarf" | "neutron-star" | "black-hole" | "excluded-compact-remnant";

export interface RustStellarEvolutionInput {
  id: string;
  initialMassKg: number;
  initialAgeSeconds: number;
  endpointAgeSeconds: number;
  metallicitySolar?: number;
}
export interface RustStellarEvolutionSnapshot {
  id: string;
  initialMassKg: number;
  finalMassKg: number;
  initialRadiusM: number;
  finalRadiusM: number;
  initialLuminosityW: number;
  finalLuminosityW: number;
  initialEffectiveTemperatureK: number;
  finalEffectiveTemperatureK: number;
  initialAgeSeconds: number;
  finalAgeSeconds: number;
  metallicitySolar: number;
  mainSequenceLifetimeSeconds: number;
  timeSinceMainSequenceSeconds: number;
  massLostKg: number;
  massLossRegime: RustStellarMassLossRegime;
  initialState: "main-sequence";
  finalState: RustStellarEndpointState;
  remnant: RustStellarRemnant;
  adiabaticOrbitExpansionFactor: number | null;
  caveats: string[];
}

type WorkerResponse =
  | { ok: true; result: RustStellarEvolutionSnapshot }
  | { ok: false; error: string };

/** Execute the ported TS-compatible stellar prescription in a dedicated WASM worker. */
export function evolveStarEndpointInRustWorker(
  input: RustStellarEvolutionInput
): Promise<RustStellarEvolutionSnapshot> {
  if (typeof Worker === "undefined") {
    return Promise.reject(new Error("Web Workers are unavailable in this environment."));
  }
  const worker = new Worker(new URL("./psfe-stellar-evolution.worker.ts", import.meta.url), { type: "module" });
  return new Promise((resolve, reject) => {
    let settled = false;
    const finish = (callback: () => void): void => {
      if (settled) return;
      settled = true;
      worker.terminate();
      callback();
    };
    worker.onmessage = (event: MessageEvent<WorkerResponse>) => {
      const response = event.data;
      if (response.ok) finish(() => resolve(response.result));
      else finish(() => reject(new Error(response.error)));
    };
    worker.onerror = event => {
      finish(() => reject(new Error(event.message || "PSFE stellar-evolution worker failed.")));
    };
    worker.postMessage(input);
  });
}
