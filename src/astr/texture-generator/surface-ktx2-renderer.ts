import * as THREE from "three";
import { KTX2Loader } from "three/addons/loaders/KTX2Loader.js";
import { validateKtx2SurfaceTiles, type Ktx2SurfaceTileData } from "./surface-cache";

const TILE_MATERIAL_COUNT = 4;

function toArrayBuffer(bytes: Uint8Array): ArrayBuffer {
  return bytes.buffer.slice(bytes.byteOffset, bytes.byteOffset + bytes.byteLength) as ArrayBuffer;
}

function parseKtx2(loader: KTX2Loader, bytes: Uint8Array): Promise<THREE.CompressedTexture> {
  return new Promise((resolve, reject) => {
    loader.parse(toArrayBuffer(bytes), resolve, reject);
  });
}

function validateParsedTileTexture(texture: THREE.CompressedTexture, tile: Ktx2SurfaceTileData, kind: "color" | "height"): void {
  const image = texture.image as { width?: number; height?: number } | undefined;
  if (image?.width !== tile.width || image?.height !== tile.height) {
    throw new Error(`KTX2 ${kind} tile ${tile.column},${tile.row} decoded to ${image?.width ?? "unknown"}×${image?.height ?? "unknown"}; expected ${tile.width}×${tile.height}.`);
  }
}

interface SurfaceVertex {
  u: number;
  v: number;
  position: [number, number, number];
  normal: [number, number, number];
}

function normalizeSurfaceNormal(normal: [number, number, number]): [number, number, number] {
  const length = Math.hypot(normal[0], normal[1], normal[2]);
  if (!Number.isFinite(length) || length < 1e-12) {
    throw new Error("KTX2 surface geometry contains an invalid interpolated normal.");
  }
  return [normal[0] / length, normal[1] / length, normal[2] / length];
}

function interpolateSurfaceVertex(a: SurfaceVertex, b: SurfaceVertex, t: number): SurfaceVertex {
  const normal = a.normal.map((value, i) => value + (b.normal[i] - value) * t) as [number, number, number];
  return {
    u: a.u + (b.u - a.u) * t,
    v: a.v + (b.v - a.v) * t,
    position: a.position.map((value, i) => value + (b.position[i] - value) * t) as [number, number, number],
    normal: normalizeSurfaceNormal(normal)
  };
}

function clipSurfacePolygon(
  polygon: SurfaceVertex[],
  axis: "u" | "v",
  boundary: number,
  keepGreater: boolean
): SurfaceVertex[] {
  if (polygon.length === 0) return [];
  const result: SurfaceVertex[] = [];
  const inside = (vertex: SurfaceVertex) => keepGreater ? vertex[axis] >= boundary - 1e-10 : vertex[axis] <= boundary + 1e-10;
  let previous = polygon[polygon.length - 1];
  let previousInside = inside(previous);
  for (const current of polygon) {
    const currentInside = inside(current);
    if (currentInside !== previousInside) {
      const denominator = current[axis] - previous[axis];
      if (Math.abs(denominator) > 1e-12) result.push(interpolateSurfaceVertex(previous, current, (boundary - previous[axis]) / denominator));
    }
    if (currentInside) result.push(current);
    previous = current;
    previousInside = currentInside;
  }
  return result;
}

function clipSurfaceTriangle(vertices: SurfaceVertex[], u0: number, v0: number): SurfaceVertex[] {
  let polygon = clipSurfacePolygon(vertices, "u", u0, true);
  polygon = clipSurfacePolygon(polygon, "u", u0 + 0.5, false);
  polygon = clipSurfacePolygon(polygon, "v", v0, true);
  polygon = clipSurfacePolygon(polygon, "v", v0 + 0.5, false);
  return polygon;
}

/**
 * Splits triangles at the 2×2 UV tile boundaries. Longitude seam triangles are
 * unwrapped and clipped into both edge tiles instead of being assigned by their
 * centroid (which incorrectly stretches them across the middle of the planet).
 */
