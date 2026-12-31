import { describe, expect, it } from "vitest";
import {
  getSurfaceTileRects,
  mergeRawBlockCompressedTopLevelTiles
} from "./surface-tiles";

describe("high-resolution surface tiling", () => {
  it("covers an 8192×4096 surface with four 4096×2048 tiles without gaps", () => {
    const rects = getSurfaceTileRects(8192, 4096, 4096, 2048);

    expect(rects).toEqual([
      { x: 0, y: 0, width: 4096, height: 2048, column: 0, row: 0 },
      { x: 4096, y: 0, width: 4096, height: 2048, column: 1, row: 0 },
      { x: 0, y: 2048, width: 4096, height: 2048, column: 0, row: 1 },
      { x: 4096, y: 2048, width: 4096, height: 2048, column: 1, row: 1 }
    ]);
    expect(rects.reduce((sum, rect) => sum + rect.width * rect.height, 0)).toBe(8192 * 4096);
  });

  it("rejects tile layouts that would crop source pixels", () => {
    expect(() => getSurfaceTileRects(8192, 4096, 4096, 2049)).toThrow(/divisible/);
  });

  it("merges four block-compressed tile payloads in row-major order", () => {
    // Each 8×8 tile contains a 2×2 grid of 4×4 blocks, 8 bytes per block.
    const makeTile = (base: number) => {
      const data = new Uint8Array(32);
      for (let blockRow = 0; blockRow < 2; blockRow++) {
        for (let blockColumn = 0; blockColumn < 2; blockColumn++) {
          data.fill(base + blockRow * 2 + blockColumn, (blockRow * 2 + blockColumn) * 8, (blockRow * 2 + blockColumn + 1) * 8);
        }
      }
      return { data, width: 8, height: 8 };
    };
    const merged = mergeRawBlockCompressedTopLevelTiles(
      [makeTile(10), makeTile(20), makeTile(30), makeTile(40)],
      4, 4, 8
    );

    expect(merged.width).toBe(16);
    expect(merged.height).toBe(16);
    const blocks = Array.from({ length: 16 }, (_, index) => merged.data[index * 8]);
    expect(blocks).toEqual([
      10, 11, 20, 21,
      12, 13, 22, 23,
      30, 31, 40, 41,
      32, 33, 42, 43
    ]);
  });

  it("rejects malformed compressed tile payloads", () => {
    const tile = { data: new Uint8Array(7), width: 4, height: 4 };
    expect(() => mergeRawBlockCompressedTopLevelTiles([tile, tile, tile, tile], 4, 4, 8)).toThrow(/payload/);
  });
});
