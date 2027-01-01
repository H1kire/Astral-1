import * as THREE from "three";

interface CachedSurface {
  color: Blob;
  height: Blob;
  bytes: number;
}

interface CachedKtx2Tile {
  x: number;
  y: number;
  width: number;
  height: number;
  column: number;
  row: number;
  color: Blob;
  heightMap: Blob;
}

interface CachedKtx2Surface {
  tiles: CachedKtx2Tile[];
  bytes: number;
}

export interface Ktx2SurfaceTileData {
  x: number;
  y: number;
  width: number;
  height: number;
  column: number;
  row: number;
  color: Uint8Array;
  heightMap: Uint8Array;
}

/** Validate the fixed 2×2 layout expected by the tiled planetary material. */
export function validateKtx2SurfaceTiles(tiles: readonly Ktx2SurfaceTileData[]): void {
  if (tiles.length !== 4) throw new RangeError("A KTX2 surface must contain exactly four tiles.");
  const first = tiles[0];
  if (!first || !Number.isSafeInteger(first.width) || first.width <= 0 || !Number.isSafeInteger(first.height) || first.height <= 0) throw new RangeError("KTX2 surface tile dimensions must be positive safe integers.");
  const seen = new Set<string>();
  for (const tile of tiles) {
    if (!Number.isSafeInteger(tile.column) || !Number.isSafeInteger(tile.row) || (tile.column !== 0 && tile.column !== 1) || (tile.row !== 0 && tile.row !== 1)) throw new RangeError("KTX2 surface tiles must use a 2×2 row/column layout.");
    const key = String(tile.column) + ":" + String(tile.row);
    if (seen.has(key)) throw new RangeError("KTX2 surface contains a duplicate tile coordinate.");
    seen.add(key);
    if (tile.width !== first.width || tile.height !== first.height || tile.x !== tile.column * first.width || tile.y !== tile.row * first.height) throw new RangeError("KTX2 surface tiles must have matching dimensions and contiguous coordinates.");
    if (!(tile.color instanceof Uint8Array) || tile.color.byteLength === 0 || !(tile.heightMap instanceof Uint8Array) || tile.heightMap.byteLength === 0) throw new RangeError("KTX2 color and height payloads must be non-empty byte arrays.");
  }
  if (seen.size !== 4) throw new RangeError("KTX2 surface is missing one or more tile coordinates.");
}
/**
 * Compressed CPU-side cache for procedural planetary surfaces.
 * It retains legacy WebP pairs and independent Basis Universal KTX2 tile pairs
 * under one shared LRU byte budget. GPU textures are recreated only while a
 * body is inside its own SOI.
 */
export class CompressedSurfaceCache {
  private readonly entries = new Map<string, CachedSurface>();
  private readonly ktx2Entries = new Map<string, CachedKtx2Surface>();
  private readonly bitmaps = new Map<string, ImageBitmap[]>();
  private readonly decodedSizes = new Map<string, number>();
  private bytes = 0;
  private decodedBytes = 0;
  private clock = 0;
  private readonly lastUsed = new Map<string, number>();

  constructor(readonly maxBytes = 192 * 1024 * 1024) {
    if (!Number.isSafeInteger(maxBytes) || maxBytes <= 0) {
      throw new RangeError("Surface cache budget must be a positive safe integer.");
    }
  }

  /** Compressed Blob bytes retained in RAM. */
  get sizeBytes(): number { return this.bytes; }
  /** Estimated decoded canvas/bitmap backing-store bytes for high-resolution surfaces. */
  get decodedSizeBytes(): number { return this.decodedBytes; }
  get count(): number { return this.entries.size + this.ktx2Entries.size; }
  has(id: string): boolean { return this.entries.has(id) || this.ktx2Entries.has(id); }
  hasKtx2(id: string): boolean { return this.ktx2Entries.has(id); }

