export interface SurfaceGpuEntry {
  id: string;
  bytes: number;
  lastUsed: number;
}

export interface SurfaceGpuAdmission {
  admitted: boolean;
  evictedIds: string[];
}

/**
 * Conservative GPU residency accounting for high-resolution planetary surfaces.
 * Eviction is transactional: an entry is removed from accounting only after
 * the caller confirms that its GPU resources were actually downgraded.
 */
export class SurfaceGpuBudget {
  private readonly entries = new Map<string, SurfaceGpuEntry>();
  private clock = 0;
  private used = 0;

  constructor(readonly maxBytes: number) {
    if (!Number.isSafeInteger(maxBytes) || maxBytes <= 0) {
      throw new RangeError("GPU surface budget must be a positive safe integer.");
    }
  }

  get usedBytes(): number { return this.used; }
  get count(): number { return this.entries.size; }
  has(id: string): boolean { return this.entries.has(id); }

  register(id: string, bytes: number): void {
    this.validateBytes(bytes);
    const previous = this.entries.get(id);
    const nextUsed = this.used - (previous?.bytes ?? 0) + bytes;
    if (nextUsed > this.maxBytes) {
      throw new RangeError("GPU surface registration would exceed the configured budget.");
    }
    this.entries.set(id, { id, bytes, lastUsed: ++this.clock });
    this.used = nextUsed;
  }

  touch(id: string): void {
    const entry = this.entries.get(id);
    if (entry) entry.lastUsed = ++this.clock;
  }

  remove(id: string): boolean {
    const entry = this.entries.get(id);
    if (!entry) return false;
    this.entries.delete(id);
    this.used = Math.max(0, this.used - entry.bytes);
    return true;
  }

  /** Make room without ever exceeding the budget; failed evictions remain accounted. */
  makeRoom(
    protectedId: string,
    requiredBytes: number,
    evict: (id: string) => boolean
  ): SurfaceGpuAdmission {
    this.validateBytes(requiredBytes);
    if (requiredBytes > this.maxBytes) return { admitted: false, evictedIds: [] };

    const evictedIds: string[] = [];
    const attempted = new Set<string>();
    while (this.used + requiredBytes > this.maxBytes) {
      const candidate = [...this.entries.values()]
        .filter(entry => entry.id !== protectedId && !attempted.has(entry.id))
        .sort((a, b) => a.lastUsed - b.lastUsed)[0];
      if (!candidate) return { admitted: false, evictedIds };
      attempted.add(candidate.id);
      if (!evict(candidate.id)) continue;
      this.remove(candidate.id);
      evictedIds.push(candidate.id);
    }
    return { admitted: true, evictedIds };
  }

  private validateBytes(bytes: number): void {
    if (!Number.isSafeInteger(bytes) || bytes <= 0) {
      throw new RangeError("GPU surface allocation must be a positive safe integer.");
    }
  }
}

export function estimateSurfaceGpuBytes(resolution: number): number {
  if (!Number.isSafeInteger(resolution) || resolution <= 0) {
    throw new RangeError("Surface resolution must be a positive safe integer.");
  }
  // Two RGBA maps (albedo + height) plus a complete mip chain (~4/3).
  return Math.ceil(resolution * (resolution / 2) * 4 * 2 * (4 / 3));
}
