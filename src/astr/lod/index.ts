import * as THREE from "three";
import initAstrCore, { generate_lod_mesh } from "../wasm/pkg/astr_core.js";
import type { SurfaceFamily } from "../texture-generator";
import type { OrbitalBody } from "../../physics";
import { AU } from "../../physics";

interface RustLodBuffers {
  positions: Float32Array;
  normals: Float32Array;
  uvs: Float32Array;
  indices: Uint32Array;
}

interface LodEntry {
  id: string;
  parentId: string;
  radiusM: number;
  family: SurfaceFamily;
  seed: number;
  mesh: THREE.Mesh;
  baseGeometry: THREE.BufferGeometry;
  activeLevel: number | null;
  cache: Map<number, RustLodBuffers>;
}

let wasmReady: Promise<void> | null = null;

export function initializeAstrLodWasm(): Promise<void> {
  if (!wasmReady) wasmReady = initAstrCore().then(() => undefined);
  return wasmReady;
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

/**
 * Keeps high-detail geometry and its CPU buffers only for the active major-planet
 * Laplace SOI. Leaving that SOI releases GPU geometry but retains typed arrays in
 * ordinary JS RAM, so re-entry can rebuild GPU buffers without rerunning Rust.
 */
export class PlanetLodManager {
  private readonly entries = new Map<string, LodEntry>();

  constructor(bodies: Array<{ body: OrbitalBody; mesh: THREE.Mesh; family: SurfaceFamily }>) {
    for (const { body, mesh, family } of bodies) {
      this.entries.set(body.id, {
        id: body.id,
        parentId: body.parentId,
        radiusM: body.radiusM,
        family,
        seed: hashSeed(body.id),
        mesh,
        baseGeometry: mesh.geometry,
        activeLevel: null,
        cache: new Map(),
      });
    }
  }

  update(cameraLocalPosition: THREE.Vector3, activePrimaryId: string | null): void {
    for (const entry of this.entries.values()) {
      const belongsToActiveSystem = activePrimaryId !== null
        && (entry.id === activePrimaryId || entry.parentId === activePrimaryId);
      if (!belongsToActiveSystem) {
        this.releaseGpuGeometry(entry);
        continue;
      }

      const radiusScene = entry.radiusM / AU;
      const distanceScene = cameraLocalPosition.distanceTo(entry.mesh.position);
      const distanceInRadii = distanceScene / Math.max(radiusScene, 1e-20);
      if (!Number.isFinite(distanceInRadii) || distanceInRadii > 96) {
        this.releaseGpuGeometry(entry);
        continue;
      }

      const altitudeToRadius = Math.max(0, distanceInRadii - 1);
      const level = selectPlanetLodLevel(altitudeToRadius);
      if (entry.activeLevel === level) continue;

      const buffers = this.getBuffers(entry, level);
      const previous = entry.mesh.geometry;
      entry.mesh.geometry = makeGeometry(buffers);
      entry.activeLevel = level;
      if (previous !== entry.baseGeometry) previous.dispose();
    }
  }

  /** Releases every generated GPU geometry while preserving all CPU cache entries. */
  releaseAll(): void {
    for (const entry of this.entries.values()) this.releaseGpuGeometry(entry);
  }

  getCachedBodyCount(): number {
    let count = 0;
    for (const entry of this.entries.values()) if (entry.cache.size > 0) count++;
    return count;
  }

  private getBuffers(entry: LodEntry, level: number): RustLodBuffers {
    const cached = entry.cache.get(level);
    if (cached) return cached;
    const result = generate_lod_mesh(level, entry.seed, familyCode(entry.family)) as RustLodBuffers;
    if (!(result.positions instanceof Float32Array)
      || !(result.normals instanceof Float32Array)
      || !(result.uvs instanceof Float32Array)
      || !(result.indices instanceof Uint32Array)) {
      throw new Error("ASTR Rust LOD generator returned invalid typed-array buffers.");
    }
    const buffers: RustLodBuffers = result;
    entry.cache.set(level, buffers);
    return buffers;
  }

  private releaseGpuGeometry(entry: LodEntry): void {
    if (entry.activeLevel === null) return;
    const generated = entry.mesh.geometry;
    entry.mesh.geometry = entry.baseGeometry;
    entry.activeLevel = null;
    generated.dispose();
  }
}
