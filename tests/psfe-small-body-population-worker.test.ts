import { afterEach, describe, expect, it, vi } from "vitest";
import {
  evolveRustSmallBodyPopulationInWorker,
  type RustSmallBodyPopulationEvolutionRequest,
  type RustSmallBodyPopulationEvolutionResult
} from "../src/formation/wasm-small-body-population-evolution";

class MockWorker {
  static instances: MockWorker[] = [];
  onmessage: ((event: MessageEvent) => void) | null = null;
  onerror: ((event: ErrorEvent) => void) | null = null;
  terminated = false;
  posted: unknown;

  constructor(_url: URL, _options?: WorkerOptions) {
    MockWorker.instances.push(this);
  }

  postMessage(message: unknown): void {
    this.posted = message;
  }

  terminate(): void {
    this.terminated = true;
  }

  respond(data: unknown): void {
    this.onmessage?.({ data } as MessageEvent);
  }
}

const request: RustSmallBodyPopulationEvolutionRequest = {
  collisionInput: {
    timeStepSeconds: 1000,
    populationBins: [{
      id: "small",
      expectedObjectCount: 1000,
      totalMassKg: 1e12,
      bulkDensityKgM3: 2500
    }],
    pairKernels: []
  },
  strengthLaw: {
    strengthRegimeJPerKg: 1e4,
    gravityRegimeJPerKg: 1e3,
    transitionRadiusM: 100,
    strengthExponent: -0.3,
    gravityExponent: 1.2
  },
  minimumFragmentRadiusM: 0.01,
  fragmentSizeExponent: 3.5,
  fragmentSizeBinCount: 12
};

afterEach(() => {
  vi.unstubAllGlobals();
  MockWorker.instances = [];
});

describe("small-body population evolution Worker boundary", () => {
  it("sends the typed request and resolves the Rust result", async () => {
    vi.stubGlobal("Worker", MockWorker);
    const promise = evolveRustSmallBodyPopulationInWorker(request);
    const worker = MockWorker.instances[0];
    expect(worker.posted).toEqual(request);

    const result: RustSmallBodyPopulationEvolutionResult = {
      timeStepSeconds: 1000,
      initialPopulationMassKg: 1e12,
      survivingPopulationMassKg: 1e12,
      collisionProductMassKg: 0,
      finalPopulationMassKg: 1e12,
      massConservationErrorKg: 0,
      expectedCollisionCount: 0,
      survivingPopulationBins: [{
        id: "small",
        expectedObjectCount: 1000,
        totalMassKg: 1e12,
        bulkDensityKgM3: 2500
      }],
      collisionProducts: [],
      caveats: []
    };
    worker.respond({ ok: true, result });

    await expect(promise).resolves.toEqual(result);
    expect(worker.terminated).toBe(true);
  });

  it("rejects Rust errors and terminates the worker", async () => {
    vi.stubGlobal("Worker", MockWorker);
    const promise = evolveRustSmallBodyPopulationInWorker(request);
    const worker = MockWorker.instances[0];
    worker.respond({ ok: false, error: "invalid collision input" });

    await expect(promise).rejects.toThrow("invalid collision input");
    expect(worker.terminated).toBe(true);
  });

  it("rejects cleanly when Web Workers are unavailable", async () => {
    vi.stubGlobal("Worker", undefined);
    await expect(evolveRustSmallBodyPopulationInWorker(request))
      .rejects.toThrow("Web Workers are unavailable");
  });
});
