import * as THREE from "three";

interface CachedSurface {
  color: Blob;
  height: Blob;
  bytes: number;
}

/**
 * Compressed CPU-side cache for procedural planetary surfaces.
 * Color and grayscale height maps use high-quality lossy WebP.
 * GPU textures are recreated only while a body is inside its own SOI.
 */
export class CompressedSurfaceCache {
  private readonly entries = new Map<string, CachedSurface>();
  private readonly bitmaps = new Map<string, ImageBitmap[]>();
  private readonly decodedSizes = new Map<string, number>();
  private bytes = 0;
  private decodedBytes = 0;
  private clock = 0;
  private readonly lastUsed = new Map<string, number>();

  constructor(readonly maxBytes = 192 * 1024 * 1024) {}

  /** Compressed Blob bytes retained in RAM. */
  get sizeBytes(): number { return this.bytes; }
  /** Estimated decoded canvas/bitmap backing-store bytes for high-resolution surfaces. */
  get decodedSizeBytes(): number { return this.decodedBytes; }
  get count(): number { return this.entries.size; }
  has(id: string): boolean { return this.entries.has(id); }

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

    const previous = this.entries.get(id);
    if (previous) this.bytes -= previous.bytes;
    this.entries.set(id, { color: colorBlob, height: heightBlob, bytes });
    this.bytes += bytes;
    this.touch(id);
    this.trim(id);
    return this.entries.has(id);
  }

  async restore(id: string): Promise<{ color: THREE.CanvasTexture; height: THREE.CanvasTexture } | null> {
    const entry = this.entries.get(id);
    if (!entry) return null;
    this.touch(id);
    let colorBitmap: ImageBitmap | null = null;
    let heightBitmap: ImageBitmap | null = null;
    try {
      [colorBitmap, heightBitmap] = await Promise.all([
        createImageBitmap(entry.color),
        createImageBitmap(entry.height)
      ]);
      const color = this.makeTexture(colorBitmap, true);
      const height = this.makeTexture(heightBitmap, false);
      // A repeated restore must not leave an older decoded pair alive.
      this.releaseGpu(id);
      this.bitmaps.set(id, [colorBitmap, heightBitmap]);
      this.trackDecodedSource(id, (colorBitmap.width * colorBitmap.height + heightBitmap.width * heightBitmap.height) * 4);
      return { color, height };
    } catch (error) {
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
    const previous = this.decodedSizes.get(id) ?? 0;
    this.decodedSizes.set(id, bytes);
    this.decodedBytes += bytes - previous;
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
    while (this.bytes > this.maxBytes && this.entries.size > 0) {
      let oldestId: string | null = null;
      let oldest = Number.POSITIVE_INFINITY;
      for (const [id, entry] of this.entries) {
        if (id === protectedId) continue;
        const used = this.lastUsed.get(id) ?? 0;
        if (used < oldest) { oldest = used; oldestId = id; }
      }
      if (!oldestId) break;
      const removed = this.entries.get(oldestId);
      if (removed) this.bytes -= removed.bytes;
      this.entries.delete(oldestId);
      this.lastUsed.delete(oldestId);
    }
  }
}
