import { afterEach, describe, expect, it, vi } from "vitest";
import type { Texture } from "three";
import { CompressedSurfaceCache } from "./surface-cache";

function fakeCanvasTexture(bytes: number): Texture {
  const image = {
    width: 2,
    height: 2,
    toBlob(callback: BlobCallback, type?: string) {
      callback(new Blob([new Uint8Array(bytes)], { type: type ?? "image/png" }));
    }
  };
  return { image } as unknown as Texture;
}

describe("compressed planetary surface cache", () => {
  afterEach(() => vi.unstubAllGlobals());
  it("keeps the cache within its byte budget by evicting the least-recently-used entry", async () => {
    const cache = new CompressedSurfaceCache(16);
    await cache.store("earth", fakeCanvasTexture(4), fakeCanvasTexture(4));
    await cache.store("mars", fakeCanvasTexture(4), fakeCanvasTexture(4));

    cache.touch("earth");
    await cache.store("venus", fakeCanvasTexture(4), fakeCanvasTexture(4));

    expect(cache.has("earth")).toBe(true);
    expect(cache.has("mars")).toBe(false);
    expect(cache.has("venus")).toBe(true);
    expect(cache.sizeBytes).toBeLessThanOrEqual(16);
  });

  it("accounts for decoded bitmap RAM and releases it with GPU residency", async () => {
    const close = vi.fn();
    vi.stubGlobal("createImageBitmap", vi.fn(async () => ({
      width: 2,
      height: 2,
      close
    } as unknown as ImageBitmap)));
    const cache = new CompressedSurfaceCache(64);
    await cache.store("earth", fakeCanvasTexture(4), fakeCanvasTexture(4));

    const restored = await cache.restore("earth");
    expect(restored).not.toBeNull();
    expect(cache.decodedSizeBytes).toBe(32);

    restored?.color.dispose();
    restored?.height.dispose();
    cache.releaseGpu("earth");
    expect(cache.decodedSizeBytes).toBe(0);
    expect(close).toHaveBeenCalledTimes(2);
  });

  it("cancels legacy WebP restore between bitmap decodes and closes partial resources", async () => {
    const controller = new AbortController();
    const firstBitmap = { width: 2, height: 2, close: vi.fn() } as unknown as ImageBitmap;
    const decode = vi.fn(async () => {
      controller.abort();
      return firstBitmap;
    });
    vi.stubGlobal("createImageBitmap", decode);
    const cache = new CompressedSurfaceCache(64);
    await cache.store("earth", fakeCanvasTexture(4), fakeCanvasTexture(4));

    await expect(cache.restore("earth", controller.signal)).rejects.toMatchObject({ name: "AbortError" });
    expect(decode).toHaveBeenCalledTimes(1);
    expect(firstBitmap.close).toHaveBeenCalledTimes(1);
    // The original canvas backing stores remain tracked; the aborted bitmap was never registered.
    expect(cache.decodedSizeBytes).toBe(32);
  });

  it("stores and restores KTX2 tiles under the shared compressed RAM budget", async () => {
    const cache = new CompressedSurfaceCache(16);
    const tile = (value: number) => ({
      x: 0, y: 0, width: 4, height: 4, column: 0, row: 0,
      color: new Uint8Array([value, value + 1, value + 2, value + 3]),
      heightMap: new Uint8Array([value + 4, value + 5, value + 6, value + 7])
    });

    expect(cache.storeKtx2("earth", [tile(1)])).toBe(true);
    expect(cache.storeKtx2("mars", [tile(11)])).toBe(true);
    cache.touch("earth");
    expect(cache.storeKtx2("venus", [tile(21)])).toBe(true);

    expect(cache.has("earth")).toBe(true);
    expect(cache.has("mars")).toBe(false);
    expect(cache.has("venus")).toBe(true);
    expect(cache.sizeBytes).toBe(16);

    const restored = await cache.restoreKtx2("earth");
    expect(restored).toHaveLength(1);
    expect(Array.from(restored![0].color)).toEqual([1, 2, 3, 4]);
    expect(Array.from(restored![0].heightMap)).toEqual([5, 6, 7, 8]);
  });

  it("rejects a single surface larger than the complete cache budget", async () => {
    const cache = new CompressedSurfaceCache(7);
    const stored = await cache.store("earth", fakeCanvasTexture(4), fakeCanvasTexture(4));

    expect(stored).toBe(false);
    expect(cache.has("earth")).toBe(false);
    expect(cache.count).toBe(0);
    expect(cache.sizeBytes).toBe(0);
  });
});

describe("surface cache lifecycle guards", () => {
  it("rejects invalid memory budgets", () => {
    expect(() => new CompressedSurfaceCache(0)).toThrow(RangeError);
    expect(() => new CompressedSurfaceCache(Number.MAX_SAFE_INTEGER + 1)).toThrow(RangeError);
  });

  it("makes decoded-resource release idempotent", async () => {
    const close = vi.fn();
    vi.stubGlobal("createImageBitmap", vi.fn(async () => ({
      width: 2, height: 2, close
    } as unknown as ImageBitmap)));
    const cache = new CompressedSurfaceCache(64);
    await cache.store("earth", fakeCanvasTexture(4), fakeCanvasTexture(4));
    const restored = await cache.restore("earth");
    restored?.color.dispose();
    restored?.height.dispose();

    cache.releaseGpu("earth");
    cache.releaseGpu("earth");
    expect(close).toHaveBeenCalledTimes(2);
    expect(cache.decodedSizeBytes).toBe(0);
  });

  it("replaces a KTX2 entry without inflating the shared byte counter", () => {
    const cache = new CompressedSurfaceCache(32);
    const tile = (value: number) => ({
      x: 0, y: 0, width: 4, height: 4, column: 0, row: 0,
      color: new Uint8Array([value, value + 1]),
      heightMap: new Uint8Array([value + 2, value + 3])
    });
    expect(cache.storeKtx2("earth", [tile(1)])).toBe(true);
    expect(cache.sizeBytes).toBe(4);
    expect(cache.storeKtx2("earth", [tile(9)])).toBe(true);
    expect(cache.sizeBytes).toBe(4);
    expect(cache.count).toBe(1);
  });
});
