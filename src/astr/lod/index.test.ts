import * as THREE from "three";
import { describe, expect, it } from "vitest";
import { createLodMaterial, sanitizeLodNormals, selectPlanetLodLevel, selectPlanetLodLevelForScreenError, selectTileDepth, selectTileDepthForScreenError } from "./index";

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


describe("screen-space mesh resolution", () => {
  it("increases mesh resolution when a tile occupies more pixels", () => {
    const far = selectPlanetLodLevelForScreenError(96, 700, 0);
    const near = selectPlanetLodLevelForScreenError(2, 700, 3);
    expect(near).toBeGreaterThan(far);
  });

  it("caps mesh resolution at the finest supported level", () => {
    expect(selectPlanetLodLevelForScreenError(0.001, 700, 3)).toBe(4);
  });

  it("uses the coarsest level for invalid projection values", () => {
    expect(selectPlanetLodLevelForScreenError(1, Number.NaN, 0)).toBe(0);
  });
});


describe("streamed LOD normal safety", () => {
  it("normalizes valid normals and keeps relief direction", () => {
    const positions = new Float32Array([1, 0, 0, 0, 2, 0]);
    const normals = sanitizeLodNormals(positions, new Float32Array([0, 3, 0, 0, 0, 4]));
    expect([...normals]).toEqual([0, 1, 0, 0, 0, 1]);
  });

  it("repairs zero, non-finite and inward normals using the radial direction", () => {
    const positions = new Float32Array([2, 0, 0, 0, 3, 0, 0, 0, -4]);
    const normals = sanitizeLodNormals(positions, new Float32Array([0, 0, 0, Number.NaN, 1, 0, 0, 0, 1]));
    expect([...normals]).toEqual([1, 0, 0, 0, 1, 0, 0, 0, -1]);
    for (let i = 0; i < normals.length; i++) expect(Number.isFinite(normals[i])).toBe(true);
  });
});


describe("streamed LOD material cloning", () => {
  it("restores visibility when the source material was hidden by a previous transition", () => {
    const source = new THREE.MeshStandardMaterial();
    source.visible = false;
    const streamed = createLodMaterial(source);
    expect(streamed.visible).toBe(true);
    expect(streamed.transparent).toBe(true);
    expect(streamed.depthWrite).toBe(false);
    expect(streamed.opacity).toBe(0);
    source.dispose();
    streamed.dispose();
  });
});
