import * as THREE from "three";
import { beforeEach, describe, expect, it, vi } from "vitest";
const loaderState = vi.hoisted(() => ({ parse: vi.fn() }));
vi.mock("three/addons/loaders/KTX2Loader.js", () => ({
  KTX2Loader: class {
    setTranscoderPath(): void {}
    setWorkerLimit(): void {}
    detectSupport(): void {}
    parse(buffer: ArrayBuffer, onLoad: (texture: any) => void, onError: (error: Error) => void): void {
      loaderState.parse(buffer, onLoad, onError);
    }
    dispose(): void {}
  }
}));
import { createKtx2TiledGeometry, Ktx2PlanetSurfaceRenderer, restoreKtx2SurfaceBase } from "./surface-ktx2-renderer";

const validTiles = () => [0, 1, 2, 3].map(index => ({
  x: (index % 2) * 4,
  y: Math.floor(index / 2) * 4,
  width: 4,
  height: 4,
  column: index % 2,
  row: Math.floor(index / 2),
  color: new Uint8Array([1, 2]),
  heightMap: new Uint8Array([3, 4])
}));

beforeEach(() => loaderState.parse.mockReset());

describe("KTX2 planetary tile geometry", () => {
  it("maps the northern and southern hemispheres to the correct image rows", () => {
    const makeHemisphereTriangle = (v0: number, v1: number, v2: number) => {
      const geometry = new THREE.BufferGeometry();
      geometry.setAttribute("position", new THREE.Float32BufferAttribute([
        0, 0, 0, 1, 0, 0, 0, 1, 0
      ], 3));
      geometry.setAttribute("normal", new THREE.Float32BufferAttribute([
        0, 0, 1, 0, 0, 1, 0, 0, 1
      ], 3));
      geometry.setAttribute("uv", new THREE.Float32BufferAttribute([
        0.1, v0, 0.4, v1, 0.25, v2
      ], 2));
      return geometry;
    };

    const northSource = makeHemisphereTriangle(0.6, 0.6, 0.9);
    const north = createKtx2TiledGeometry(northSource);
    expect(north.groups.map(group => group.materialIndex)).toEqual([0]);
    const northUv = north.getAttribute("uv");
    expect([northUv.getY(0), northUv.getY(1), northUv.getY(2)]).toEqual([
      expect.closeTo(0.2, 5), expect.closeTo(0.2, 5), expect.closeTo(0.8, 5)
    ]);

    const southSource = makeHemisphereTriangle(0.1, 0.1, 0.4);
    const south = createKtx2TiledGeometry(southSource);
    expect(south.groups.map(group => group.materialIndex)).toEqual([2]);
    const southUv = south.getAttribute("uv");
    expect([southUv.getY(0), southUv.getY(1), southUv.getY(2)]).toEqual([
      expect.closeTo(0.2, 5), expect.closeTo(0.2, 5), expect.closeTo(0.8, 5)
    ]);

    north.dispose();
    south.dispose();
    northSource.dispose();
    southSource.dispose();
  });

  it("clips triangles crossing both tile boundaries and preserves UV area and unit normals", () => {
    const source = new THREE.BufferGeometry();
    source.setAttribute("position", new THREE.Float32BufferAttribute([
      -1, -1, 0, 1, -1, 0, 0, 1, 0
    ], 3));
    source.setAttribute("normal", new THREE.Float32BufferAttribute([
      0, 0, 3, 0, 0, 3, 0, 0, 3
    ], 3));
    source.setAttribute("uv", new THREE.Float32BufferAttribute([
      0.25, 0.25, 0.75, 0.25, 0.5, 0.75
    ], 2));

    const tiled = createKtx2TiledGeometry(source);
    expect(tiled.groups).toHaveLength(4);
    expect(tiled.groups.map(group => group.materialIndex)).toEqual([0, 1, 2, 3]);
    expect(tiled.getAttribute("position").count).toBeGreaterThan(3);

    let totalUvArea = 0;
    for (const group of tiled.groups) {
      const uv = tiled.getAttribute("uv");
      let groupArea = 0;
      for (let i = group.start; i < group.start + group.count; i += 3) {
        const ax = uv.getX(i), ay = uv.getY(i);
        const bx = uv.getX(i + 1), by = uv.getY(i + 1);
        const cx = uv.getX(i + 2), cy = uv.getY(i + 2);
        groupArea += Math.abs((bx - ax) * (cy - ay) - (by - ay) * (cx - ax)) * 0.5;
      }
      totalUvArea += groupArea * 0.25;
    }
    expect(totalUvArea).toBeCloseTo(0.125, 5);

    const normals = tiled.getAttribute("normal");
    for (let i = 0; i < normals.count; i++) {
      expect(Math.hypot(normals.getX(i), normals.getY(i), normals.getZ(i))).toBeCloseTo(1, 6);
    }
    tiled.dispose();
    source.dispose();
  });

  it("rejects non-finite geometry data before building GPU buffers", () => {
    const source = new THREE.BufferGeometry();
    source.setAttribute("position", new THREE.Float32BufferAttribute([
      0, 0, 0, 1, 0, 0, 0, 1, 0
    ], 3));
    source.setAttribute("normal", new THREE.Float32BufferAttribute([
      0, 0, 1, 0, 0, 1, 0, 0, 1
    ], 3));
    source.setAttribute("uv", new THREE.Float32BufferAttribute([
      0, 0, 1, 0, Number.NaN, 1
    ], 2));
    expect(() => createKtx2TiledGeometry(source)).toThrow(/non-finite values/);
    source.dispose();
  });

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

describe("KTX2 transcode scheduling", () => {
  it("starts color and height parsing together to use the two-worker loader pool", async () => {
    const firstPairCallbacks: Array<(texture: THREE.CompressedTexture) => void> = [];
    loaderState.parse.mockImplementation((
      _buffer: ArrayBuffer,
      onLoad: (texture: THREE.CompressedTexture) => void
    ) => {
      if (firstPairCallbacks.length < 2) {
        firstPairCallbacks.push(onLoad);
      } else {
        onLoad(new THREE.CompressedTexture([], 4, 4));
      }
    });

    const renderer = new Ktx2PlanetSurfaceRenderer("/basis/");
    renderer.initialize({} as THREE.WebGLRenderer);
    const mesh = new THREE.Mesh(new THREE.SphereGeometry(1, 8, 6), new THREE.MeshStandardMaterial());

    const applying = renderer.apply(mesh, validTiles(), 0.001);
    expect(loaderState.parse).toHaveBeenCalledTimes(2);
    expect(firstPairCallbacks).toHaveLength(2);
    expect(firstPairCallbacks.every(callback => typeof callback === "function")).toBe(true);
    firstPairCallbacks.forEach(callback => callback(new THREE.CompressedTexture([], 4, 4)));
    await applying;
    expect(loaderState.parse).toHaveBeenCalledTimes(8);
    expect(mesh.material).toHaveLength(4);

    expect(renderer.restoreBase(mesh)).toBe(true);
    renderer.dispose();
    mesh.geometry.dispose();
    (mesh.material as THREE.Material).dispose();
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

describe("KTX2 replacement lifecycle", () => {
  it("replaces an active surface atomically and restores the canonical fallback", async () => {
    const parsed: THREE.CompressedTexture[] = [];
    for (let index = 0; index < 16; index++) {
      loaderState.parse.mockImplementationOnce((
        _buffer: ArrayBuffer,
        onLoad: (texture: THREE.CompressedTexture) => void
      ) => {
        const texture = new THREE.CompressedTexture([], 4, 4);
        vi.spyOn(texture, "dispose");
        parsed.push(texture);
        onLoad(texture);
      });
    }

    const renderer = new Ktx2PlanetSurfaceRenderer("/basis/");
    renderer.initialize({} as THREE.WebGLRenderer);
    const baseGeometry = new THREE.SphereGeometry(1, 8, 6);
    const baseMaterial = new THREE.MeshStandardMaterial();
    const baseMap = new THREE.Texture();
    baseMaterial.map = baseMap;
    const mesh = new THREE.Mesh(baseGeometry, baseMaterial);

    const progress = vi.fn();
    await renderer.apply(mesh, validTiles(), 0.001, undefined, progress);
    expect(progress.mock.calls).toEqual([[1, 4], [2, 4], [3, 4], [4, 4]]);
    const firstGeometry = mesh.userData.highSurfaceGeometry as THREE.BufferGeometry;
    const firstMaterials = mesh.userData.highSurfaceMaterials as THREE.Material[];
    const firstGeometryDispose = vi.spyOn(firstGeometry, "dispose");
    const firstMaterialDisposes = firstMaterials.map(material => vi.spyOn(material, "dispose"));
    const firstTextures = parsed.slice(0, 8);
    const firstTextureDisposes = firstTextures.map(texture => vi.spyOn(texture, "dispose"));

    await renderer.apply(mesh, validTiles(), 0.002);
    const secondGeometry = mesh.userData.highSurfaceGeometry as THREE.BufferGeometry;
    const secondMaterials = mesh.userData.highSurfaceMaterials as THREE.Material[];
    const secondTextures = parsed.slice(8, 16);

    expect(mesh.geometry).toBe(secondGeometry);
    expect(mesh.material).toBe(secondMaterials);
    expect(firstGeometryDispose).toHaveBeenCalledTimes(1);
    for (const dispose of firstMaterialDisposes) expect(dispose).toHaveBeenCalledTimes(1);
    for (const dispose of firstTextureDisposes) expect(dispose).toHaveBeenCalledTimes(1);
    expect(secondGeometry).not.toBe(firstGeometry);

    const secondGeometryDispose = vi.spyOn(secondGeometry, "dispose");
    const secondMaterialDisposes = secondMaterials.map(material => vi.spyOn(material, "dispose"));
    const secondTextureDisposes = secondTextures.map(texture => vi.spyOn(texture, "dispose"));
    expect(renderer.restoreBase(mesh)).toBe(true);
    expect(mesh.geometry).toBe(baseGeometry);
    expect(mesh.material).toBe(baseMaterial);
    expect(secondGeometryDispose).toHaveBeenCalledTimes(1);
    for (const dispose of secondMaterialDisposes) expect(dispose).toHaveBeenCalledTimes(1);
    for (const dispose of secondTextureDisposes) expect(dispose).toHaveBeenCalledTimes(1);
    expect(renderer.restoreBase(mesh)).toBe(false);

    renderer.dispose();
    baseGeometry.dispose();
    baseMaterial.dispose();
    baseMap.dispose();
  });
});

describe("KTX2 replacement cancellation", () => {
  it("keeps the active high-resolution surface intact when its replacement is canceled", async () => {
    const parsed: THREE.CompressedTexture[] = [];
    for (let index = 0; index < 8; index++) {
      loaderState.parse.mockImplementationOnce((
        _buffer: ArrayBuffer,
        onLoad: (texture: THREE.CompressedTexture) => void
      ) => {
        const texture = new THREE.CompressedTexture([], 4, 4);
        vi.spyOn(texture, "dispose");
        parsed.push(texture);
        onLoad(texture);
      });
    }

    const renderer = new Ktx2PlanetSurfaceRenderer("/basis/");
    renderer.initialize({} as THREE.WebGLRenderer);
    const baseGeometry = new THREE.SphereGeometry(1, 8, 6);
    const baseMaterial = new THREE.MeshStandardMaterial();
    const baseMap = new THREE.Texture();
    baseMaterial.map = baseMap;
    const mesh = new THREE.Mesh(baseGeometry, baseMaterial);

    await renderer.apply(mesh, validTiles(), 0.001);
    const activeGeometry = mesh.userData.highSurfaceGeometry as THREE.BufferGeometry;
    const activeMaterials = mesh.userData.highSurfaceMaterials as THREE.Material[];
    const activeGeometryDispose = vi.spyOn(activeGeometry, "dispose");
    const activeMaterialDisposes = activeMaterials.map(material => vi.spyOn(material, "dispose"));

    const controller = new AbortController();
    loaderState.parse
      .mockImplementationOnce((
        _buffer: ArrayBuffer,
        onLoad: (texture: THREE.CompressedTexture) => void
      ) => {
        const texture = new THREE.CompressedTexture([], 4, 4);
        vi.spyOn(texture, "dispose");
        parsed.push(texture);
        onLoad(texture);
        controller.abort();
      })
      .mockImplementationOnce((
        _buffer: ArrayBuffer,
        onLoad: (texture: THREE.CompressedTexture) => void
      ) => {
        const texture = new THREE.CompressedTexture([], 4, 4);
        vi.spyOn(texture, "dispose");
        parsed.push(texture);
        onLoad(texture);
      });

    await expect(renderer.apply(mesh, validTiles(), 0.002, controller.signal))
      .rejects.toMatchObject({ name: "AbortError" });
    expect(mesh.geometry).toBe(activeGeometry);
    expect(mesh.material).toBe(activeMaterials);
    expect(activeGeometryDispose).not.toHaveBeenCalled();
    for (const dispose of activeMaterialDisposes) expect(dispose).not.toHaveBeenCalled();
    expect(parsed).toHaveLength(10);
    expect(parsed[8].dispose).toHaveBeenCalledTimes(1);
    expect(parsed[9].dispose).toHaveBeenCalledTimes(1);

    expect(renderer.restoreBase(mesh)).toBe(true);
    renderer.dispose();
    baseGeometry.dispose();
    baseMaterial.dispose();
    baseMap.dispose();
  });
});

describe("KTX2 apply failure cleanup", () => {
  it("disposes textures parsed before a later tile parse fails", async () => {
    const parsed: THREE.CompressedTexture[] = [];
    loaderState.parse
      .mockImplementationOnce((_buffer: ArrayBuffer, onLoad: (texture: THREE.CompressedTexture) => void) => {
        const texture = new THREE.CompressedTexture([], 4, 4);
        vi.spyOn(texture, "dispose");
        parsed.push(texture);
        onLoad(texture);
      })
      .mockImplementationOnce((_buffer: ArrayBuffer, _onLoad: (texture: THREE.CompressedTexture) => void, onError: (error: Error) => void) => {
        onError(new Error("simulated KTX2 parse failure"));
      });

    const renderer = new Ktx2PlanetSurfaceRenderer("/basis/");
    renderer.initialize({} as THREE.WebGLRenderer);
    const mesh = new THREE.Mesh(new THREE.SphereGeometry(1, 8, 6), new THREE.MeshStandardMaterial());

    await expect(renderer.apply(mesh, validTiles(), 0.001)).rejects.toThrow(/simulated KTX2 parse failure/);
    expect(parsed).toHaveLength(1);
    expect(parsed[0].dispose).toHaveBeenCalledTimes(1);
    expect(mesh.userData.highSurfaceGeometry).toBeUndefined();

    renderer.dispose();
    mesh.geometry.dispose();
    (mesh.material as THREE.Material).dispose();
  });

  it("rejects decoded tile dimensions that do not match metadata and disposes the texture", async () => {
    const texture = new THREE.CompressedTexture([], 2, 2);
    const heightTexture = new THREE.CompressedTexture([], 4, 4);
    const dispose = vi.spyOn(texture, "dispose");
    const heightDispose = vi.spyOn(heightTexture, "dispose");
    loaderState.parse
      .mockImplementationOnce((_buffer: ArrayBuffer, onLoad: (value: THREE.CompressedTexture) => void) => onLoad(texture))
      .mockImplementationOnce((_buffer: ArrayBuffer, onLoad: (value: THREE.CompressedTexture) => void) => onLoad(heightTexture));

    const renderer = new Ktx2PlanetSurfaceRenderer("/basis/");
    renderer.initialize({} as THREE.WebGLRenderer);
    const mesh = new THREE.Mesh(new THREE.SphereGeometry(1, 8, 6), new THREE.MeshStandardMaterial());

    await expect(renderer.apply(mesh, validTiles(), 0.001)).rejects.toThrow(/decoded to 2×2; expected 4×4/);
    expect(dispose).toHaveBeenCalledTimes(1);
    expect(heightDispose).toHaveBeenCalledTimes(1);
    expect(mesh.userData.highSurfaceGeometry).toBeUndefined();

    renderer.dispose();
    mesh.geometry.dispose();
    (mesh.material as THREE.Material).dispose();
  });

  it("disposes a parsed texture when cancellation arrives before geometry creation", async () => {
    const controller = new AbortController();
    const texture = new THREE.CompressedTexture([], 4, 4);
    const heightTexture = new THREE.CompressedTexture([], 4, 4);
    const dispose = vi.spyOn(texture, "dispose");
    const heightDispose = vi.spyOn(heightTexture, "dispose");
    loaderState.parse
      .mockImplementationOnce((_buffer: ArrayBuffer, onLoad: (value: THREE.CompressedTexture) => void) => {
        onLoad(texture);
        controller.abort();
      })
      .mockImplementationOnce((_buffer: ArrayBuffer, onLoad: (value: THREE.CompressedTexture) => void) => onLoad(heightTexture));

    const renderer = new Ktx2PlanetSurfaceRenderer("/basis/");
    renderer.initialize({} as THREE.WebGLRenderer);
    const mesh = new THREE.Mesh(new THREE.SphereGeometry(1, 8, 6), new THREE.MeshStandardMaterial());

    await expect(renderer.apply(mesh, validTiles(), 0.001, controller.signal))
      .rejects.toMatchObject({ name: "AbortError" });
    expect(dispose).toHaveBeenCalledTimes(1);
    expect(heightDispose).toHaveBeenCalledTimes(1);
    expect(mesh.userData.highSurfaceGeometry).toBeUndefined();

    renderer.dispose();
    mesh.geometry.dispose();
    (mesh.material as THREE.Material).dispose();
  });
});
