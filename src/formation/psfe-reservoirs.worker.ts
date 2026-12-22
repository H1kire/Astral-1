import init, {
  allocate_nebular_gas_json,
  create_pebble_accretion_requests_json
} from "./wasm/pkg/psfe_core.js";
import type {
  RustGasReservoirAllocationRequest,
  RustGasReservoirAllocationResult,
  RustPebbleAccretionRequest,
  RustPebbleAccretionStepPlan
} from "./wasm-reservoirs";

type Request =
  | { operation: "allocate-gas"; input: RustGasReservoirAllocationRequest }
  | { operation: "plan-pebbles"; input: RustPebbleAccretionRequest };
type Response =
  | { ok: true; operation: "allocate-gas"; result: RustGasReservoirAllocationResult }
  | { ok: true; operation: "plan-pebbles"; result: RustPebbleAccretionStepPlan }
  | { ok: false; error: string };
const scope = self as unknown as {
  onmessage: ((event: MessageEvent<Request>) => void) | null;
  postMessage(message: Response): void;
};
let wasmReady: Promise<unknown> | undefined;

scope.onmessage = async (event: MessageEvent<Request>) => {
  try {
    wasmReady ??= init();
    await wasmReady;
    const request = event.data;
    if (request.operation === "allocate-gas") {
      const result = JSON.parse(allocate_nebular_gas_json(JSON.stringify(request.input))) as RustGasReservoirAllocationResult;
      scope.postMessage({ ok: true, operation: request.operation, result });
      return;
    }
    const result = JSON.parse(create_pebble_accretion_requests_json(JSON.stringify(request.input))) as RustPebbleAccretionStepPlan;
    scope.postMessage({ ok: true, operation: request.operation, result });
  } catch (error) {
    scope.postMessage({ ok: false, error: error instanceof Error ? error.message : String(error) });
  }
};
