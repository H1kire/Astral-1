export interface SurfaceTileRect {
  x: number;
  y: number;
  width: number;
  height: number;
  column: number;
  row: number;
}

/**
 * Returns a row-major tile layout for an equirectangular surface.
 * Tile dimensions must divide the source exactly so no texels are dropped.
 */
export function getSurfaceTileRects(
  width: number,
  height: number,
  tileWidth: number,
  tileHeight: number
): SurfaceTileRect[] {
  for (const [name, value] of Object.entries({ width, height, tileWidth, tileHeight })) {
    if (!Number.isSafeInteger(value) || value <= 0) {
      throw new RangeError(`Surface tile ${name} must be a positive safe integer.`);
    }
  }
  if (width % tileWidth !== 0 || height % tileHeight !== 0) {
    throw new RangeError("Surface dimensions must be exactly divisible by the tile dimensions.");
  }

  const columns = width / tileWidth;
  const rows = height / tileHeight;
  const rects: SurfaceTileRect[] = [];
  for (let row = 0; row < rows; row++) {
    for (let column = 0; column < columns; column++) {
      rects.push({
        x: column * tileWidth,
        y: row * tileHeight,
        width: tileWidth,
        height: tileHeight,
        column,
        row
      });
    }
  }
  return rects;
}

/** Splits a source canvas into independent, lossless canvas tiles. */
export function splitSurfaceCanvas(
  source: HTMLCanvasElement,
  tileWidth: number,
  tileHeight: number
): HTMLCanvasElement[] {
  const rects = getSurfaceTileRects(source.width, source.height, tileWidth, tileHeight);
  return rects.map(rect => {
    const tile = document.createElement("canvas");
    tile.width = rect.width;
    tile.height = rect.height;
    const context = tile.getContext("2d", { willReadFrequently: true });
    if (!context) throw new Error("Canvas 2D context is unavailable while splitting a surface.");
    context.drawImage(
      source,
      rect.x, rect.y, rect.width, rect.height,
      0, 0, rect.width, rect.height
    );
    return tile;
  });
}

export interface CompressedTileLevel {
  data: Uint8Array;
  width: number;
  height: number;
}

/**
 * Reassembles raw fixed-rate GPU block payloads (for example, a raw BC/ETC level).
 * This is NOT a KTX2/Basis container merger: KTX2 has per-file headers, level
 * indexes and supercompression metadata, so independent KTX2 files must remain
 * independent textures. Mip tails must be generated from the full source image.
 */
export function mergeRawBlockCompressedTopLevelTiles(
  tiles: readonly CompressedTileLevel[],
  blockWidth: number,
  blockHeight: number,
  blockBytes: number
): CompressedTileLevel {
  if (tiles.length !== 4) throw new RangeError("A 2×2 surface requires exactly four compressed tiles.");
  for (const [name, value] of Object.entries({ blockWidth, blockHeight, blockBytes })) {
    if (!Number.isSafeInteger(value) || value <= 0) {
      throw new RangeError(`Compression ${name} must be a positive safe integer.`);
    }
  }

  const first = tiles[0];
  if (!first || first.width <= 0 || first.height <= 0) {
    throw new RangeError("Compressed tile dimensions must be positive.");
  }
  if (tiles.some(tile => tile.width !== first.width || tile.height !== first.height)) {
    throw new RangeError("All compressed surface tiles must have identical dimensions.");
  }
  if (first.width % blockWidth !== 0 || first.height % blockHeight !== 0) {
    throw new RangeError("Tile dimensions must align to the compression block dimensions.");
  }

  const blocksPerRow = first.width / blockWidth;
  const blockRows = first.height / blockHeight;
  const bytesPerRow = blocksPerRow * blockBytes;
  const expectedTileBytes = bytesPerRow * blockRows;
  if (tiles.some(tile => tile.data.byteLength !== expectedTileBytes)) {
    throw new RangeError("A compressed tile payload does not match its declared dimensions and block format.");
  }

  const mergedWidth = first.width * 2;
  const mergedHeight = first.height * 2;
  const mergedBytesPerRow = bytesPerRow * 2;
  const merged = new Uint8Array(mergedBytesPerRow * blockRows * 2);
  const [topLeft, topRight, bottomLeft, bottomRight] = tiles;

  for (let row = 0; row < blockRows; row++) {
    const destinationTop = row * mergedBytesPerRow;
    const destinationBottom = (row + blockRows) * mergedBytesPerRow;
    const sourceOffset = row * bytesPerRow;
    merged.set(topLeft.data.subarray(sourceOffset, sourceOffset + bytesPerRow), destinationTop);
    merged.set(topRight.data.subarray(sourceOffset, sourceOffset + bytesPerRow), destinationTop + bytesPerRow);
    merged.set(bottomLeft.data.subarray(sourceOffset, sourceOffset + bytesPerRow), destinationBottom);
    merged.set(bottomRight.data.subarray(sourceOffset, sourceOffset + bytesPerRow), destinationBottom + bytesPerRow);
  }

  return { data: merged, width: mergedWidth, height: mergedHeight };
}
