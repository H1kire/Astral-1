import { encodeToKTX2 } from "ktx2-encoder";
import { getSurfaceTileRects, type SurfaceTileRect } from "./surface-tiles";

export interface EncodedSurfaceKtx2Tile extends SurfaceTileRect {
  color: Uint8Array;
  heightMap: Uint8Array;
}

export interface SurfaceKtx2Options {
  tileWidth?: number;
  tileHeight?: number;
  /** Keep a safety margin below Basis Universal's per-image WASM limit. */
  maxTilePixels?: number;
}

function canvasToPngBytes(canvas: HTMLCanvasElement): Promise<Uint8Array> {
  return new Promise((resolve, reject) => {
    canvas.toBlob(async blob => {
      if (!blob) {
        reject(new Error("Could not encode a surface tile as PNG before KTX2 compression."));
        return;
      }
      try {
        resolve(new Uint8Array(await blob.arrayBuffer()));
      } catch (error) {
        reject(error);
      }
    }, "image/png");
  });
}

function makeTileCanvas(source: HTMLCanvasElement, rect: SurfaceTileRect): HTMLCanvasElement {
  const tile = document.createElement("canvas");
  tile.width = rect.width;
  tile.height = rect.height;
  const context = tile.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("Canvas 2D context is unavailable while preparing KTX2 tile.");
  context.drawImage(source, rect.x, rect.y, rect.width, rect.height, 0, 0, rect.width, rect.height);
  return tile;
}

let nextWorkerRequestId = 0;

async function encodePairOnMainThread(colorPng: Uint8Array, heightPng: Uint8Array): Promise<{ color: Uint8Array; heightMap: Uint8Array }> {
  const color = await encodeToKTX2(colorPng, {
    isUASTC: false,
    qualityLevel: 128,
    isKTX2File: true,
    generateMipmap: true
  });
  const heightMap = await encodeToKTX2(heightPng, {
    isUASTC: true,
    isKTX2File: true,
    generateMipmap: true,
    isNormalMap: false
  });
  return { color, heightMap };
}

/** Reuse one worker for the whole surface so Basis/WASM initialization happens only once. */
async function encodePairOffThread(
  worker: Worker,
  colorPng: Uint8Array,
  heightPng: Uint8Array
): Promise<{ color: Uint8Array; heightMap: Uint8Array }> {
  const id = ++nextWorkerRequestId;
  const colorBuffer = colorPng.buffer.slice(colorPng.byteOffset, colorPng.byteOffset + colorPng.byteLength) as ArrayBuffer;
  const heightBuffer = heightPng.buffer.slice(heightPng.byteOffset, heightPng.byteOffset + heightPng.byteLength) as ArrayBuffer;
  return new Promise((resolve, reject) => {
    worker.onmessage = (event: MessageEvent<{ id: number; color?: ArrayBuffer; heightMap?: ArrayBuffer; error?: string }>) => {
      const result = event.data;
      if (result.id !== id) return;
      if (result.error) {
        reject(new Error(`Basis KTX2 worker failed: ${result.error}`));
        return;
      }
      if (!result.color || !result.heightMap) {
        reject(new Error("Basis KTX2 worker returned an incomplete texture pair."));
        return;
      }
      resolve({ color: new Uint8Array(result.color), heightMap: new Uint8Array(result.heightMap) });
    };
    worker.onerror = event => reject(new Error(`Basis KTX2 worker crashed: ${event.message || "unknown worker error"}`));
    worker.postMessage({ id, colorPng: colorBuffer, heightPng: heightBuffer }, [colorBuffer, heightBuffer]);
  });
}

/**
 * Encodes an equirectangular surface as independent Basis Universal KTX2 tiles.
 * PNG preparation remains asynchronous on the browser; CPU-heavy Basis encoding
 * runs in a dedicated worker so it cannot monopolize the render thread.
 */
export async function encodeSurfaceKtx2Tiles(
  colorCanvas: HTMLCanvasElement,
  heightCanvas: HTMLCanvasElement,
  options: SurfaceKtx2Options = {}
): Promise<EncodedSurfaceKtx2Tile[]> {
  if (colorCanvas.width !== heightCanvas.width || colorCanvas.height !== heightCanvas.height) {
    throw new RangeError("Color and height surfaces must have identical dimensions.");
  }

  const tileWidth = options.tileWidth ?? Math.min(4096, Math.max(1, Math.floor(colorCanvas.width / 2)));
  const tileHeight = options.tileHeight ?? Math.min(2048, Math.max(1, Math.floor(colorCanvas.height / 2)));
  const maxTilePixels = options.maxTilePixels ?? 12 * 1024 * 1024;
  if (!Number.isSafeInteger(maxTilePixels) || maxTilePixels <= 0) {
    throw new RangeError("KTX2 maxTilePixels must be a positive safe integer.");
  }

  const rects = getSurfaceTileRects(colorCanvas.width, colorCanvas.height, tileWidth, tileHeight);
  if (tileWidth * tileHeight > maxTilePixels) {
    throw new RangeError(
      `KTX2 tile ${tileWidth}×${tileHeight} exceeds the safe ${maxTilePixels.toLocaleString()} pixel limit.`
    );
  }

  const encoded: EncodedSurfaceKtx2Tile[] = [];
  const worker = typeof Worker !== "undefined"
    ? new Worker(new URL("./surface-ktx2.worker.ts", import.meta.url), { type: "module" })
    : null;
  try {
    for (const rect of rects) {
    const colorTile = makeTileCanvas(colorCanvas, rect);
    const heightTile = makeTileCanvas(heightCanvas, rect);
    try {
      const colorPng = await canvasToPngBytes(colorTile);
      const heightPng = await canvasToPngBytes(heightTile);
      const pair = worker
        ? await encodePairOffThread(worker, colorPng, heightPng)
        : await encodePairOnMainThread(colorPng, heightPng);
      encoded.push({ ...rect, ...pair });
    } finally {
      colorTile.width = 0;
      colorTile.height = 0;
      heightTile.width = 0;
      heightTile.height = 0;
    }
  }
  } finally {
    worker?.terminate();
  }
  return encoded;
}
