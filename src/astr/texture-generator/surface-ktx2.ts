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

function makeTileCanvas(
  source: HTMLCanvasElement,
  rect: SurfaceTileRect
): HTMLCanvasElement {
  const tile = document.createElement("canvas");
  tile.width = rect.width;
  tile.height = rect.height;
  const context = tile.getContext("2d", { willReadFrequently: true });
  if (!context) throw new Error("Canvas 2D context is unavailable while preparing KTX2 tile.");
  context.drawImage(
    source,
    rect.x, rect.y, rect.width, rect.height,
    0, 0, rect.width, rect.height
  );
  return tile;
}

/**
 * Encodes an equirectangular surface as independent Basis Universal KTX2 tiles.
 * Tiles are encoded sequentially to avoid allocating all temporary RGBA canvases
 * at once. The original full-resolution source is never downscaled.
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
  for (const rect of rects) {
    const colorTile = makeTileCanvas(colorCanvas, rect);
    const heightTile = makeTileCanvas(heightCanvas, rect);
    try {
      const colorPng = await canvasToPngBytes(colorTile);
      const heightPng = await canvasToPngBytes(heightTile);

      // ETC1S is compact for albedo; UASTC is retained for the height channel
      // to reduce quantization artifacts that would otherwise affect bump detail.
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
      encoded.push({ ...rect, color, heightMap });
    } finally {
      // Release temporary RGBA backing stores before moving to the next tile.
      colorTile.width = 0;
      colorTile.height = 0;
      heightTile.width = 0;
      heightTile.height = 0;
    }
  }
  return encoded;
}
