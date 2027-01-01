import { afterEach, describe, expect, it, vi } from "vitest";

import { encodeSurfaceKtx2Tiles, rasterizeSurfacePngTiles } from "./surface-ktx2";

function fakeCanvas(width: number, height: number): HTMLCanvasElement {
  return { width, height } as HTMLCanvasElement;
}

function stubEncodingWorker(): { instances: Array<{ messages: unknown[]; terminated: boolean }> } {
  const instances: Array<{ messages: unknown[]; terminated: boolean }> = [];
  class FakeWorker {
    onmessage: ((event: MessageEvent) => void) | null = null;
    onerror: ((event: ErrorEvent) => void) | null = null;
    messages: unknown[] = [];
    terminated = false;
    constructor() { instances.push(this); }
    postMessage(message: { id: number; kind: "color" | "height" }): void {
      this.messages.push(message);
      const data = new Uint8Array(message.kind === "color" ? [1, 2] : [3, 4]).buffer;
      queueMicrotask(() => this.onmessage?.({ data: { id: message.id, kind: message.kind, state: "started" } } as MessageEvent));
      queueMicrotask(() => this.onmessage?.({ data: { id: message.id, kind: message.kind, state: "completed", durationMs: 1, data } } as MessageEvent));
    }
    terminate(): void { this.terminated = true; }
  }
  vi.stubGlobal("Worker", FakeWorker);
  return { instances };
}

describe("separate planetary surface rasterization", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("produces four persistent PNG tiles and releases each temporary tile canvas without creating workers", async () => {
    const canvases: Array<{ width: number; height: number }> = [];
    const drawImage = vi.fn();
    vi.stubGlobal("document", {
      createElement: () => {
        const canvas = {
          width: 0,
          height: 0,
          getContext: () => ({ drawImage }),
          toBlob: (callback: BlobCallback) => callback(new Blob([new Uint8Array([7, 8])], { type: "image/png" }))
        };
        canvases.push(canvas);
        return canvas;
      }
    });
    vi.stubGlobal("Worker", class { constructor() { throw new Error("Rasterization must not start Basis workers."); } });

    const tiles = await rasterizeSurfacePngTiles(fakeCanvas(8192, 4096), fakeCanvas(8192, 4096));
    expect(tiles).toHaveLength(4);
    expect(tiles.map(tile => [tile.x, tile.y, tile.width, tile.height])).toEqual([
      [0, 0, 4096, 2048], [4096, 0, 4096, 2048],
      [0, 2048, 4096, 2048], [4096, 2048, 4096, 2048]
    ]);
    expect(Array.from(tiles[0].colorPng)).toEqual([7, 8]);
    expect(Array.from(tiles[0].heightPng)).toEqual([7, 8]);
    expect(canvases).toHaveLength(8);
    expect(canvases.every(canvas => canvas.width === 0 && canvas.height === 0)).toBe(true);
    expect(drawImage).toHaveBeenCalledTimes(8);
  });
});

