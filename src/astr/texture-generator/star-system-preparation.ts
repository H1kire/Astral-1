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

export async function prepareStarSystemSurfaces(
  bodies: readonly OrbitalBody[],
  systemId: string,
  cache: CompressedSurfaceCache,
  onProgress: (progress: StarSystemPreparationProgress) => void
): Promise<{ completedBodies: number; reusedBodies: number }> {
  const storage = await cache.preparePersistentStorage();
  if (!storage.available) throw new Error("IndexedDB is unavailable. Enable browser storage and retry.");
  const ordered = [...bodies].sort((a, b) => {
    const priority = (id: string) => id === "earth" ? 0 : id === "mars" ? 1 : 2;
    return priority(a.id) - priority(b.id);
  });
  const controller = new AbortController();
  let completedBodies = 0;
  let reusedBodies = 0;
  for (let index = 0; index < ordered.length; index++) {
    const body = ordered[index];
    const resolution = body.id === "earth" || body.id === "mars" ? 8192 : 4096;
    const cacheId = systemId + ":" + body.id;
    if (await cache.hasPersistentKtx2(cacheId) || await cache.hasPersistentRasterized(cacheId)) {
      completedBodies++;
      reusedBodies++;
      onProgress({ bodyId: body.id, bodyName: body.name, bodyIndex: index + 1, bodyCount: ordered.length, resolution, percent: 100, completedBodies, reusedBodies });
      continue;
    }
    if (storage.budgetBytes < 16 * 1024 * 1024) {
      throw new Error("Insufficient browser storage for surface cache. Available budget: " + (storage.budgetBytes / 1048576).toFixed(0) + " MiB.");
    }
    const checkpoint = await cache.restoreRasterCheckpoint(cacheId, resolution);
    const tiles = await rasterizeKtx2PlanetSurface(
      body, resolution, controller.signal,
      progress => onProgress({
        bodyId: body.id, bodyName: body.name, bodyIndex: index + 1, bodyCount: ordered.length,
        resolution, percent: Math.floor(progress.completed / Math.max(1, progress.total) * 100),
        completedBodies, reusedBodies
      }),
      0, checkpoint, async saved => {
        const persisted = await cache.persistRasterCheckpoint(cacheId, saved);
        if (!persisted) console.warn("[Astral] Could not persist raster checkpoint for " + body.id + ".");
      },
      (systemId === "sol" ? body.id : systemId + ":" + body.id),
      32
    );
    const persisted = await cache.persistRasterized(cacheId, resolution, tiles);
    if (!persisted) {
      for (const tile of tiles) { tile.colorPng = new Uint8Array(); tile.heightPng = new Uint8Array(); }
      throw new Error("Could not persist rasterized surface for " + body.name + ". Free browser storage and retry.");
    }
    await cache.clearRasterCheckpoint(cacheId);
    const bytes = tiles.reduce((sum, tile) => sum + tile.colorPng.byteLength + tile.heightPng.byteLength, 0);
    for (const tile of tiles) { tile.colorPng = new Uint8Array(); tile.heightPng = new Uint8Array(); }
    completedBodies++;
    console.info("[Astral] Pre-game raster cache committed: " + body.id + " · " + resolution + "px · " + (bytes / 1048576).toFixed(1) + " MiB.");
  }
  for(const body of ordered){
    const cacheId=systemId+":"+body.id;
    if(!await cache.hasPersistentKtx2(cacheId)&&!await cache.hasPersistentRasterized(cacheId)){
      throw new Error("Browser storage quota is too small to retain every prepared surface. Missing: "+body.name+".");
    }
  }
  console.info("[Astral] Star system " + systemId + " rasterization ready: " + completedBodies + "/" + ordered.length + "; reused " + reusedBodies + " local caches.");
  return { completedBodies, reusedBodies };
}