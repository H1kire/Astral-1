import { getSurfaceTileRects, type SurfaceTileRect } from "./surface-tiles";

export interface EncodedSurfaceKtx2Tile extends SurfaceTileRect {
  color: Uint8Array;
  heightMap: Uint8Array;
}

/** PNG tile payloads are durable intermediate raster output, not GPU textures. */
export interface RasterizedSurfacePngTile extends SurfaceTileRect {
  colorPng: Uint8Array;
  heightPng: Uint8Array;
}

export interface SurfaceKtx2Options {
  tileWidth?: number;
  tileHeight?: number;
  /** Keep a safety margin below Basis Universal's per-image WASM limit. */
  maxTilePixels?: number;
  signal?: AbortSignal;
  onProgress?: (completed: number, total: number) => void;
  onEncodeStage?: (stage: EncodeStage) => void;
  /** Maximum time allowed for one Basis worker operation before it is failed. */
  workerTimeoutMs?: number;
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
  if (!context) {
    tile.width = 0;
    tile.height = 0;
    throw new Error("Canvas 2D context is unavailable while preparing KTX2 tile.");
  }
  context.drawImage(source, rect.x, rect.y, rect.width, rect.height, 0, 0, rect.width, rect.height);
  return tile;
}

let nextWorkerRequestId = 0;

type EncodeKind = "color" | "height";
type EncodeStage = { tile: number; totalTiles: number; kind: EncodeKind; state: "started" | "completed"; durationMs?: number; completed?: number; totalOperations?: number };

async function encodeSingleOffThread(
  worker: Worker,
  png: Uint8Array,
  kind: EncodeKind,
  signal: AbortSignal | undefined,
  tile: number,
  totalTiles: number,
  timeoutMs: number,
  onStage?: (stage: EncodeStage) => void
): Promise<Uint8Array> {
  const id = ++nextWorkerRequestId;
  const buffer = png.buffer.slice(png.byteOffset, png.byteOffset + png.byteLength) as ArrayBuffer;
  return new Promise((resolve, reject) => {
    let settled = false;
    const cleanup = () => {
      clearTimeout(timeout);
      signal?.removeEventListener("abort", abort);
      worker.onmessage = null;
      worker.onerror = null;
    };
    const finish = (callback: () => void) => {
      if (settled) return;
      settled = true;
      cleanup();
      callback();
    };
    const abort = () => finish(() => reject(new DOMException("Surface generation aborted.", "AbortError")));
    const timeout = setTimeout(() => finish(() => reject(new Error(
      `Basis KTX2 ${kind} encoding timed out after ${Math.max(1, Math.ceil(timeoutMs / 1000))} seconds (tile ${tile}/${totalTiles}).`
    ))), timeoutMs);
    if (signal?.aborted) { abort(); return; }
    signal?.addEventListener("abort", abort, { once: true });
    worker.onmessage = (event: MessageEvent<{ id: number; kind: EncodeKind; data?: ArrayBuffer; error?: string; state?: "started" | "completed"; durationMs?: number }>) => {
      const result = event.data;
      if (result.id !== id || result.kind !== kind) return;
      if (result.state === "started") {
        onStage?.({ tile, totalTiles, kind, state: "started" });
        return;
      }
      if (result.state === "completed") {
        if (!(result.data instanceof ArrayBuffer) || result.data.byteLength === 0) {
          finish(() => reject(new Error(`Basis KTX2 ${kind} worker returned an empty payload for tile ${tile}/${totalTiles}.`)));
          return;
        }
        onStage?.({ tile, totalTiles, kind, state: "completed", durationMs: result.durationMs });
        finish(() => resolve(new Uint8Array(result.data!)));
        return;
      }
      if (result.error) finish(() => reject(new Error(`Basis KTX2 ${kind} worker failed: ${result.error}`)));
    };
    worker.onerror = event => finish(() => reject(new Error(`Basis KTX2 worker crashed: ${event.message || "unknown worker error"}`)));
    try {
      worker.postMessage({ id, kind, png: buffer }, [buffer]);
    } catch (error) {
      finish(() => reject(error instanceof Error ? error : new Error(String(error))));
    }
  });
}

/**
 * Encodes an equirectangular surface as independent Basis Universal KTX2 tiles.
 * PNG preparation remains asynchronous on the browser; CPU-heavy Basis encoding
 * runs in a dedicated worker so it cannot monopolize the render thread.
 */