describe("Basis Universal surface tile encoding", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("encodes an 8192×4096 surface as four full-resolution KTX2 tile pairs in a worker", async () => {
    const drawImage = vi.fn();
    const createElement = vi.fn(() => ({
      width: 0,
      height: 0,
      getContext: () => ({ drawImage }),
      toBlob: (callback: BlobCallback) => callback(new Blob([new Uint8Array([7, 8, 9])], { type: "image/png" }))
    }));
    const { instances } = stubEncodingWorker();
    vi.stubGlobal("document", { createElement });

    const progress = vi.fn();
    const tiles = await encodeSurfaceKtx2Tiles(fakeCanvas(8192, 4096), fakeCanvas(8192, 4096), { onProgress: progress });

    expect(tiles).toHaveLength(4);
    expect(tiles.map(tile => [tile.x, tile.y, tile.width, tile.height])).toEqual([
      [0, 0, 4096, 2048],
      [4096, 0, 4096, 2048],
      [0, 2048, 4096, 2048],
      [4096, 2048, 4096, 2048]
    ]);
    expect(tiles.reduce((sum, tile) => sum + tile.width * tile.height, 0)).toBe(8192 * 4096);
    expect(instances).toHaveLength(2);
    expect(instances.every(worker => worker.messages.length === 4 && worker.terminated)).toBe(true);
    expect(progress.mock.calls).toEqual([[1, 4], [2, 4], [3, 4], [4, 4]]);
    expect(drawImage).toHaveBeenCalledTimes(8);
    expect(tiles[0].color).toEqual(new Uint8Array([1, 2]));
    expect(tiles[0].heightMap).toEqual(new Uint8Array([3, 4]));
  });

  it("splits a 2048×1024 surface into four adaptive tiles", async () => {
    stubEncodingWorker();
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

  it("clears the first tile canvas when creating its paired height canvas fails", async () => {
    const { instances } = stubEncodingWorker();
    const canvases: Array<{ width: number; height: number }> = [];
    let created = 0;
    vi.stubGlobal("document", {
      createElement: () => {
        const index = created++;
        const canvas = {
          width: 0,
          height: 0,
          getContext: () => index === 1 ? null : { drawImage: vi.fn() },
          toBlob: (callback: BlobCallback) => callback(new Blob([new Uint8Array([1])]))
        };
        canvases.push(canvas);
        return canvas;
      }
    });

    await expect(encodeSurfaceKtx2Tiles(fakeCanvas(2048, 1024), fakeCanvas(2048, 1024)))
      .rejects.toThrow(/2D context is unavailable/);
    expect(canvases).toHaveLength(2);
    expect(canvases[0]).toMatchObject({ width: 0, height: 0 });
    expect(canvases[1]).toMatchObject({ width: 0, height: 0 });
    expect(instances).toHaveLength(0);
  });

  it("terminates the encoder worker when generation is canceled during Basis encoding", async () => {
    const controller = new AbortController();
    const instances: Array<{ terminated: boolean }> = [];
    class AbortingWorker {
      onmessage: ((event: MessageEvent) => void) | null = null;
      onerror: ((event: ErrorEvent) => void) | null = null;
      terminated = false;
      constructor() { instances.push(this); }
      postMessage(): void { controller.abort(); }
      terminate(): void { this.terminated = true; }
    }
    vi.stubGlobal("Worker", AbortingWorker);
    vi.stubGlobal("document", {
      createElement: () => ({
        width: 0,
        height: 0,
        getContext: () => ({ drawImage: vi.fn() }),
        toBlob: (callback: BlobCallback) => callback(new Blob([new Uint8Array([1])]))
      })
    });

    await expect(encodeSurfaceKtx2Tiles(
      fakeCanvas(2048, 1024),
      fakeCanvas(2048, 1024),
      { signal: controller.signal }
    )).rejects.toMatchObject({ name: "AbortError" });
    expect(instances).toHaveLength(2);
    expect(instances.every(worker => worker.terminated)).toBe(true);
  });

  it("rejects and terminates when the Basis worker crashes", async () => {
    const instances: Array<{ terminated: boolean }> = [];
    class FailingWorker {
      onmessage: ((event: MessageEvent) => void) | null = null;
      onerror: ((event: ErrorEvent) => void) | null = null;
      terminated = false;
      constructor() { instances.push(this); }
      postMessage(): void {
        queueMicrotask(() => this.onerror?.({ message: "simulated worker crash" } as ErrorEvent));
      }
      terminate(): void { this.terminated = true; }
    }
    vi.stubGlobal("Worker", FailingWorker);
    vi.stubGlobal("document", {
      createElement: () => ({
        width: 0,
        height: 0,
        getContext: () => ({ drawImage: vi.fn() }),
        toBlob: (callback: BlobCallback) => callback(new Blob([new Uint8Array([1])]))
      })
    });

    await expect(encodeSurfaceKtx2Tiles(fakeCanvas(2048, 1024), fakeCanvas(2048, 1024)))
      .rejects.toThrow(/worker crashed: simulated worker crash/);
    expect(instances).toHaveLength(2);
    expect(instances.every(worker => worker.terminated)).toBe(true);
  });

  it("fails a stalled Basis worker and terminates both workers", async () => {
    const instances: Array<{ terminated: boolean }> = [];
    class StalledWorker {
      onmessage: ((event: MessageEvent) => void) | null = null;
      onerror: ((event: ErrorEvent) => void) | null = null;
      terminated = false;
      constructor() { instances.push(this); }
      postMessage(): void { /* Simulate a worker that never responds. */ }
      terminate(): void { this.terminated = true; }
    }
    vi.stubGlobal("Worker", StalledWorker);
    vi.stubGlobal("document", {
      createElement: () => ({
        width: 0,
        height: 0,
        getContext: () => ({ drawImage: vi.fn() }),
        toBlob: (callback: BlobCallback) => callback(new Blob([new Uint8Array([1])]))
      })
    });

    await expect(encodeSurfaceKtx2Tiles(
      fakeCanvas(2048, 1024),
      fakeCanvas(2048, 1024),
      { workerTimeoutMs: 5 }
    )).rejects.toThrow(/timed out after 0 seconds/);
    expect(instances).toHaveLength(2);
    expect(instances.every(worker => worker.terminated)).toBe(true);
  });

  it("refuses to encode on the render thread when workers are unavailable", async () => {
    vi.stubGlobal("Worker", undefined);
    await expect(encodeSurfaceKtx2Tiles(fakeCanvas(2048, 1024), fakeCanvas(2048, 1024)))
      .rejects.toThrow(/requires Web Worker support/);
  });

  it("rejects mismatched color and height source dimensions", async () => {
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
