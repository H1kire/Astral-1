import { describe, expect, it } from "vitest";
import * as THREE from "three";
import { CompressedSurfaceCache } from "./surface-cache";

function fakeCanvasTexture(bytes: number): THREE.Texture {
  const image = {
    toBlob(callback: BlobCallback, type?: string) {
      callback(new Blob([new Uint8Array(bytes)], { type: type ?? "image/png" }));
    }
  };
  return { image } as unknown as THREE.Texture;
}

describe("compressed planetary surface cache", () => {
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

  it("rejects a single surface larger than the complete cache budget", async () => {
    const cache = new CompressedSurfaceCache(7);
    const stored = await cache.store("earth", fakeCanvasTexture(4), fakeCanvasTexture(4));

    expect(stored).toBe(false);
    expect(cache.has("earth")).toBe(false);
    expect(cache.count).toBe(0);
    expect(cache.sizeBytes).toBe(0);
  });
});
