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

  it("rejects a single surface larger than the complete cache budget", async () => {
    const cache = new CompressedSurfaceCache(7);
    const stored = await cache.store("earth", fakeCanvasTexture(4), fakeCanvasTexture(4));

    expect(stored).toBe(false);
    expect(cache.has("earth")).toBe(false);
    expect(cache.count).toBe(0);
    expect(cache.sizeBytes).toBe(0);
  });
});