/** Rasterize the completed atlas into independently storable PNG tiles. */
export async function rasterizeSurfacePngTiles(
  colorCanvas: HTMLCanvasElement,
  heightCanvas: HTMLCanvasElement,
  options: Pick<SurfaceKtx2Options, "tileWidth" | "tileHeight" | "maxTilePixels" | "signal" | "onProgress"> = {}
): Promise<RasterizedSurfacePngTile[]> {
  if (colorCanvas.width !== heightCanvas.width || colorCanvas.height !== heightCanvas.height) {
    throw new RangeError("Color and height surfaces must have identical dimensions.");
  }
  const tileWidth = options.tileWidth ?? Math.min(4096, Math.max(1, Math.floor(colorCanvas.width / 2)));
  const tileHeight = options.tileHeight ?? Math.min(2048, Math.max(1, Math.floor(colorCanvas.height / 2)));
  const maxTilePixels = options.maxTilePixels ?? 12 * 1024 * 1024;
  if (!Number.isSafeInteger(maxTilePixels) || maxTilePixels <= 0) throw new RangeError("KTX2 maxTilePixels must be a positive safe integer.");
  if (tileWidth * tileHeight > maxTilePixels) throw new RangeError(`KTX2 tile ${tileWidth}×${tileHeight} exceeds the safe ${maxTilePixels.toLocaleString()} pixel limit.`);
  const rects = getSurfaceTileRects(colorCanvas.width, colorCanvas.height, tileWidth, tileHeight);
  const tiles: RasterizedSurfacePngTile[] = [];
  const throwIfAborted = () => { if (options.signal?.aborted) throw new DOMException("Surface generation aborted.", "AbortError"); };
  for (const rect of rects) {
    throwIfAborted();
    const colorTile = makeTileCanvas(colorCanvas, rect);
    let heightTile: HTMLCanvasElement | null = null;
    try {
      heightTile = makeTileCanvas(heightCanvas, rect);
      const [colorPng, heightPng] = await Promise.all([canvasToPngBytes(colorTile), canvasToPngBytes(heightTile)]);
      throwIfAborted();
      tiles.push({ ...rect, colorPng, heightPng });
      options.onProgress?.(tiles.length, rects.length);
    } finally {
      colorTile.width = 0; colorTile.height = 0;
      if (heightTile) { heightTile.width = 0; heightTile.height = 0; }
    }
  }
  return tiles;
}

/** Basis Universal encoding is deliberately separate from procedural rasterization. */
export async function encodeRasterizedSurfacePngTiles(
  rasterized: readonly RasterizedSurfacePngTile[],
  options: Pick<SurfaceKtx2Options, "signal" | "onProgress" | "onEncodeStage" | "workerTimeoutMs"> = {}
): Promise<EncodedSurfaceKtx2Tile[]> {
  if (rasterized.length !== 4) throw new RangeError("A rasterized KTX2 surface must contain exactly four tiles.");
  const throwIfAborted = () => { if (options.signal?.aborted) throw new DOMException("Surface generation aborted.", "AbortError"); };
  throwIfAborted();
  if (typeof Worker === "undefined") throw new Error("KTX2 surface encoding requires Web Worker support; refusing to run Basis encoding on the render thread.");
  const workerTimeoutMs = options.workerTimeoutMs ?? 180_000;
  if (!Number.isSafeInteger(workerTimeoutMs) || workerTimeoutMs <= 0) throw new RangeError("KTX2 worker timeout must be a positive safe integer.");
  let colorWorker: Worker | null = null;
  let heightWorker: Worker | null = null;
  const encoded: EncodedSurfaceKtx2Tile[] = [];
  let completedEncodes = 0;
  const reportEncodeStage = (stage: EncodeStage) => {
    if (stage.state === "completed") completedEncodes++;
    options.onEncodeStage?.({ ...stage, completed: completedEncodes, totalOperations: rasterized.length * 2 });
  };
  try {
    colorWorker = new Worker(new URL("./surface-ktx2.worker.ts", import.meta.url), { type: "module" });
    heightWorker = new Worker(new URL("./surface-ktx2.worker.ts", import.meta.url), { type: "module" });
    for (const tile of rasterized) {
      throwIfAborted();
      const [color, heightMap] = await Promise.all([
        encodeSingleOffThread(colorWorker!, tile.colorPng, "color", options.signal, tile.column + tile.row * 2 + 1, rasterized.length, workerTimeoutMs, reportEncodeStage),
        encodeSingleOffThread(heightWorker!, tile.heightPng, "height", options.signal, tile.column + tile.row * 2 + 1, rasterized.length, workerTimeoutMs, reportEncodeStage)
      ]);
      encoded.push({ x: tile.x, y: tile.y, width: tile.width, height: tile.height, column: tile.column, row: tile.row, color, heightMap });
      options.onProgress?.(encoded.length, rasterized.length);
    }
  } finally {
    colorWorker?.terminate();
    heightWorker?.terminate();
  }
  throwIfAborted();
  return encoded;
}

/** Compatibility wrapper: rasterize first, then encode the resulting PNG tiles. */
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
  if (!Number.isSafeInteger(maxTilePixels) || maxTilePixels <= 0) throw new RangeError("KTX2 maxTilePixels must be a positive safe integer.");
  if (tileWidth * tileHeight > maxTilePixels) throw new RangeError(`KTX2 tile ${tileWidth}×${tileHeight} exceeds the safe ${maxTilePixels.toLocaleString()} pixel limit.`);
  if (typeof Worker === "undefined") {
    throw new Error("KTX2 surface encoding requires Web Worker support; refusing to rasterize a surface that cannot be encoded.");
  }
  const rasterized = await rasterizeSurfacePngTiles(colorCanvas, heightCanvas, {
    tileWidth: options.tileWidth, tileHeight: options.tileHeight, maxTilePixels: options.maxTilePixels,
    signal: options.signal
  });
  return encodeRasterizedSurfacePngTiles(rasterized, {
    signal: options.signal, onProgress: options.onProgress, onEncodeStage: options.onEncodeStage, workerTimeoutMs: options.workerTimeoutMs
  });
}