  /** Store independently encoded KTX2 tiles under the same compressed RAM budget. */
  storeKtx2(id: string, tiles: readonly Ktx2SurfaceTileData[]): boolean {
    validateKtx2SurfaceTiles(tiles);
    // Check the complete payload before copying any tile bytes into Blob storage.
    const bytes = tiles.reduce((sum, tile) => sum + tile.color.byteLength + tile.heightMap.byteLength, 0);
    if (!Number.isSafeInteger(bytes) || bytes <= 0 || bytes > this.maxBytes) return false;
    const cachedTiles: CachedKtx2Tile[] = tiles.map(tile => ({
      x: tile.x,
      y: tile.y,
      width: tile.width,
      height: tile.height,
      column: tile.column,
      row: tile.row,
      color: new Blob([tile.color.slice().buffer as ArrayBuffer], { type: "image/ktx2" }),
      heightMap: new Blob([tile.heightMap.slice().buffer as ArrayBuffer], { type: "image/ktx2" })
    }));

    this.removeCompressedEntry(id);
    this.ktx2Entries.set(id, { tiles: cachedTiles, bytes });
    this.bytes += bytes;
    this.touch(id);
    this.trim(id);
    return this.ktx2Entries.has(id);
  }

  /** Return KTX2 tile payloads without decoding them into CPU bitmaps. */
  async restoreKtx2(id: string, signal?: AbortSignal): Promise<Ktx2SurfaceTileData[] | null> {
    const entry = this.ktx2Entries.get(id);
    if (!entry) return null;
    const throwIfAborted = () => {
      if (signal?.aborted) throw new DOMException("Surface cache restore aborted.", "AbortError");
    };
    this.touch(id);
    const restored: Ktx2SurfaceTileData[] = [];
    for (const tile of entry.tiles) {
      throwIfAborted();
      const colorBuffer = await tile.color.arrayBuffer();
      throwIfAborted();
      const heightBuffer = await tile.heightMap.arrayBuffer();
      throwIfAborted();
      restored.push({
        x: tile.x,
        y: tile.y,
        width: tile.width,
        height: tile.height,
        column: tile.column,
        row: tile.row,
        color: new Uint8Array(colorBuffer),
        heightMap: new Uint8Array(heightBuffer)
      });
    }
    throwIfAborted();
    return restored;
  }

  private removeCompressedEntry(id: string): void {
    const webp = this.entries.get(id);
    if (webp) {
      this.bytes -= webp.bytes;
      this.entries.delete(id);
    }
    const ktx2 = this.ktx2Entries.get(id);
    if (ktx2) {
      this.bytes -= ktx2.bytes;
      this.ktx2Entries.delete(id);
    }
    if (!this.entries.has(id) && !this.ktx2Entries.has(id)) this.lastUsed.delete(id);
  }

  async store(id: string, color: THREE.Texture, height: THREE.Texture): Promise<boolean> {
    const colorCanvas = color.image as HTMLCanvasElement | undefined;
    const heightCanvas = height.image as HTMLCanvasElement | undefined;
    if (!colorCanvas || !heightCanvas || typeof colorCanvas.toBlob !== "function" ||
        typeof heightCanvas.toBlob !== "function") return false;

    // Count active canvas backing stores even if compression later fails.
    this.trackDecodedSource(id, (colorCanvas.width * colorCanvas.height + heightCanvas.width * heightCanvas.height) * 4);
    // WebP keeps the CPU cache compact. The height map uses maximum quality to
    // minimize quantization artifacts in the terrain bump channel.
    const [colorBlob, heightBlob] = await Promise.all([
      this.encode(colorCanvas, "image/webp", 0.9),
      this.encode(heightCanvas, "image/webp", 1)
    ]);
    const bytes = colorBlob.size + heightBlob.size;
    if (bytes > this.maxBytes) return false;

    this.removeCompressedEntry(id);
    this.entries.set(id, { color: colorBlob, height: heightBlob, bytes });
    this.bytes += bytes;
    this.touch(id);
    this.trim(id);
    return this.entries.has(id);
  }

