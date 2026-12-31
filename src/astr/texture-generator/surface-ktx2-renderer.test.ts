import * as THREE from "three";
import { describe, expect, it } from "vitest";
import { createKtx2TiledGeometry } from "./surface-ktx2-renderer";

describe("KTX2 planetary tile geometry", () => {
  it("partitions the original sphere into four material groups without dropping vertices", () => {
    const source = new THREE.SphereGeometry(1, 32, 16);
    const sourceVertexCount = source.toNonIndexed().getAttribute("position").count;
    const tiled = createKtx2TiledGeometry(source);

    expect(tiled.getAttribute("position").count).toBe(sourceVertexCount);
    expect(tiled.groups).toHaveLength(4);
    expect(tiled.groups.map(group => group.materialIndex)).toEqual([0, 1, 2, 3]);
    expect(tiled.groups.reduce((sum, group) => sum + group.count, 0)).toBe(sourceVertexCount);

    const uv = tiled.getAttribute("uv");
    for (let i = 0; i < uv.count; i++) {
      expect(uv.getX(i)).toBeGreaterThanOrEqual(0);
      expect(uv.getX(i)).toBeLessThanOrEqual(1);
      expect(uv.getY(i)).toBeGreaterThanOrEqual(0);
      expect(uv.getY(i)).toBeLessThanOrEqual(1);
    }

    tiled.dispose();
    source.dispose();
  });
});