export function createKtx2TiledGeometry(source: THREE.BufferGeometry): THREE.BufferGeometry {
  const geometry = source.index ? source.toNonIndexed() : source.clone();
  const position = geometry.getAttribute("position") as THREE.BufferAttribute;
  const normal = geometry.getAttribute("normal") as THREE.BufferAttribute;
  const uv = geometry.getAttribute("uv") as THREE.BufferAttribute;
  if (!position || !normal || !uv || position.count % 3 !== 0) {
    geometry.dispose();
    throw new Error("KTX2 surface tiling requires a triangle geometry with position, normal and UV attributes.");
  }

  const buckets: SurfaceVertex[][] = Array.from({ length: TILE_MATERIAL_COUNT }, () => []);
  for (let vertex = 0; vertex < position.count; vertex += 3) {
    const triangle: SurfaceVertex[] = [];
    for (let corner = 0; corner < 3; corner++) {
      const index = vertex + corner;
      const u = uv.getX(index);
      const v = uv.getY(index);
      const vertexPosition: [number, number, number] = [position.getX(index), position.getY(index), position.getZ(index)];
      const vertexNormal: [number, number, number] = [normal.getX(index), normal.getY(index), normal.getZ(index)];
      if (![u, v, ...vertexPosition, ...vertexNormal].every(Number.isFinite) ||
          u < -1e-6 || u > 1 + 1e-6 || v < -1e-6 || v > 1 + 1e-6) {
        geometry.dispose();
        throw new Error("KTX2 surface geometry contains non-finite values or UV coordinates outside the equirectangular domain.");
      }
      triangle.push({
        u: THREE.MathUtils.clamp(u, 0, 1),
        v: THREE.MathUtils.clamp(v, 0, 1),
        position: vertexPosition,
        normal: normalizeSurfaceNormal(vertexNormal)
      });
    }
    // SphereGeometry duplicates longitude vertices at U=0 and U=1. Move the
    // latter across the periodic seam so this triangle has a narrow UV span.
    const anchor = triangle[0].u;
    for (let i = 1; i < 3; i++) {
      while (triangle[i].u - anchor > 0.5) triangle[i].u -= 1;
      while (triangle[i].u - anchor < -0.5) triangle[i].u += 1;
    }

    for (const shift of [-1, 0, 1]) {
      const shifted = triangle.map(vertex => ({ ...vertex, u: vertex.u + shift }));
      for (let row = 0; row < 2; row++) {
        for (let column = 0; column < 2; column++) {
          // KTX2 compressed uploads cannot use flipY. The encoder flips each
          // PNG tile before compression, so source north (high V) belongs to
          // image row 0 and south (low V) belongs to image row 1.
          const sourceV0 = row === 0 ? 0.5 : 0;
          const polygon = clipSurfaceTriangle(shifted, column * 0.5, sourceV0);
          if (polygon.length < 3) continue;
          let twiceArea = 0;
          for (let i = 0; i < polygon.length; i++) {
            const a = polygon[i], b = polygon[(i + 1) % polygon.length];
            twiceArea += a.u * b.v - b.u * a.v;
          }
          if (Math.abs(twiceArea) < 1e-12) continue;
          const bucket = buckets[row * 2 + column];
          for (let i = 1; i < polygon.length - 1; i++) {
            for (const point of [polygon[0], polygon[i], polygon[i + 1]]) bucket.push(point);
          }
        }
      }
    }
  }

  const tiled = new THREE.BufferGeometry();
  const positions: number[] = [];
  const normals: number[] = [];
  const uvs: number[] = [];
  for (let tile = 0; tile < TILE_MATERIAL_COUNT; tile++) {
    const start = positions.length / 3;
    for (const vertex of buckets[tile]) {
      positions.push(...vertex.position);
      normals.push(...normalizeSurfaceNormal(vertex.normal));
      uvs.push(
        THREE.MathUtils.clamp((vertex.u - (tile % 2) * 0.5) * 2, 0, 1),
        THREE.MathUtils.clamp(tile < 2 ? (vertex.v - 0.5) * 2 : vertex.v * 2, 0, 1)
      );
    }
    const count = positions.length / 3 - start;
    if (count > 0) tiled.addGroup(start, count, tile);
  }
  tiled.setAttribute("position", new THREE.Float32BufferAttribute(positions, 3));
  tiled.setAttribute("normal", new THREE.Float32BufferAttribute(normals, 3));
  tiled.setAttribute("uv", new THREE.Float32BufferAttribute(uvs, 2));
  tiled.computeBoundingSphere();
  geometry.dispose();
  return tiled;
}

