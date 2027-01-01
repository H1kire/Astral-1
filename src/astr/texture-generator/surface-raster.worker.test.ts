import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("./index", async importOriginal => {
  const actual = await importOriginal<typeof import("./index")>();
  return actual;
});
import "./surface-raster.worker";

type RasterWorkerScopeForTest = {
  onmessage: ((event: MessageEvent<any>) => void) | null;
};

describe("procedural surface raster worker", () => {
  afterEach(() => {
    delete (globalThis as unknown as { onmessage?: unknown }).onmessage;
    vi.unstubAllGlobals();
  });

  it("transfers bounded row chunks and waits for acknowledgement before completing", async () => {
    const postMessage = vi.fn();
    vi.stubGlobal("postMessage", postMessage);
    const scope = globalThis as unknown as RasterWorkerScopeForTest;
    expect(scope.onmessage).toBeTypeOf("function");
    scope.onmessage!({ data: {
      type: "generate", id: 19, body: { id: "earth", massKg: 5.9722e24, radiusM: 6_371_008 },
      resolution: 16, seedNamespace: "earth", startRow: 0, chunkRows: 8
    } } as MessageEvent);
    await vi.waitFor(() => expect(postMessage).toHaveBeenCalledWith(expect.objectContaining({ type: "chunk", id: 19 }), expect.any(Array)));
    const chunk = postMessage.mock.calls.find(([message]) => message.type === "chunk")?.[0];
    expect(chunk.color).toBeInstanceOf(ArrayBuffer);
    expect(chunk.height).toBeInstanceOf(ArrayBuffer);
    expect(chunk.color.byteLength).toBe(16 * 8 * 4);
    expect(chunk.height.byteLength).toBe(16 * 8 * 4);
    expect(postMessage.mock.calls.some(([message]) => message.type === "done")).toBe(false);
    scope.onmessage!({ data: { type: "ack", id: 19 } } as MessageEvent);
    await vi.waitFor(() => expect(postMessage).toHaveBeenCalledWith(expect.objectContaining({ type: "done", id: 19 })));
  });
});