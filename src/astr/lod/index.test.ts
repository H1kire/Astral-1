import { describe, expect, it } from "vitest";
import { selectPlanetLodLevel, selectTileDepth, selectTileDepthForScreenError } from "./index";

describe("planetary LOD selection", () => {
  it.each([
    [0.001, 4],
    [0.0119, 4],
    [0.012, 3],
    [0.044, 3],
    [0.045, 2],
    [0.159, 2],
    [0.16, 1],
    [0.55, 0],
    [4, 0],
  ])("selects level %i at altitude/radius %f", (altitudeRatio, expected) => {
    expect(selectPlanetLodLevel(altitudeRatio)).toBe(expected);
  });
});

describe("adaptive quadtree subdivision", () => {
  it.each([
    [0.001, 3],
    [0.0179, 3],
    [0.018, 2],
    [0.074, 2],
    [0.075, 1],
    [0.279, 1],
    [0.28, 0],
    [5, 0],
  ])("selects quadtree depth %i at altitude/radius %f", (altitudeRatio, expected) => {
    expect(selectTileDepth(altitudeRatio)).toBe(expected);
  });
});


describe("screen-space quadtree error", () => {
  it("keeps distant small projected patches coarse", () => {
    expect(selectTileDepthForScreenError(96, 700)).toBe(0);
  });

  it("increases subdivision as projected patch size grows", () => {
    const far = selectTileDepthForScreenError(12, 700);
    const near = selectTileDepthForScreenError(2, 700);
    expect(near).toBeGreaterThan(far);
  });

  it("respects the maximum quadtree depth", () => {
    expect(selectTileDepthForScreenError(0.001, 700)).toBe(3);
  });

  it("returns a safe coarse level for invalid projection inputs", () => {
    expect(selectTileDepthForScreenError(Number.NaN, 700)).toBe(0);
    expect(selectTileDepthForScreenError(1, 0)).toBe(0);
  });
});
