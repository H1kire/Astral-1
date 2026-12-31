import * as THREE from "three";
import { mergeGeometries } from "three/addons/utils/BufferGeometryUtils.js";
import type { SurfaceFamily } from "../texture-generator";
import type { OrbitalBody } from "../../physics";
import { AU } from "../../physics";

interface RustLodBuffers {
  positions: Float32Array;
  normals: Float32Array;
  uvs: Float32Array;
  indices: Uint32Array;
}
interface DesiredTile {
  key: string;
  cacheKey: string;
  face: number;
  depth: number;
  x: number;
  y: number;
  level: number;
  priority: number;
}
interface LodTransition {
  oldMesh: THREE.Mesh | null;
  newMesh: THREE.Mesh;
  elapsed: number;
}
interface LodEntry {
  id: string;
  parentId: string;
  radiusM: number;
  family: SurfaceFamily;
  seed: number;
  mesh: THREE.Mesh;
  material: THREE.Material;
  cache: Map<string, RustLodBuffers>;
  requested: Set<string>;
  desired: Map<string, DesiredTile>;
  renderedMesh: THREE.Mesh | null;
  builtSignature: string;
  transition: LodTransition | null;
  active: boolean;
  activeTileCount: number;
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
interface PendingRequest {
  resolve: (buffers: RustLodBuffers) => void;
  reject: (error: Error) => void;
}
interface QueuedRequest {
  id: number;
  ownerId: string;
  request: TileRequest;
  priority: number;
  resolve: PendingRequest["resolve"];
  reject: PendingRequest["reject"];
}

const MAX_TREE_DEPTH = 3;
const MAX_CACHED_TILES_PER_BODY = 256;
const TRANSITION_SECONDS = 0.24;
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
let activeRequestId: number | null = null;
const pending = new Map<number, PendingRequest>();
const requestQueue: QueuedRequest[] = [];
let generatedTileCount = 0;
let mergedBodyCount = 0;

function dispatchNextRequest(): void {
  if (!worker || activeRequestId !== null || requestQueue.length === 0) return;
  requestQueue.sort((a, b) => a.priority - b.priority || a.id - b.id);
  const next = requestQueue.shift()!;
  activeRequestId = next.id;
  pending.set(next.id, { resolve: next.resolve, reject: next.reject });
  worker.postMessage({ ...next.request, id: next.id });
}

export function initializeAstrLodWasm(): Promise<void> {
  if (!worker) {
    worker = new Worker(new URL("./worker.ts", import.meta.url), { type: "module", name: "astr-planet-lod" });
    worker.onmessage = (event: MessageEvent<TileResponse>) => {
      const id = event.data.id;
      const request = pending.get(id);
      pending.delete(id);
      if (activeRequestId === id) activeRequestId = null;
      if (request) {
        if (event.data.error || !event.data.buffers) request.reject(new Error(event.data.error ?? "ASTR tile worker returned no geometry."));
        else { generatedTileCount++; request.resolve(event.data.buffers); }
      }
      dispatchNextRequest();
    };
    worker.onerror = (event) => {
      const error = new Error(event.message || "ASTR tile worker failed.");
      for (const request of pending.values()) request.reject(error);
      for (const request of requestQueue) request.reject(error);
      pending.clear();
      requestQueue.length = 0;
      activeRequestId = null;
    };
  }
  return Promise.resolve();
}

function hashSeed(value: string): number {
  let hash = 2166136261;
  for (let i = 0; i < value.length; i++) { hash ^= value.charCodeAt(i); hash = Math.imul(hash, 16777619); }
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
/**
 * Repairs malformed worker normals before they reach MeshStandardMaterial.
 * Keep valid relief gradients, but guarantee finite, normalized, outward-facing
 * normals so a streamed LOD tile cannot turn black after a camera-driven rebuild.
 */
export function sanitizeLodNormals(positions: Float32Array, sourceNormals: Float32Array): Float32Array {
  const normals = new Float32Array(sourceNormals.length);
  const vertexCount = Math.min(Math.floor(positions.length / 3), Math.floor(sourceNormals.length / 3));
  for (let i = 0; i < vertexCount; i++) {
    const offset = i * 3;
    const px = positions[offset], py = positions[offset + 1], pz = positions[offset + 2];
    const radialLength = Math.hypot(px, py, pz);
    let nx = sourceNormals[offset], ny = sourceNormals[offset + 1], nz = sourceNormals[offset + 2];
    const normalLength = Math.hypot(nx, ny, nz);
    if (!Number.isFinite(radialLength) || radialLength < 1e-12) continue;
    if (!Number.isFinite(normalLength) || normalLength < 1e-8) {
      nx = px / radialLength; ny = py / radialLength; nz = pz / radialLength;
    } else {
      nx /= normalLength; ny /= normalLength; nz /= normalLength;
      if (px * nx + py * ny + pz * nz < 0) { nx = -nx; ny = -ny; nz = -nz; }
    }
    // Canonicalize signed zero so geometry buffers remain deterministic in tests and diagnostics.
    normals[offset] = nx === 0 ? 0 : nx;
    normals[offset + 1] = ny === 0 ? 0 : ny;
    normals[offset + 2] = nz === 0 ? 0 : nz;
  }
  return normals;
}

function makeGeometry(buffers: RustLodBuffers): THREE.BufferGeometry {
  const geometry = new THREE.BufferGeometry();
  geometry.setAttribute("position", new THREE.BufferAttribute(buffers.positions, 3));
  geometry.setAttribute("normal", new THREE.BufferAttribute(sanitizeLodNormals(buffers.positions, buffers.normals), 3));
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
export function selectTileDepth(altitudeToRadius: number): number {
  if (altitudeToRadius < 0.018) return 3;
  if (altitudeToRadius < 0.075) return 2;
  if (altitudeToRadius < 0.28) return 1;
  return 0;
}

/** Selects quadtree depth from projected patch size, measured in CSS pixels. */
export function selectTileDepthForScreenError(
  centerDistanceInRadii: number,
  focalLengthPixels: number,
  targetPatchPixels = 180,
): number {
  if (!Number.isFinite(centerDistanceInRadii) || !Number.isFinite(focalLengthPixels)
    || centerDistanceInRadii <= 0 || focalLengthPixels <= 0 || targetPatchPixels <= 0) return 0;
  for (let depth = 0; depth <= MAX_TREE_DEPTH; depth++) {
    const patchRadius = 1.35 / (1 << depth);
    const projectedDiameter = (2 * patchRadius * focalLengthPixels)
      / Math.max(centerDistanceInRadii, patchRadius);
    if (projectedDiameter <= targetPatchPixels) return depth;
  }
  return MAX_TREE_DEPTH;
}

/** Selects mesh resolution so projected grid cells stay near the target pixel size. */
export function selectPlanetLodLevelForScreenError(
  centerDistanceInRadii: number,
  focalLengthPixels: number,
  tileDepth: number,
  targetCellPixels = 3.5,
): number {
  if (!Number.isFinite(centerDistanceInRadii) || !Number.isFinite(focalLengthPixels)
    || centerDistanceInRadii <= 0 || focalLengthPixels <= 0 || targetCellPixels <= 0) return 0;
  const patchRadius = 1.35 / (1 << Math.max(0, Math.min(MAX_TREE_DEPTH, tileDepth)));
  const projectedDiameter = (2 * patchRadius * focalLengthPixels)
    / Math.max(centerDistanceInRadii, patchRadius);
  const baseGridCells = 8;
  return THREE.MathUtils.clamp(
    Math.ceil(Math.log2(Math.max(1, projectedDiameter / (baseGridCells * targetCellPixels)))),
    0,
    4,
  );
}

function tilesShareEdge(a: DesiredTile, b: DesiredTile): boolean {
  if (a.face !== b.face) return false;
  const scaleA = 1 << (MAX_TREE_DEPTH - a.depth);
  const scaleB = 1 << (MAX_TREE_DEPTH - b.depth);
  const ax0 = a.x * scaleA, ax1 = (a.x + 1) * scaleA;
  const ay0 = a.y * scaleA, ay1 = (a.y + 1) * scaleA;
  const bx0 = b.x * scaleB, bx1 = (b.x + 1) * scaleB;
  const by0 = b.y * scaleB, by1 = (b.y + 1) * scaleB;
  const verticalTouch = (ax1 === bx0 || bx1 === ax0) && Math.max(ay0, by0) < Math.min(ay1, by1);
  const horizontalTouch = (ay1 === by0 || by1 === ay0) && Math.max(ax0, bx0) < Math.min(ax1, bx1);
  return verticalTouch || horizontalTouch;
}
function tileKey(face: number, depth: number, x: number, y: number): string {
  return `${face}:${depth}:${x}:${y}`;
}
function tileDirection(face: number, x: number, y: number, grid: number): THREE.Vector3 {
  const basis = FACE_BASIS[face];
  const u = ((x + 0.5) / grid) * 2 - 1;
  const v = ((y + 0.5) / grid) * 2 - 1;
  return basis.normal.clone().addScaledVector(basis.u, u).addScaledVector(basis.v, v).normalize();
}
function requestTile(request: TileRequest, priority: number, ownerId: string): Promise<RustLodBuffers> {
  if (!worker) return Promise.reject(new Error("ASTR tile worker has not been initialized."));
  const id = nextRequestId++;
  return new Promise((resolve, reject) => {
    requestQueue.push({ id, ownerId, request, priority, resolve, reject });
  });
}
function materialOf(mesh: THREE.Mesh): THREE.Material {
  return Array.isArray(mesh.material) ? mesh.material[0] : mesh.material;
}
function setOpacity(mesh: THREE.Mesh, opacity: number): void {
  const material = materialOf(mesh);
  if ("opacity" in material) (material as THREE.Material & { opacity: number }).opacity = opacity;
}
function disposeMesh(mesh: THREE.Mesh): void {
  mesh.removeFromParent();
  mesh.geometry.dispose();
  const material = mesh.material;
  if (Array.isArray(material)) material.forEach((item) => item.dispose());
  else material.dispose();
}
/**
 * Clone the source surface for a streamed mesh.
 * The source material is hidden after the first completed transition; later
 * camera-driven LOD rebuilds must explicitly restore visibility on every clone.
 */
export function createLodMaterial(source: THREE.Material): THREE.Material {
  const material = source.clone();
  material.visible = true;
  material.side = THREE.DoubleSide;
  if ("transparent" in material) (material as THREE.Material & { transparent: boolean }).transparent = true;
  if ("depthWrite" in material) (material as THREE.Material & { depthWrite: boolean }).depthWrite = false;
  if ("opacity" in material) (material as THREE.Material & { opacity: number }).opacity = 0;
  return material;
}

function createMergedMesh(entry: LodEntry, tiles: DesiredTile[]): THREE.Mesh {
  const geometries: THREE.BufferGeometry[] = [];
  for (const tile of tiles) {
    const buffers = entry.cache.get(tile.cacheKey);
    if (buffers) geometries.push(makeGeometry(buffers));
  }
  const merged = mergeGeometries(geometries, false);
  for (const geometry of geometries) geometry.dispose();
  if (!merged) throw new Error(`Could not merge ASTR LOD geometry for ${entry.id}.`);
  merged.computeBoundingSphere();
  const material = createLodMaterial(entry.material);
  const mesh = new THREE.Mesh(merged, material);
  mesh.scale.setScalar(1.000015);
  mesh.frustumCulled = false;
  mesh.castShadow = true;
  mesh.receiveShadow = true;
  entry.mesh.add(mesh);
  return mesh;
}

/**
 * Adaptive cube-sphere quadtree streaming. Rust builds leaf patches in a module
 * Worker; the main thread prioritizes closest work, merges complete leaf sets into
 * one draw call per body, and cross-fades rebuilt surfaces. CPU buffers survive SOI exits.
 */
export class PlanetLodManager {
  private readonly entries = new Map<string, LodEntry>();
  private readonly cameraDirection = new THREE.Vector3();

  constructor(bodies: Array<{ body: OrbitalBody; mesh: THREE.Mesh; family: SurfaceFamily }>) {
    for (const { body, mesh, family } of bodies) {
      this.entries.set(body.id, {
        id: body.id, parentId: body.parentId, radiusM: body.radiusM, family,
        seed: hashSeed(body.id), mesh, material: materialOf(mesh), cache: new Map(),
        requested: new Set(), desired: new Map(), renderedMesh: null, builtSignature: "",
        transition: null, active: false, activeTileCount: 0,
      });
    }
  }

  update(
    cameraLocalPosition: THREE.Vector3,
    activePrimaryId: string | null,
    deltaSeconds = 1 / 60,
    viewportHeight = 720,
    verticalFovDegrees = 60,
  ): void {
    const focalLengthPixels = Math.max(1, viewportHeight) / (2 * Math.tan(THREE.MathUtils.degToRad(verticalFovDegrees) / 2));
    for (const entry of this.entries.values()) {
      this.advanceTransition(entry, deltaSeconds);
      const belongsToActiveSystem = activePrimaryId !== null
        && (entry.id === activePrimaryId || entry.parentId === activePrimaryId);
      if (!belongsToActiveSystem) { this.releaseGpuTiles(entry); continue; }

      const radiusScene = entry.radiusM / AU;
      const cameraOffset = this.cameraDirection.copy(cameraLocalPosition).sub(entry.mesh.position);
      const distanceInRadii = cameraOffset.length() / Math.max(radiusScene, 1e-20);
      if (!Number.isFinite(distanceInRadii) || distanceInRadii > 96) { this.releaseGpuTiles(entry); continue; }
      this.cameraDirection.copy(cameraOffset).normalize();
      entry.active = true;
      entry.desired.clear();

      const family = familyCode(entry.family);
      for (let face = 0; face < 6; face++) {
        this.collectLeaves(entry, face, 0, 0, 0, distanceInRadii, this.cameraDirection, family, focalLengthPixels);
      }
      this.balanceSameFaceNeighbors(entry, distanceInRadii, this.cameraDirection, family, focalLengthPixels);

      const leaves = [...entry.desired.values()].sort((a, b) => a.priority - b.priority);
      const desiredCacheKeys = new Set(leaves.map(tile => tile.cacheKey));
      for (let i = requestQueue.length - 1; i >= 0; i--) {
        const queued = requestQueue[i];
        if (queued.ownerId === entry.id && !desiredCacheKeys.has(queued.request.face + ":" + Math.log2(queued.request.tilesPerFace) + ":" + queued.request.tileX + ":" + queued.request.tileY + "@" + queued.request.level)) {
          requestQueue.splice(i, 1)[0].reject(new Error("ASTR LOD request superseded by camera movement."));
        }
      }
      for (const tile of leaves) {
        if (entry.cache.has(tile.cacheKey)) {
          const buffers = entry.cache.get(tile.cacheKey)!;
          entry.cache.delete(tile.cacheKey);
          entry.cache.set(tile.cacheKey, buffers);
          continue;
        }
        if (entry.requested.has(tile.cacheKey)) continue;
        entry.requested.add(tile.cacheKey);
        void requestTile({
          face: tile.face, level: tile.level, tileX: tile.x, tileY: tile.y,
          tilesPerFace: 1 << tile.depth, seed: entry.seed, family,
        }, tile.priority, entry.id).then((buffers) => {
          entry.requested.delete(tile.cacheKey);
          this.rememberTile(entry, tile.cacheKey, buffers);
        }).catch((error: unknown) => {
          entry.requested.delete(tile.cacheKey);
          console.error("ASTR tile generation failed:", error);
        });
      }

      const signature = leaves.map(tile => `${tile.cacheKey}@${tile.level}`).join("|");
      const ready = leaves.length > 0 && leaves.every(tile => entry.cache.has(tile.cacheKey));
      if (ready && signature !== entry.builtSignature && !entry.transition) {
        try {
          const nextMesh = createMergedMesh(entry, leaves);
          entry.transition = { oldMesh: entry.renderedMesh, newMesh: nextMesh, elapsed: 0 };
          entry.renderedMesh = nextMesh;
          entry.builtSignature = signature;
          entry.activeTileCount = leaves.length;
          mergedBodyCount++;
        } catch (error) {
          console.error("ASTR merged LOD build failed:", error);
        }
      }
      if (!entry.renderedMesh && !entry.transition) entry.material.visible = true;
    }
    dispatchNextRequest();
  }

  releaseAll(): void { for (const entry of this.entries.values()) this.releaseGpuTiles(entry); }
  getCachedBodyCount(): number {
    let count = 0;
    for (const entry of this.entries.values()) if (entry.cache.size > 0) count++;
    return count;
  }
  getActiveTileCount(): number {
    let count = 0;
    for (const entry of this.entries.values()) count += entry.activeTileCount;
    return count;
  }
  getPerformanceStats(): { activeBodies: number; activeTiles: number; cachedTiles: number; cachedBytes: number; estimatedGpuBytes: number; queuedRequests: number; generatedTiles: number; mergedBodies: number } {
    let activeBodies = 0, cachedTiles = 0, cachedBytes = 0, estimatedGpuBytes = 0;
    for (const entry of this.entries.values()) {
      if (entry.active) activeBodies++;
      cachedTiles += entry.cache.size;
      for (const buffers of entry.cache.values()) cachedBytes += buffers.positions.byteLength + buffers.normals.byteLength + buffers.uvs.byteLength + buffers.indices.byteLength;
      const meshes = [entry.renderedMesh, entry.transition?.oldMesh ?? null, entry.transition?.newMesh ?? null].filter((mesh): mesh is THREE.Mesh => mesh !== null);
      for (const mesh of new Set(meshes)) {
        for (const attribute of Object.values(mesh.geometry.attributes)) {
          const array = (attribute as THREE.BufferAttribute).array as ArrayLike<number> & { BYTES_PER_ELEMENT?: number };
          estimatedGpuBytes += array.length * (array.BYTES_PER_ELEMENT ?? 4);
        }
        if (mesh.geometry.index) estimatedGpuBytes += mesh.geometry.index.array.byteLength;
      }
    }
    return { activeBodies, activeTiles: this.getActiveTileCount(), cachedTiles, cachedBytes, estimatedGpuBytes, queuedRequests: requestQueue.length + (activeRequestId === null ? 0 : 1), generatedTiles: generatedTileCount, mergedBodies: mergedBodyCount };
  }

  private collectLeaves(
    entry: LodEntry, face: number, depth: number, x: number, y: number,
    distance: number, cameraDirection: THREE.Vector3, family: number,
    focalLengthPixels: number, minimumDepth = 0,
  ): void {
    const grid = 1 << depth;
    const direction = tileDirection(face, x, y, grid);
    const cosine = THREE.MathUtils.clamp(direction.dot(cameraDirection), -1, 1);
    const centerDistance = Math.sqrt(Math.max(0, distance * distance + 1 - 2 * distance * cosine));
    const angularRadius = 1.35 / grid;
    const closestAngle = Math.max(0, Math.acos(cosine) - angularRadius);
    const closestDistance = Math.sqrt(Math.max(0, distance * distance + 1 - 2 * distance * Math.cos(closestAngle)));
    const altitude = Math.max(0, closestDistance - 1);
    const distanceBasedDepth = selectTileDepth(altitude);
    const screenErrorDepth = selectTileDepthForScreenError(centerDistance, focalLengthPixels);
    const wantedDepth = family >= 3
      ? Math.min(2, Math.max(distanceBasedDepth, screenErrorDepth))
      : Math.max(distanceBasedDepth, screenErrorDepth);
    if (depth < Math.min(MAX_TREE_DEPTH, Math.max(wantedDepth, minimumDepth))) {
      this.collectLeaves(entry, face, depth + 1, x * 2, y * 2, distance, cameraDirection, family, focalLengthPixels);
      this.collectLeaves(entry, face, depth + 1, x * 2 + 1, y * 2, distance, cameraDirection, family, focalLengthPixels);
      this.collectLeaves(entry, face, depth + 1, x * 2, y * 2 + 1, distance, cameraDirection, family, focalLengthPixels);
      this.collectLeaves(entry, face, depth + 1, x * 2 + 1, y * 2 + 1, distance, cameraDirection, family, focalLengthPixels);
      return;
    }
    const distanceLevel = selectPlanetLodLevel(altitude + 0.12 / grid);
    const screenErrorLevel = selectPlanetLodLevelForScreenError(centerDistance, focalLengthPixels, depth);
    const level = Math.max(distanceLevel, screenErrorLevel);
    const key = tileKey(face, depth, x, y);
    const cacheKey = `${key}@${level}`;
    entry.desired.set(key, { key, cacheKey, face, depth, x, y, level, priority: Math.max(0, centerDistance - 1) });
  }

  private balanceSameFaceNeighbors(
    entry: LodEntry, distance: number, cameraDirection: THREE.Vector3,
    family: number, focalLengthPixels: number,
  ): void {
    // Keep adjacent leaves on a cube face within one quadtree level. Cube-face
    // boundaries retain inward skirts as their seam protection.
    for (let pass = 0; pass < MAX_TREE_DEPTH; pass++) {
      const leaves = [...entry.desired.values()];
      const split = new Set<string>();
      for (let i = 0; i < leaves.length; i++) {
        for (let j = i + 1; j < leaves.length; j++) {
          const a = leaves[i], b = leaves[j];
          if (Math.abs(a.depth - b.depth) <= 1 || !tilesShareEdge(a, b)) continue;
          split.add(a.depth < b.depth ? a.key : b.key);
        }
      }
      if (split.size === 0) break;
      for (const key of split) {
        const coarse = entry.desired.get(key);
        if (!coarse || coarse.depth >= MAX_TREE_DEPTH) continue;
        entry.desired.delete(key);
        this.collectLeaves(
          entry, coarse.face, coarse.depth, coarse.x, coarse.y,
          distance, cameraDirection, family, focalLengthPixels, coarse.depth + 1,
        );
      }
    }
  }

  private advanceTransition(entry: LodEntry, deltaSeconds: number): void {
    const transition = entry.transition;
    if (!transition) return;
    transition.elapsed = Math.min(TRANSITION_SECONDS, transition.elapsed + Math.max(0, deltaSeconds));
    const t = transition.elapsed / TRANSITION_SECONDS;
    setOpacity(transition.newMesh, t);
    if (transition.oldMesh) setOpacity(transition.oldMesh, 1 - t);
    if (t >= 1) {
      if (transition.oldMesh) disposeMesh(transition.oldMesh);
      setOpacity(transition.newMesh, 1);
      entry.material.visible = false;
      entry.transition = null;
    }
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
  private releaseGpuTiles(entry: LodEntry): void {
    if (!entry.active && !entry.renderedMesh && !entry.transition) return;
    entry.active = false;
    entry.desired.clear();
    for (let i = requestQueue.length - 1; i >= 0; i--) {
      if (requestQueue[i].ownerId === entry.id) {
        const [cancelled] = requestQueue.splice(i, 1);
        cancelled.reject(new Error("ASTR LOD request superseded after SOI exit."));
      }
    }
    if (entry.transition) {
      if (entry.transition.oldMesh) disposeMesh(entry.transition.oldMesh);
      disposeMesh(entry.transition.newMesh);
      entry.transition = null;
    } else if (entry.renderedMesh) disposeMesh(entry.renderedMesh);
    entry.renderedMesh = null;
    entry.builtSignature = "";
    entry.activeTileCount = 0;
    entry.material.visible = true;
  }
}
