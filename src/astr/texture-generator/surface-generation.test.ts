import { afterEach, describe, expect, it, vi } from "vitest";
import { generateKtx2PlanetSurface } from "./index";

describe("high-resolution surface generation cleanup", () => {
  afterEach(() => vi.unstubAllGlobals());

  it("releases both full-resolution canvas backing stores when rasterization is canceled", async () => {
    const canvases: Array<{
      width: number;
      height: number;
      getContext: () => {
        createImageData: (width: number, height: number) => { data: Uint8ClampedArray };
        putImageData: () => void;
        drawImage: () => void;
      };
    }> = [];
    vi.stubGlobal("document", {
      createElement: () => {
        const canvas = {
          width: 0,
          height: 0,
          getContext: () => ({
            createImageData: (width: number, height: number) => ({
              data: new Uint8ClampedArray(width * height * 4)
            }),
            putImageData: vi.fn(),
            drawImage: vi.fn()
          })
        };
        canvases.push(canvas);
        return canvas;
      }
    });

    const controller = new AbortController();
    await expect(generateKtx2PlanetSurface(
      { id: "earth", massKg: 5.9722e24, radiusM: 6_371_008 } as never,
      128,
      controller.signal,
      progress => {
        if (progress.phase === "rasterize" && progress.completed === 32) controller.abort();
      }
    )).rejects.toMatchObject({ name: "AbortError" });

    expect(canvases).toHaveLength(2);
    for (const canvas of canvases) {
      expect(canvas.width).toBe(0);
      expect(canvas.height).toBe(0);
    }
  });
});