/** Restore the canonical fallback surface and dispose only resources owned by the KTX2 layer. */
export function restoreKtx2SurfaceBase(mesh: THREE.Mesh, forgetBase = false): boolean {
  const baseGeometry = mesh.userData.baseSurfaceGeometry as THREE.BufferGeometry | undefined;
  const baseMaterial = mesh.userData.baseSurfaceMaterial as THREE.Material | undefined;
  const highGeometry = mesh.userData.highSurfaceGeometry as THREE.BufferGeometry | undefined;
  const highMaterials = mesh.userData.highSurfaceMaterials as THREE.Material[] | undefined;
  if (!baseGeometry || !baseMaterial || !highGeometry || !highMaterials) return false;
  mesh.geometry = baseGeometry;
  mesh.material = baseMaterial;
  highGeometry.dispose();
  const ownedTextures = new Set<THREE.Texture>();
  const ownedMaterials = new Set<THREE.Material>(highMaterials);
  for (const material of highMaterials) {
    const standard = material as THREE.MeshStandardMaterial;
    if (standard.map) ownedTextures.add(standard.map);
    if (standard.bumpMap) ownedTextures.add(standard.bumpMap);
  }
  for (const texture of ownedTextures) texture.dispose();
  for (const material of ownedMaterials) material.dispose();
  delete mesh.userData.highSurfaceGeometry;
  delete mesh.userData.highSurfaceMaterials;
  mesh.userData.surfaceTextureResolution = 256;
  if (forgetBase) { delete mesh.userData.baseSurfaceGeometry; delete mesh.userData.baseSurfaceMaterial; }
  return true;
}

export class Ktx2PlanetSurfaceRenderer {
  private readonly loader: KTX2Loader;
  private initialized = false;
  private disposed = false;

  constructor(transcoderPath: string) {
    this.loader = new KTX2Loader();
    this.loader.setTranscoderPath(transcoderPath);
    this.loader.setWorkerLimit(2);
  }

  initialize(renderer: Parameters<KTX2Loader["detectSupport"]>[0]): void {
    if (this.disposed) throw new Error("KTX2 surface renderer has been disposed.");
    if (this.initialized) return;
    this.loader.detectSupport(renderer);
    this.initialized = true;
  }

