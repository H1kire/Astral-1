import { describe, expect, it } from "vitest";

describe("equirectangular surface sampling coordinates", () => {
  const longitudeAt = (x: number, width: number) => ((x + 0.5) / width) * Math.PI * 2;
  const latitudeAt = (y: number, height: number) => Math.PI * (0.5 - (y + 0.5) / height);

  it("samples pixel centers instead of duplicating exact pole rows or the longitude seam", () => {
    const width = 4096;
    const height = 2048;
    expect(longitudeAt(0, width)).toBeGreaterThan(0);
    expect(longitudeAt(width - 1, width)).toBeLessThan(Math.PI * 2);
    expect(longitudeAt(width - 1, width) - longitudeAt(0, width)).toBeCloseTo(
      Math.PI * 2 - (Math.PI * 2) / width, 10
    );
    expect(latitudeAt(0, height)).toBeLessThan(Math.PI / 2);
    expect(latitudeAt(height - 1, height)).toBeGreaterThan(-Math.PI / 2);
    expect(latitudeAt(0, height)).toBeCloseTo(Math.PI / 2 - Math.PI / height, 10);
    expect(latitudeAt(height - 1, height)).toBeCloseTo(-Math.PI / 2 + Math.PI / height, 10);
  });

  it("keeps the same angular sampling rule for every supported raster size", () => {
    for (const resolution of [256, 1024, 2048, 4096, 8192]) {
      const width = resolution;
      const height = resolution / 2;
      expect(longitudeAt(0, width)).toBeCloseTo(Math.PI / width, 12);
      expect(latitudeAt(0, height)).toBeCloseTo(Math.PI / 2 - Math.PI / resolution, 12);
    }
  });
});
