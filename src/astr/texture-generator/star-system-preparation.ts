import type { OrbitalBody } from "../../physics";
import { rasterizeKtx2PlanetSurface } from "./index";
import type { CompressedSurfaceCache } from "./surface-cache";

export interface StarSystemPreparationProgress {
  bodyId: string;
  bodyName: string;
  bodyIndex: number;
  bodyCount: number;
  resolution: number;
  percent: number;
  completedBodies: number;
  reusedBodies: number;
}

const inFlightPreparations = new Map<string, Promise<boolean>>();

let backgroundPreparationPaused = true;
let backgroundPreparationWaiters: Array<() => void> = [];

/** Background prewarming yields to the active Laplace-SOI planet/moon pair. */
export function setBackgroundSurfacePreparationPaused(paused: boolean): void {
  if (backgroundPreparationPaused === paused) return;
  backgroundPreparationPaused = paused;
  if (!paused) {
    const waiters = backgroundPreparationWaiters;
    backgroundPreparationWaiters = [];
    for (const resume of waiters) resume();
  }
}

async function waitForBackgroundSurfacePreparation(): Promise<void> {
  while (backgroundPreparationPaused) {
    await new Promise<void>(resolve => backgroundPreparationWaiters.push(resolve));
  }
}

export async function prepareStarSystemSurface(
  body: OrbitalBody, systemId: string, cache: CompressedSurfaceCache,
  onProgress: (progress: StarSystemPreparationProgress) => void = () => undefined,
  bodyIndex = 1, bodyCount = 1, background = false
): Promise<boolean> {
  const resolution = body.id === "earth" || body.id === "mars" ? 8192 : 4096;
  const cacheId = systemId + ":" + body.id;
  const storage = await cache.preparePersistentStorage();
  if (!storage.available) throw new Error("IndexedDB is unavailable. Enable browser storage and retry.");
  if (await cache.hasPersistentSurface(cacheId)) {
    onProgress({ bodyId: body.id, bodyName: body.name, bodyIndex, bodyCount, resolution, percent: 100, completedBodies: 1, reusedBodies: 1 });
    return true;
  }
  const existing = inFlightPreparations.get(cacheId);
  if (existing) return existing;
  const task = (async (): Promise<boolean> => {
    if (storage.budgetBytes < 16 * 1024 * 1024) throw new Error("Insufficient browser storage for surface cache. Available budget: " + (storage.budgetBytes / 1048576).toFixed(0) + " MiB.");
    const checkpoint = await cache.restoreRasterCheckpoint(cacheId, resolution);
    const tiles = await rasterizeKtx2PlanetSurface(
      body, resolution, undefined,
      progress => onProgress({ bodyId: body.id, bodyName: body.name, bodyIndex, bodyCount, resolution,
        percent: Math.floor(progress.completed / Math.max(1, progress.total) * 100), completedBodies: 0, reusedBodies: 0 }),
      0, checkpoint, async saved => {
        const persisted = await cache.persistRasterCheckpoint(cacheId, saved);
        if (!persisted) console.warn("[Astral] Could not persist raster checkpoint for " + body.id + ".");
        if (background) await waitForBackgroundSurfacePreparation();
      }, (systemId === "sol" ? body.id : systemId + ":" + body.id), 32
    );
    try {
      const persisted = await cache.persistRasterized(cacheId, resolution, tiles);
      if (!persisted) throw new Error("Could not persist rasterized surface for " + body.name + ". Free browser storage and retry.");
      await cache.clearRasterCheckpoint(cacheId);
      const bytes = tiles.reduce((sum, tile) => sum + tile.colorPng.byteLength + tile.heightPng.byteLength, 0);
      console.info("[Astral] Pre-game raster cache committed: " + body.id + " · " + resolution + "px · " + (bytes / 1048576).toFixed(1) + " MiB.");
      return false;
    } finally {
      for (const tile of tiles) { tile.colorPng = new Uint8Array(); tile.heightPng = new Uint8Array(); }
    }
  })();
  inFlightPreparations.set(cacheId, task);
  try { return await task; }
  finally { if (inFlightPreparations.get(cacheId) === task) inFlightPreparations.delete(cacheId); }
}

export async function prepareStarSystemSurfaces(
  bodies: readonly OrbitalBody[], systemId: string, cache: CompressedSurfaceCache,
  onProgress: (progress: StarSystemPreparationProgress) => void
): Promise<{ completedBodies: number; reusedBodies: number }> {
  const ordered = [...bodies].sort((a, b) => {
    const priority = (id: string) => id === "earth" ? 0 : id === "mars" ? 1 : 2;
    return priority(a.id) - priority(b.id);
  });
  await cache.preparePersistentStorage();
  let nextIndex = 0, completedBodies = 0, reusedBodies = 0;
  const workerCount = Math.min(2, ordered.length);
  const worker = async (): Promise<void> => {
    while (true) {
      await waitForBackgroundSurfacePreparation();
      const index = nextIndex++;
      if (index >= ordered.length) return;
      const body = ordered[index];
      const reused = await prepareStarSystemSurface(body, systemId, cache, progress => {
        onProgress({ ...progress, completedBodies, reusedBodies });
      }, index + 1, ordered.length, true);
      completedBodies++;
      if (reused) reusedBodies++;
      onProgress({ bodyId: body.id, bodyName: body.name, bodyIndex: index + 1, bodyCount: ordered.length,
        resolution: body.id === "earth" || body.id === "mars" ? 8192 : 4096, percent: 100, completedBodies, reusedBodies });
    }
  };
  await Promise.all(Array.from({ length: workerCount }, () => worker()));
  for (const body of ordered) if (!await cache.hasPersistentSurface(systemId + ":" + body.id))
    throw new Error("Browser storage quota is too small to retain every prepared surface. Missing: " + body.name + ".");
  console.info("[Astral] Star system " + systemId + " rasterization ready: " + completedBodies + "/" + ordered.length + "; reused " + reusedBodies + " local caches; parallel raster workers " + workerCount + ".");
  return { completedBodies, reusedBodies };
}
