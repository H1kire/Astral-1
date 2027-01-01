import * as THREE from "three";
import { describe, expect, it, vi } from "vitest";
import { createKtx2TiledGeometry, restoreKtx2SurfaceBase } from "./surface-ktx2-renderer";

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

describe("KTX2 surface resource lifecycle", () => {
  it("restores the fallback and disposes shared high-resolution resources exactly once", () => {
    const baseGeometry = new THREE.SphereGeometry(1, 8, 6);
    const highGeometry = new THREE.SphereGeometry(1, 16, 8);
    const baseMaterial = new THREE.MeshStandardMaterial();
    const baseTexture = new THREE.Texture();
    const baseTextureDispose = vi.spyOn(baseTexture, "dispose");
    baseMaterial.map = baseTexture;
    const highTexture = new THREE.Texture();
    const heightTexture = new THREE.Texture();
    const highTextureDispose = vi.spyOn(highTexture, "dispose");
    const heightTextureDispose = vi.spyOn(heightTexture, "dispose");
    const highGeometryDispose = vi.spyOn(highGeometry, "dispose");
    const highMaterialA = new THREE.MeshStandardMaterial({ map: highTexture, bumpMap: heightTexture });
    const highMaterialB = new THREE.MeshStandardMaterial({ map: highTexture, bumpMap: heightTexture });
    const materialADispose = vi.spyOn(highMaterialA, "dispose");
    const materialBDispose = vi.spyOn(highMaterialB, "dispose");
    const mesh = new THREE.Mesh(highGeometry, [highMaterialA, highMaterialB]);
    mesh.userData.baseSurfaceGeometry = baseGeometry;
    mesh.userData.baseSurfaceMaterial = baseMaterial;
    mesh.userData.highSurfaceGeometry = highGeometry;
    mesh.userData.highSurfaceMaterials = [highMaterialA, highMaterialB];
    mesh.userData.surfaceTextureResolution = 8192;

    expect(restoreKtx2SurfaceBase(mesh)).toBe(true);
    expect(mesh.geometry).toBe(baseGeometry);
    expect(mesh.material).toBe(baseMaterial);
    expect(mesh.userData.surfaceTextureResolution).toBe(256);
    expect(highGeometryDispose).toHaveBeenCalledTimes(1);
    expect(highTextureDispose).toHaveBeenCalledTimes(1);
    expect(heightTextureDispose).toHaveBeenCalledTimes(1);
    expect(materialADispose).toHaveBeenCalledTimes(1);
    expect(materialBDispose).toHaveBeenCalledTimes(1);
    expect(baseTextureDispose).not.toHaveBeenCalled();
    expect(restoreKtx2SurfaceBase(mesh)).toBe(false);

    baseGeometry.dispose();
    baseMaterial.dispose();
    baseTexture.dispose();
  });

  it("can forget fallback references after a completed downgrade", () => {
    const baseGeometry = new THREE.SphereGeometry(1, 8, 6);
    const highGeometry = new THREE.SphereGeometry(1, 8, 6);
    const baseMaterial = new THREE.MeshStandardMaterial();
    const highTexture = new THREE.Texture();
    const highMaterial = new THREE.MeshStandardMaterial({ map: highTexture });
    const mesh = new THREE.Mesh(highGeometry, highMaterial);
    mesh.userData.baseSurfaceGeometry = baseGeometry;
    mesh.userData.baseSurfaceMaterial = baseMaterial;
    mesh.userData.highSurfaceGeometry = highGeometry;
    mesh.userData.highSurfaceMaterials = [highMaterial];

    expect(restoreKtx2SurfaceBase(mesh, true)).toBe(true);
    expect(mesh.userData.baseSurfaceGeometry).toBeUndefined();
    expect(mesh.userData.baseSurfaceMaterial).toBeUndefined();
    expect(restoreKtx2SurfaceBase(mesh, true)).toBe(false);

    baseGeometry.dispose();
    baseMaterial.dispose();
  });
});
