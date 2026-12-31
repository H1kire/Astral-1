import { describe, expect, it } from "vitest";
import { selectPlanetLodLevel } from "./index";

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