  async apply(
    mesh: THREE.Mesh,
    tiles: readonly Ktx2SurfaceTileData[],
    bumpScale: number,
    signal?: AbortSignal,
    onProgress?: (completed: number, total: number) => void
  ): Promise<void> {
    const throwIfAborted = () => {
      if (signal?.aborted) throw new DOMException("Surface application aborted.", "AbortError");
    };
    throwIfAborted();
    if (!this.initialized) throw new Error("KTX2 surface renderer must be initialized after the graphics renderer.");
    validateKtx2SurfaceTiles(tiles);
    if (!Number.isFinite(bumpScale) || bumpScale < 0) throw new RangeError("KTX2 bump scale must be finite and non-negative.");

    const ordered = [...tiles].sort((a, b) => a.row - b.row || a.column - b.column);
    const parseStartedAt=performance.now();
    const textures: THREE.CompressedTexture[] = [];
    const materials: THREE.MeshStandardMaterial[] = [];
    let pendingGeometry: THREE.BufferGeometry | null = null;
    let committed = false;
    try {
      // Always clone the canonical fallback material, never a previous high-res tile.
      const currentMaterial = Array.isArray(mesh.material) ? mesh.material[0] : mesh.material;
      const original = (mesh.userData.baseSurfaceMaterial as THREE.Material | undefined) ?? currentMaterial;
      if (!(original instanceof THREE.MeshStandardMaterial)) {
        throw new Error("KTX2 planetary surfaces require a MeshStandardMaterial base.");
      }
      const baseMap = mesh.userData.baseSurfaceMap as THREE.Texture | undefined;
      const baseBumpMap = mesh.userData.baseSurfaceBumpMap as THREE.Texture | null | undefined;
      // Albedo textures already contain calibrated linear surface colors.
      // A neutral multiplier avoids a sepia/gray cast on fallback and KTX2 maps.
      original.color.setRGB(1, 1, 1);
      original.emissiveMap = null;
      if (baseMap) {
        original.map = baseMap;
        original.bumpMap = baseBumpMap ?? null;
      }
      let uploadedTiles = 0;
      for (const tile of ordered) {
        // KTX2Loader owns a two-worker transcoder pool. Parse the color and
        // height maps together so both workers can stay busy, but wait for
        // both outcomes before cleanup to avoid leaking a late texture.
        const [colorResult, heightResult] = await Promise.allSettled([
          parseKtx2(this.loader, tile.color),
          parseKtx2(this.loader, tile.heightMap)
        ]);
        if (colorResult.status === "fulfilled") textures.push(colorResult.value);
        if (heightResult.status === "fulfilled") textures.push(heightResult.value);
        if (colorResult.status === "rejected") throw colorResult.reason;
        if (heightResult.status === "rejected") throw heightResult.reason;
        const color = colorResult.value;
        const height = heightResult.value;
        throwIfAborted();
        validateParsedTileTexture(color, tile, "color");
        validateParsedTileTexture(height, tile, "height");
        // Source pixels are already linear RGB values (matching the existing CanvasTexture).
        color.colorSpace = THREE.LinearSRGBColorSpace;
        color.wrapS = THREE.ClampToEdgeWrapping;
        color.wrapT = THREE.ClampToEdgeWrapping;
        color.anisotropy = 8;
        height.colorSpace = THREE.NoColorSpace;
        height.wrapS = THREE.ClampToEdgeWrapping;
        height.wrapT = THREE.ClampToEdgeWrapping;
        height.anisotropy = 8;
        if (!color.isTexture || !height.isTexture) {
          throw new Error("KTX2 tile parser returned a non-Texture resource.");
        }
        // Construct a clean material instead of cloning the fallback. This
        // prevents stale optional texture bindings from a previous LOD/material
        // array from leaking into WebGPU's texture binding table.
        const material = new THREE.MeshStandardMaterial({
          color: original.color.clone(),
          roughness: original.roughness,
          metalness: original.metalness,
          map: color,
          bumpMap: height,
          bumpScale
        });
        material.name = "Astral KTX2 surface tile";
        material.needsUpdate = true;
        materials.push(material);
        onProgress?.(++uploadedTiles, ordered.length);
      }

      console.info("[Astral] KTX2 tile transcode complete: "+(ordered.length*2)+" maps · "+((performance.now()-parseStartedAt)/1000).toFixed(2)+" s.");
      throwIfAborted();
      const geometryStartedAt=performance.now();
      const sourceGeometry = (mesh.userData.baseSurfaceGeometry as THREE.BufferGeometry | undefined) ?? mesh.geometry;
      pendingGeometry = createKtx2TiledGeometry(sourceGeometry);
      console.info("[Astral] KTX2 tiled geometry build: "+((performance.now()-geometryStartedAt)/1000).toFixed(2)+" s.");
      throwIfAborted();
      const previousGeometry = mesh.userData.highSurfaceGeometry as THREE.BufferGeometry | undefined;
      const previousMaterials = mesh.userData.highSurfaceMaterials as THREE.Material[] | undefined;
      mesh.userData.baseSurfaceGeometry ??= sourceGeometry;
      mesh.userData.baseSurfaceMaterial ??= original;
      mesh.userData.highSurfaceGeometry = pendingGeometry;
      mesh.userData.highSurfaceMaterials = materials;
      mesh.geometry = pendingGeometry;
      mesh.material = materials;
      mesh.userData.surfaceTextureResolution = Math.max(...ordered.map(tile => tile.width * 2));
      pendingGeometry = null;
      committed = true;
      if (previousGeometry) previousGeometry.dispose();
      if (previousMaterials) {
        const oldTextures = new Set<THREE.Texture>();
        for (const previous of previousMaterials) {
          const standard = previous as THREE.MeshStandardMaterial;
          if (standard.map) oldTextures.add(standard.map);
          if (standard.bumpMap) oldTextures.add(standard.bumpMap);
        }
        for (const texture of oldTextures) texture.dispose();
        for (const previous of new Set(previousMaterials)) previous.dispose();
      }
    } catch (error) {
      if (!committed) {
        pendingGeometry?.dispose();
        for (const material of materials) material.dispose();
        for (const texture of textures) texture.dispose();
      }
      throw error;
    }
  }

  restoreBase(mesh: THREE.Mesh): boolean { return restoreKtx2SurfaceBase(mesh); }

  dispose(): void {
    if (this.disposed) return;
    this.loader.dispose();
    this.initialized = false;
    this.disposed = true;
  }}
