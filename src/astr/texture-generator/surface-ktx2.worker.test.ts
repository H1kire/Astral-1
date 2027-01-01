import { afterEach, describe, expect, it, vi } from "vitest";

const encoderState = vi.hoisted(() => ({ encode: vi.fn() }));
vi.mock("ktx2-encoder", () => ({ encodeToKTX2: encoderState.encode }));

import "./surface-ktx2.worker";

type WorkerScopeForTest = {
  onmessage: ((event: MessageEvent<{
    id: number;
    kind: "color" | "height";
    png: ArrayBuffer;
  }>) => Promise<void>) | null;
};

describe("Basis KTX2 worker color and orientation contract", () => {
  afterEach(() => {
    delete (globalThis as unknown as { onmessage?: unknown }).onmessage;
    vi.unstubAllGlobals();
    encoderState.encode.mockReset();
  });

  it("encodes color and height independently with the correct KTX2 metadata", async () => {
    encoderState.encode
      .mockImplementationOnce(async () => new Uint8Array([1, 2, 3]))
      .mockImplementationOnce(async () => new Uint8Array([4, 5, 6]));
    const postMessage = vi.fn();
    vi.stubGlobal("postMessage", postMessage);

    const scope = globalThis as unknown as WorkerScopeForTest;
    expect(scope.onmessage).toBeTypeOf("function");
    await scope.onmessage!({
      data: { id: 42, kind: "color", png: new Uint8Array([7]).buffer }
    } as MessageEvent);
    await scope.onmessage!({
      data: { id: 43, kind: "height", png: new Uint8Array([8]).buffer }
    } as MessageEvent);

    expect(encoderState.encode).toHaveBeenNthCalledWith(
      1,
      expect.any(Uint8Array),
      expect.objectContaining({
        isUASTC: false,
        isYFlip: true,
        isPerceptual: false,
        isSetKTX2SRGBTransferFunc: false,
        generateMipmap: true
      })
    );
    expect(encoderState.encode).toHaveBeenNthCalledWith(
      2,
      expect.any(Uint8Array),
      expect.objectContaining({
        isUASTC: true,
        isYFlip: true,
        isPerceptual: false,
        isSetKTX2SRGBTransferFunc: false,
        isNormalMap: false,
        generateMipmap: true
      })
    );
    expect(postMessage).toHaveBeenCalledTimes(4);
    const completed = postMessage.mock.calls.filter(([message]) => message.state === "completed");
    expect(completed[0][0]).toMatchObject({ id: 42, kind: "color", state: "completed" });
    expect(completed[1][0]).toMatchObject({ id: 43, kind: "height", state: "completed" });
    expect(completed[0][0].data).toBeInstanceOf(ArrayBuffer);
    expect(completed[1][0].data).toBeInstanceOf(ArrayBuffer);
    expect(completed[0][1]).toHaveLength(1);
    expect(completed[1][1]).toHaveLength(1);
  });
});
