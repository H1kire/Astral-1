import * as THREE from "three";
import type { SurfaceFamily } from "../texture-generator";
import type { OrbitalBody } from "../../physics";
import { AU } from "../../physics";

interface RustLodBuffers {
  positions: Float32Array;
  normals: Float32Array;
  uvs: Float32Array;
  indices: Uint32Array;
}

interface LodTile {
  mesh: THREE.Mesh;
  level: number;
}

interface LodEntry {
  id: string;
  parentId: string;
  radiusM: number;
  family: SurfaceFamily;
  seed: number;
  mesh: THREE.Mesh;
  material: THREE.Material;
  tiles: Map<string, LodTile>;
  cache: Map<string, RustLodBuffers>;
  active: boolean;
  requested: Set<string>;
  desired: Map<string, number>;
}

interface TileRequest {
  face: number;
  level: number;
  tileX: number;
  tileY: number;
  tilesPerFace: number;
  seed: number;
  family: number;
}

interface TileResponse {
  id: number;
  buffers?: RustLodBuffers;
  error?: string;
}

const TILE_GRID = 2;
const MAX_CACHED_TILES_PER_BODY = 48;
const FACE_BASIS: Array<{ normal: THREE.Vector3; u: THREE.Vector3; v: THREE.Vector3 }> = [
  { normal: new THREE.Vector3(1, 0, 0), u: new THREE.Vector3(0, 0, -1), v: new THREE.Vector3(0, 1, 0) },
  { normal: new THREE.Vector3(-1, 0, 0), u: new THREE.Vector3(0, 0, 1), v: new THREE.Vector3(0, 1, 0) },
  { normal: new THREE.Vector3(0, 1, 0), u: new THREE.Vector3(1, 0, 0), v: new THREE.Vector3(0, 0, -1) },
  { normal: new THREE.Vector3(0, -1, 0), u: new THREE.Vector3(1, 0, 0), v: new THREE.Vector3(0, 0, 1) },
  { normal: new THREE.Vector3(0, 0, 1), u: new THREE.Vector3(1, 0, 0), v: new THREE.Vector3(0, 1, 0) },
  { normal: new THREE.Vector3(0, 0, -1), u: new THREE.Vector3(-1, 0, 0), v: new THREE.Vector3(0, 1, 0) },
];

let worker: Worker | null = null;
let nextRequestId = 1;
const pending = new Map<number, { resolve: (buffers: RustLodBuffers) => void; reject: (error: Error) => void }>();

export function initializeAstrLodWasm(): Promise<void> {
  if (!worker) {
    worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module", name: "astr-planet-lod" });
    worker.onmessage = (event: MessageEvent<TileResponse>) => {
      const request = pending.get(event.data.id);
      if (!request) return;
      pending.delete(event.data.id);
      if (event.data.error || !event.data.buffers) {
        request.reject(new Error(event.data.error ?? "ASTR tile worker returned no geometry."));
      } else {
        request.resolve(event.data.buffers);
      }
    };
    worker.onerror = (event) => {
      const error = new Error(event.message || "ASTR tile worker failed.");
      for (const request of pending.values()) request.reject(error);
      pending.clear();
    };
  }
  return Promise.resolve();
}

function hashSeed(value: string): number {
  let hash = 2166136261;
  for (let i = 0; i < value.length; i++) {
    hash ^= value.charCodeAt(i);
    hash = Math.imul(hash, 16777619);
  }
  return hash >>> 0;
}

function familyCode(family: SurfaceFamily): number {
  switch (family) {
    case "rocky": return 0;
    case "icy": return 1;
    case "oceanic": return 2;
    case "gas-giant": return 3;
    case "ice-giant": return 4;
  }
}

function makeGeometry(buffers: RustLodBuffers): THREE.BufferGeometry {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(buffers.positions, 3));
  geometry.setAttribute("normal", new THREE.BufferAttribute(buffers.normals, 3));
  geometry.setAttribute("uv", new THREE.BufferAttribute(buffers.uvs, 2));
  geometry.setIndex(new THREE.BufferAttribute(buffers.indices, 1));
  geometry.computeBoundingSphere();
  return geometry;
}

export function selectPlanetLodLevel(altitudeToRadius: number): number {
  if (altitudeToRadius < 0.012) return 4;
  if (altitudeToRadius < 0.045) return 3;
  if (altitudeToRadius < 0.16) return 2;
  if (altitudeToRadius < 0.55) return 1;
  return 0;
}

function tileKey(face: number, x: number, y: number): string {
  return `${face}:${x}:${y}`;
}

function tileDirection(face: number, x: number, y: number): THREE.Vector3 {
  const basis = FACE_BASIS[face];
  const u = ((x + 0.5) / TILE_GRID) * 2 - 1;
  const v = ((y + 0.5) / TILE_GRID) * 2 - 1;
  return basis.normal.clone().addScaledVector(basis.u, u).addScaledVector(basis.v, v).normalize();
}

function requestTile(request: TileRequest): Promise<RustLodBuffers> {
  if (!worker) return Promise.reject(new Error("ASTR tile worker has not been initialized."));
  const id = nextRequestId++;
  return new Promise((resolve, reject) => {
    pending.set(id, { resolve, reject });
    worker!.postMessage({ ...request, id });
  });
}

/**
 * Camera-local terrain streaming. Each cube face is split into four independently
 * selected tiles. Rust builds tile buffers in a module Worker; cached CPU arrays
 * survive SOI exits while GPU meshes are detached and disposed.
 */
export class PlanetLodManager {
  private readonly entries = new Map<string, LodEntry>();
  private readonly cameraDirection = new THREE.Vector3();
  private readonly tileCenter = new THREE.Vector3();

