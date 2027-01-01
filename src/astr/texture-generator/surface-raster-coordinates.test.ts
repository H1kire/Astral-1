import { describe, expect, it } from "vitest";
import { equirectangularLatitudeAt, equirectangularLongitudeAt } from "./surface-raster-coordinates";

describe("equirectangular surface sampling coordinates", () => {
  it("samples pixel centers instead of duplicating exact pole rows or the longitude seam", () => {
    const width = 4096;
    const height = 2048;
    expect(equirectangularLongitudeAt(0, width)).toBeGreaterThan(0);
    expect(equirectangularLongitudeAt(width - 1, width)).toBeLessThan(Math.PI * 2);
    expect(equirectangularLongitudeAt(width - 1, width) - equirectangularLongitudeAt(0, width))
      .toBeCloseTo(Math.PI * 2 - (Math.PI * 2) / width, 10);
    expect(equirectangularLatitudeAt(0, height)).toBeLessThan(Math.PI / 2);
    expect(equirectangularLatitudeAt(height - 1, height)).toBeGreaterThan(-Math.PI / 2);
    expect(equirectangularLatitudeAt(0, height)).toBeCloseTo(Math.PI / 2 - Math.PI / (2 * height), 10);
    expect(equirectangularLatitudeAt(height - 1, height)).toBeCloseTo(-Math.PI / 2 + Math.PI / (2 * height), 10);
  });

  it("uses the same angular sampling rule for every supported raster size", () => {
    for (const resolution of [256, 1024, 2048, 4096, 8192]) {
      expect(equirectangularLongitudeAt(0, resolution)).toBeCloseTo(Math.PI / resolution, 12);
      expect(equirectangularLatitudeAt(0, resolution / 2)).toBeCloseTo(Math.PI / 2 - Math.PI / resolution, 12);
    }
  });
});