  async restore(id: string, signal?: AbortSignal): Promise<{ color: THREE.CanvasTexture; height: THREE.CanvasTexture } | null> {
    const entry = this.entries.get(id);
    if (!entry) return null;
    const throwIfAborted = () => {
      if (signal?.aborted) throw new DOMException("Surface cache restore aborted.", "AbortError");
    };
    this.touch(id);
    let colorBitmap: ImageBitmap | null = null;
    let heightBitmap: ImageBitmap | null = null;
    let colorTexture: THREE.CanvasTexture | null = null;
    let heightTexture: THREE.CanvasTexture | null = null;
    try {
      throwIfAborted();
      // Decode sequentially: if navigation cancels the first decode, do not
      // start allocating the second full-resolution bitmap.
      colorBitmap = await createImageBitmap(entry.color);
      throwIfAborted();
      heightBitmap = await createImageBitmap(entry.height);
      throwIfAborted();
      colorTexture = this.makeTexture(colorBitmap, true);
      heightTexture = this.makeTexture(heightBitmap, false);
      throwIfAborted();
      // A repeated restore must not leave an older decoded pair alive.
      this.releaseGpu(id);
      this.bitmaps.set(id, [colorBitmap, heightBitmap]);
      this.trackDecodedSource(id, (colorBitmap.width * colorBitmap.height + heightBitmap.width * heightBitmap.height) * 4);
      return { color: colorTexture, height: heightTexture };
    } catch (error) {
      colorTexture?.dispose();
      heightTexture?.dispose();
      colorBitmap?.close();
      heightBitmap?.close();
      throw error;
    }
  }

  releaseGpu(id: string): void {
    const images = this.bitmaps.get(id);
    if (images) {
      for (const bitmap of images) bitmap.close();
      this.bitmaps.delete(id);
    }
    const decodedSize = this.decodedSizes.get(id) ?? 0;
    this.decodedBytes = Math.max(0, this.decodedBytes - decodedSize);
    this.decodedSizes.delete(id);
  }

  private trackDecodedSource(id: string, bytes: number): void {
    if (!Number.isSafeInteger(bytes) || bytes < 0) {
      throw new RangeError("Decoded surface memory estimate must be a non-negative safe integer.");
    }
    const previous = this.decodedSizes.get(id) ?? 0;
    const nextTotal = this.decodedBytes + bytes - previous;
    if (!Number.isSafeInteger(nextTotal) || nextTotal < 0) {
      throw new RangeError("Decoded surface memory accounting exceeded the safe integer range.");
    }
    this.decodedSizes.set(id, bytes);
    this.decodedBytes = nextTotal;
  }

  private makeTexture(bitmap: ImageBitmap, colorData: boolean): THREE.CanvasTexture {
    const texture = new THREE.CanvasTexture(bitmap);
    texture.colorSpace = colorData ? THREE.LinearSRGBColorSpace : THREE.NoColorSpace;
    texture.wrapS = THREE.RepeatWrapping;
    texture.wrapT = THREE.ClampToEdgeWrapping;
    texture.anisotropy = 8;
    texture.generateMipmaps = true;
    texture.minFilter = THREE.LinearMipmapLinearFilter;
    texture.magFilter = THREE.LinearFilter;
    texture.needsUpdate = true;
    return texture;
  }

  private encode(canvas: HTMLCanvasElement, type: string, quality?: number): Promise<Blob> {
    return new Promise((resolve, reject) => {
      canvas.toBlob(blob => blob ? resolve(blob) : reject(new Error("Surface cache image encoding failed.")), type, quality);
    });
  }

  touch(id: string): void {
    this.lastUsed.set(id, ++this.clock);
  }

  private trim(protectedId: string): void {
    while (this.bytes > this.maxBytes && (this.entries.size + this.ktx2Entries.size) > 0) {
      let oldestId: string | null = null;
      let oldest = Number.POSITIVE_INFINITY;
      for (const id of [...this.entries.keys(), ...this.ktx2Entries.keys()]) {
        if (id === protectedId) continue;
        const used = this.lastUsed.get(id) ?? 0;
        if (used < oldest) { oldest = used; oldestId = id; }
      }
      if (!oldestId) break;
      this.removeCompressedEntry(oldestId);
      this.lastUsed.delete(oldestId);
    }
  }
}