  constructor(bodies: Array<{ body: OrbitalBody; mesh: THREE.Mesh; family: SurfaceFamily }>) {
    for (const { body, mesh, family } of bodies) {
      const material = Array.isArray(mesh.material) ? mesh.material[0] : mesh.material;
      this.entries.set(body.id, {
        id: body.id,
        parentId: body.parentId,
        radiusM: body.radiusM,
        family,
        seed: hashSeed(body.id),
        mesh,
        material,
        tiles: new Map(),
        cache: new Map(),
        active: false,
        requested: new Set(),
        desired: new Map(),
      });
    }
  }

  update(cameraLocalPosition: THREE.Vector3, activePrimaryId: string | null): void {
    for (const entry of this.entries.values()) {
      const belongsToActiveSystem = activePrimaryId !== null
        && (entry.id === activePrimaryId || entry.parentId === activePrimaryId);
      if (!belongsToActiveSystem) {
        this.releaseGpuTiles(entry);
        continue;
      }

      const radiusScene = entry.radiusM / AU;
      const cameraOffset = this.cameraDirection.copy(cameraLocalPosition).sub(entry.mesh.position);
      const distanceInRadii = cameraOffset.length() / Math.max(radiusScene, 1e-20);
      if (!Number.isFinite(distanceInRadii) || distanceInRadii > 96) {
        this.releaseGpuTiles(entry);
        continue;
      }
      this.cameraDirection.copy(cameraOffset).normalize();
      entry.active = true;

      for (let face = 0; face < 6; face++) {
        for (let y = 0; y < TILE_GRID; y++) {
          for (let x = 0; x < TILE_GRID; x++) {
            const key = tileKey(face, x, y);
            const direction = tileDirection(face, x, y);
            const cosine = THREE.MathUtils.clamp(direction.dot(this.cameraDirection), -1, 1);
            const centerDistance = Math.sqrt(Math.max(0, distanceInRadii * distanceInRadii + 1 - 2 * distanceInRadii * cosine));
            const tileAltitude = Math.max(0, centerDistance - 1);
            const level = selectPlanetLodLevel(tileAltitude);
            entry.desired.set(key, level);
            const current = entry.tiles.get(key);
            if (current?.level === level) continue;
            const cacheKey = `${key}@${level}`;
            const cached = entry.cache.get(cacheKey);
            if (cached) {
              this.installTile(entry, key, level, cached);
            } else if (!entry.requested.has(cacheKey)) {
              entry.requested.add(cacheKey);
              void requestTile({
                face,
                level,
                tileX: x,
                tileY: y,
                tilesPerFace: TILE_GRID,
                seed: entry.seed,
                family: familyCode(entry.family),
              }).then((buffers) => {
                entry.requested.delete(cacheKey);
                this.rememberTile(entry, cacheKey, buffers);
                if (entry.active && entry.desired.get(key) === level) this.installTile(entry, key, level, buffers);
              }).catch((error: unknown) => {
                entry.requested.delete(cacheKey);
                console.error("ASTR tile generation failed:", error);
              });
            }
          }
        }
      }
    }
  }

  releaseAll(): void {
    for (const entry of this.entries.values()) this.releaseGpuTiles(entry);
  }

  getCachedBodyCount(): number {
    let count = 0;
    for (const entry of this.entries.values()) if (entry.cache.size > 0) count++;
    return count;
  }

  getActiveTileCount(): number {
    let count = 0;
    for (const entry of this.entries.values()) count += entry.tiles.size;
    return count;
  }

  private rememberTile(entry: LodEntry, key: string, buffers: RustLodBuffers): void {
    entry.cache.delete(key);
    entry.cache.set(key, buffers);
    while (entry.cache.size > MAX_CACHED_TILES_PER_BODY) {
      const oldest = entry.cache.keys().next().value as string | undefined;
      if (!oldest) break;
      entry.cache.delete(oldest);
    }
  }

  private installTile(entry: LodEntry, key: string, level: number, buffers: RustLodBuffers): void {
    const previous = entry.tiles.get(key);
    if (previous?.level === level) return;
    const geometry = makeGeometry(buffers);
    const material = entry.material.clone();
    material.visible = true;
    material.side = THREE.DoubleSide;
    const mesh = new THREE.Mesh(geometry, material);
    // A minute outward bias prevents z-fighting against the coarse fallback sphere.
    mesh.scale.setScalar(1.000015);
    mesh.frustumCulled = false;
    mesh.castShadow = true;
    mesh.receiveShadow = true;
    entry.mesh.add(mesh);
    if (previous) {
      entry.mesh.remove(previous.mesh);
      previous.mesh.geometry.dispose();
      const previousMaterial = previous.mesh.material;
      if (Array.isArray(previousMaterial)) previousMaterial.forEach((item) => item.dispose());
      else previousMaterial.dispose();
    }
    entry.tiles.set(key, { mesh, level });
    if (entry.tiles.size === 6 * TILE_GRID * TILE_GRID) entry.material.visible = false;
  }

  private releaseGpuTiles(entry: LodEntry): void {
    if (!entry.active && entry.tiles.size === 0) return;
    entry.active = false;
    entry.desired.clear();
    entry.material.visible = true;
    for (const tile of entry.tiles.values()) {
      entry.mesh.remove(tile.mesh);
      tile.mesh.geometry.dispose();
      const tileMaterial = tile.mesh.material;
      if (Array.isArray(tileMaterial)) tileMaterial.forEach((item) => item.dispose());
      else tileMaterial.dispose();
    }
    entry.tiles.clear();
  }
}
