import * as THREE from "three";
import { describe, expect, it, vi } from "vitest";
import { classifySurface, downgradePlanetTexture, sampleSurface, type SurfaceFamily } from "./index";
import { CompressedSurfaceCache } from "./surface-cache";

const body = (id: string, massKg: number, radiusM: number) => ({ id, massKg, radiusM });

describe("legacy surface downgrade", () => {
  it("restores the original fallback albedo and bump maps and disposes only high-resolution maps", () => {
    const geometry = new THREE.SphereGeometry(1, 8, 6);
    const baseMap = new THREE.Texture();
    const baseBumpMap = new THREE.Texture();
    const highColorMap = new THREE.Texture();
    const highHeightMap = new THREE.Texture();
    const highColorDispose = vi.spyOn(highColorMap, "dispose");
    const highHeightDispose = vi.spyOn(highHeightMap, "dispose");
    const material = new THREE.MeshStandardMaterial({ map: highColorMap, bumpMap: highHeightMap });
    material.emissiveMap = highColorMap;
    const mesh = new THREE.Mesh(geometry, material);
    mesh.userData.baseSurfaceMap = baseMap;
    mesh.userData.baseSurfaceBumpMap = baseBumpMap;
    mesh.userData.highSurfaceColorMap = highColorMap;
    mesh.userData.highSurfaceHeightMap = highHeightMap;
    mesh.userData.surfaceTextureResolution = 8192;
    const cache = new CompressedSurfaceCache(64);

    expect(downgradePlanetTexture(mesh, "earth", cache)).toBe(true);
    expect(material.map).toBe(baseMap);
    expect(material.emissiveMap).toBeNull();
    expect(material.bumpMap).toBe(baseBumpMap);
    expect(highColorDispose).toHaveBeenCalledTimes(1);
    expect(highHeightDispose).toHaveBeenCalledTimes(1);
    expect(mesh.userData.highSurfaceColorMap).toBeUndefined();
    expect(mesh.userData.highSurfaceHeightMap).toBeUndefined();
    expect(mesh.userData.surfaceTextureResolution).toBe(256);
    expect(downgradePlanetTexture(mesh, "earth", cache)).toBe(false);

    geometry.dispose();
    material.dispose();
    baseMap.dispose();
    baseBumpMap.dispose();
  });
});

describe("procedural surface family classification", () => {
  it.each([
    ["mercury", 3.3011e23, 2_439_700, "rocky"],
    ["earth", 5.9722e24, 6_371_008, "oceanic"],
    ["moon", 7.342e22, 1_737_400, "rocky"],
    ["europa", 4.8e22, 1_560_800, "icy"],
    ["enceladus", 1.08e20, 252_100, "icy"],
    ["titan", 1.345e23, 2_574_760, "icy"],
    ["jupiter", 1.8982e27, 69_911_000, "gas-giant"],
    ["saturn", 5.6834e26, 58_232_000, "gas-giant"],
    ["uranus", 8.681e25, 25_362_000, "ice-giant"],
    ["neptune", 1.02413e26, 24_622_000, "ice-giant"]
  ] as [string, number, number, SurfaceFamily][])("classifies %s as %s", (id, mass, radius, expected) => {
    expect(classifySurface(body(id, mass, radius))).toBe(expected);
  });

  it("uses physical density and mass for unrecognized bodies", () => {
    expect(classifySurface(body("unknown-rock", 5.9e24, 6.3e6))).toBe("rocky");
    expect(classifySurface(body("unknown-ice", 1e22, 2e6))).toBe("icy");
    expect(classifySurface(body("unknown-gas", 1e27, 7e7))).toBe("gas-giant");
  });
});

describe("impact crater continuity", () => {
  it("does not create a height discontinuity when a crater sample crosses a lattice boundary", () => {
    const epsilon = 1e-6;
    const y = 0.37;
    const z = Math.sqrt(1 - y * y - epsilon * epsilon);
    const left = sampleSurface("rocky", "moon", -epsilon, y, z, 0x5a17, true);
    const right = sampleSurface("rocky", "moon", epsilon, y, z, 0x5a17, true);
    expect(Math.abs(left.height - right.height)).toBeLessThan(0.01);
  });
});

describe("surface sampling lookup equivalence", () => {
  it("preserves canonical samples when latitude and longitude are precomputed", () => {
    const dx = 0.23, dy = 0.4, dz = 0.87;
    const latitude = Math.asin(THREE.MathUtils.clamp(dy, -1, 1));
    const longitude = Math.atan2(dz, dx);
    const canonical = sampleSurface("gas-giant", "jupiter", dx, dy, dz, 123456, true);
    const optimized = sampleSurface("gas-giant", "jupiter", dx, dy, dz, 123456, true, latitude, longitude);
    expect(optimized).toEqual(canonical);
  });
});