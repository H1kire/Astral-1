import { afterEach, describe, expect, it, vi } from "vitest";
import type { Texture } from "three";
import { CompressedSurfaceCache, validateKtx2SurfaceTiles } from "./surface-cache";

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
    const cache = new CompressedSurfaceCache(32);
    const surface = (base: number) => [0, 1, 2, 3].map(index => ({
      x: (index % 2) * 4, y: Math.floor(index / 2) * 4,
      width: 4, height: 4, column: index % 2, row: Math.floor(index / 2),
      color: new Uint8Array([base + index, base + index + 1]),
      heightMap: new Uint8Array([base + index + 2, base + index + 3])
    }));

    expect(cache.storeKtx2("earth", surface(1))).toBe(true);
    expect(cache.storeKtx2("mars", surface(11))).toBe(true);
    cache.touch("earth");
    expect(cache.storeKtx2("venus", surface(21))).toBe(true);

    expect(cache.has("earth")).toBe(true);
    expect(cache.has("mars")).toBe(false);
    expect(cache.has("venus")).toBe(true);
    expect(cache.sizeBytes).toBe(32);

    const restored = await cache.restoreKtx2("earth");
    expect(restored).toHaveLength(4);
    expect(Array.from(restored![0].color)).toEqual([1, 2]);
    expect(Array.from(restored![0].heightMap)).toEqual([3, 4]);
  });

  it("cancels KTX2 restore between tile payload reads", async () => {
    const cache = new CompressedSurfaceCache(64);
    const tiles = [0, 1, 2, 3].map(index => ({
      x: (index % 2) * 4, y: Math.floor(index / 2) * 4,
      width: 4, height: 4, column: index % 2, row: Math.floor(index / 2),
      color: new Uint8Array([index + 1, index + 2]),
      heightMap: new Uint8Array([index + 3, index + 4])
    }));
    expect(cache.storeKtx2("earth", tiles)).toBe(true);

    const controller = new AbortController();
    const originalArrayBuffer = Blob.prototype.arrayBuffer;
    const read = vi.spyOn(Blob.prototype, "arrayBuffer").mockImplementation(async function (this: Blob) {
      const buffer = await originalArrayBuffer.call(this);
      controller.abort();
      return buffer;
    });

    await expect(cache.restoreKtx2("earth", controller.signal)).rejects.toMatchObject({ name: "AbortError" });
    expect(read).toHaveBeenCalledTimes(1);
    expect(cache.hasKtx2("earth")).toBe(true);
    expect(cache.sizeBytes).toBe(16);
    read.mockRestore();
  });

  it("keeps generation usable when persistent browser storage is unavailable", async () => {
    vi.stubGlobal("indexedDB", undefined);
    const cache = new CompressedSurfaceCache(64);
    const tiles = [0, 1, 2, 3].map(index => ({
      x: (index % 2) * 4, y: Math.floor(index / 2) * 4,
      width: 4, height: 4, column: index % 2, row: Math.floor(index / 2),
      color: new Uint8Array([index + 1]), heightMap: new Uint8Array([index + 5])
    }));
    expect(await cache.isPersistentStorageAvailable()).toBe(false);
    expect(await cache.persistKtx2("earth", tiles)).toBe(false);
    const rasterTiles = [0, 1, 2, 3].map(index => ({
      x: (index % 2) * 4, y: Math.floor(index / 2) * 4, width: 4, height: 4,
      column: index % 2, row: Math.floor(index / 2),
      colorPng: new Uint8Array([index + 1]), heightPng: new Uint8Array([index + 5])
    }));
    expect(await cache.persistRasterized("mars", 2048, rasterTiles)).toBe(false);
    expect(await cache.hasPersistentRasterized("mars")).toBe(false);
    expect(await cache.hasPersistentKtx2("earth")).toBe(false);
    expect(await cache.hasPersistentSurface("earth")).toBe(false);
    expect(cache.storeKtx2("earth", tiles)).toBe(true);
    expect(await cache.restorePersistentKtx2("earth")).toBeNull();
    expect(cache.hasKtx2("earth")).toBe(true);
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
    const surface = (base: number) => [0, 1, 2, 3].map(index => ({
      x: (index % 2) * 4, y: Math.floor(index / 2) * 4,
      width: 4, height: 4, column: index % 2, row: Math.floor(index / 2),
      color: new Uint8Array([base + index]),
      heightMap: new Uint8Array([base + index + 1])
    }));
    expect(cache.storeKtx2("earth", surface(1))).toBe(true);
    expect(cache.sizeBytes).toBe(8);
    expect(cache.storeKtx2("earth", surface(9))).toBe(true);
    expect(cache.sizeBytes).toBe(8);
    expect(cache.count).toBe(1);
  });

});

describe("KTX2 tile layout validation", () => {
  const makeTiles = () => [0, 1, 2, 3].map(index => ({
    x: (index % 2) * 16, y: Math.floor(index / 2) * 8, width: 16, height: 8,
    column: index % 2, row: Math.floor(index / 2),
    color: new Uint8Array([1, 2, 3]), heightMap: new Uint8Array([4, 5, 6])
  }));
  it("accepts a complete row-major 2×2 tile set", () => {
    expect(() => validateKtx2SurfaceTiles(makeTiles())).not.toThrow();
  });
  it("rejects duplicate coordinates before cache allocation", () => {
    const tiles = makeTiles();
    tiles[3] = { ...tiles[2], color: new Uint8Array([7]), heightMap: new Uint8Array([8]) };
    expect(() => validateKtx2SurfaceTiles(tiles)).toThrow(/duplicate/);
    const cache = new CompressedSurfaceCache(128);
    expect(() => cache.storeKtx2("broken", tiles)).toThrow(/duplicate/);
    expect(cache.count).toBe(0);
    expect(cache.sizeBytes).toBe(0);
  });
  it("rejects gaps, inconsistent dimensions and empty payloads", () => {
    const shifted = makeTiles(); shifted[3] = { ...shifted[3], x: 31 };
    expect(() => validateKtx2SurfaceTiles(shifted)).toThrow(/contiguous/);
    const wrongSize = makeTiles(); wrongSize[3] = { ...wrongSize[3], width: 8 };
    expect(() => validateKtx2SurfaceTiles(wrongSize)).toThrow(/matching dimensions/);
    const empty = makeTiles(); empty[0] = { ...empty[0], heightMap: new Uint8Array() };
    expect(() => validateKtx2SurfaceTiles(empty)).toThrow(/non-empty/);
  });
});
