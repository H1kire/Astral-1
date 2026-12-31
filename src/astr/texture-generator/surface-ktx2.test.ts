import { afterEach, describe, expect, it, vi } from "vitest";

const { encodeMock } = vi.hoisted(() => ({
  encodeMock: vi.fn(async (_bytes: Uint8Array, options: Record<string, unknown>) => {
    return new Uint8Array([options.isUASTC ? 2 : 1]);
  })
}));
vi.mock("ktx2-encoder", () => ({ encodeToKTX2: encodeMock }));

import { encodeSurfaceKtx2Tiles } from "./surface-ktx2";

function fakeCanvas(width: number, height: number): HTMLCanvasElement {
  return { width, height } as HTMLCanvasElement;
}

describe("Basis Universal surface tile encoding", () => {
  afterEach(() => {
    vi.unstubAllGlobals();
    encodeMock.mockClear();
  });

  it("encodes an 8192×4096 surface as four full-resolution KTX2 tile pairs", async () => {
    const drawImage = vi.fn();
    const createElement = vi.fn(() => ({
      width: 0,
      height: 0,
      getContext: () => ({ drawImage }),
      toBlob: (callback: BlobCallback) => callback(new Blob([new Uint8Array([7, 8, 9])], { type: "image/png" }))
    }));
    stubEncodingWorker();\n    vi.stubGlobal("document", { createElement });

    const tiles = await encodeSurfaceKtx2Tiles(fakeCanvas(8192, 4096), fakeCanvas(8192, 4096));

    expect(tiles).toHaveLength(4);
    expect(tiles.map(tile => [tile.x, tile.y, tile.width, tile.height])).toEqual([
      [0, 0, 4096, 2048],
      [4096, 0, 4096, 2048],
      [0, 2048, 4096, 2048],
      [4096, 2048, 4096, 2048]
    ]);
    expect(tiles.reduce((sum, tile) => sum + tile.width * tile.height, 0)).toBe(8192 * 4096);
    expect(encodeMock).toHaveBeenCalledTimes(8);
    expect(encodeMock.mock.calls.every(([, options]) => options.isKTX2File === true)).toBe(true);
    expect(encodeMock.mock.calls[0][1]).toMatchObject({ isUASTC: false, qualityLevel: 128, generateMipmap: true });
    expect(encodeMock.mock.calls[1][1]).toMatchObject({ isUASTC: true, isNormalMap: false, generateMipmap: true });
    expect(drawImage).toHaveBeenCalledTimes(8);
  });

  it("splits a 2048×1024 surface into four adaptive tiles", async () => {
    vi.stubGlobal("document", {
      createElement: () => ({
        width: 0,
        height: 0,
        getContext: () => ({ drawImage: vi.fn() }),
        toBlob: (callback: BlobCallback) => callback(new Blob([new Uint8Array([1])], { type: "image/png" }))
      })
    });

    const tiles = await encodeSurfaceKtx2Tiles(fakeCanvas(2048, 1024), fakeCanvas(2048, 1024));
    expect(tiles).toHaveLength(4);
    expect(tiles.map(tile => [tile.width, tile.height])).toEqual([
      [1024, 512], [1024, 512], [1024, 512], [1024, 512]
    ]);
    expect(tiles.reduce((sum, tile) => sum + tile.width * tile.height, 0)).toBe(2048 * 1024);
  });

  it("refuses to fall back to main-thread encoding when workers are unavailable", async () => {\n    vi.stubGlobal("Worker", undefined);\n    await expect(encodeSurfaceKtx2Tiles(fakeCanvas(2048, 1024), fakeCanvas(2048, 1024)))\n      .rejects.toThrow(/requires Web Worker support/);\n    expect(encodeMock).not.toHaveBeenCalled();\n  });\n\n  it("rejects mismatched color and height source dimensions", async () => {
    await expect(encodeSurfaceKtx2Tiles(fakeCanvas(8192, 4096), fakeCanvas(4096, 2048)))
      .rejects.toThrow(/identical dimensions/);
  });

  it("rejects a tile larger than the configured safe encoder limit", async () => {
    await expect(encodeSurfaceKtx2Tiles(
      fakeCanvas(8192, 4096),
      fakeCanvas(8192, 4096),
      { tileWidth: 8192, tileHeight: 4096, maxTilePixels: 12 * 1024 * 1024 }
    )).rejects.toThrow(/exceeds the safe/);
  });
});
