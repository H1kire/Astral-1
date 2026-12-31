import { describe, expect, it } from "vitest";
import { selectPlanetLodLevel, selectTileDepth } from "./index";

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
