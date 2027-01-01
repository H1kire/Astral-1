import { describe, expect, it, vi } from "vitest";
import { estimateSurfaceGpuBytes, SurfaceGpuBudget } from "./surface-gpu-budget";

describe("SurfaceGpuBudget", () => {
  it("accounts for registrations, replacements, touches and removals", () => {
    const budget = new SurfaceGpuBudget(100);
    budget.register("earth", 60);
    budget.register("mars", 30);
    expect(budget.usedBytes).toBe(90);
    budget.register("earth", 50);
    expect(budget.usedBytes).toBe(80);
    budget.touch("mars");
    expect(budget.remove("earth")).toBe(true);
    expect(budget.usedBytes).toBe(30);
    expect(budget.remove("earth")).toBe(false);
  });

  it("evicts least-recently-used entries until the next allocation fits", () => {
    const budget = new SurfaceGpuBudget(100);
    budget.register("earth", 40);
    budget.register("mars", 30);
    budget.register("venus", 20);
    budget.touch("earth");
    const evict = vi.fn((_id: string) => true);
    const result = budget.makeRoom("jupiter", 50, evict);
    expect(result).toEqual({ admitted: true, evictedIds: ["mars", "venus"] });
    expect(evict.mock.calls.map(([id]) => id)).toEqual(["mars", "venus"]);
    expect(budget.usedBytes).toBe(40);
  });

  it("never removes accounting when the caller cannot release a resource", () => {
    const budget = new SurfaceGpuBudget(100);
    budget.register("earth", 70);
    budget.register("mars", 20);
    const result = budget.makeRoom("jupiter", 40, () => false);
    expect(result.admitted).toBe(false);
    expect(budget.usedBytes).toBe(90);
    expect(budget.has("earth")).toBe(true);
    expect(budget.has("mars")).toBe(true);
  });

  it("continues to the next LRU candidate when one resource refuses eviction", () => {
    const budget = new SurfaceGpuBudget(100);
    budget.register("earth", 40);
    budget.register("mars", 30);
    budget.register("venus", 20);
    const evicted: string[] = [];
    const result = budget.makeRoom("jupiter", 50, id => {
      if (id === "earth") return false;
      evicted.push(id);
      return true;
    });

    expect(result).toEqual({ admitted: true, evictedIds: ["mars", "venus"] });
    expect(evicted).toEqual(["mars", "venus"]);
    expect(budget.has("earth")).toBe(true);
    expect(budget.has("mars")).toBe(false);
    expect(budget.has("venus")).toBe(false);
    expect(budget.usedBytes).toBe(40);
  });

  it("prevents direct registrations from violating the hard budget", () => {
    const budget = new SurfaceGpuBudget(100);
    budget.register("earth", 80);
    expect(() => budget.register("mars", 21)).toThrow(RangeError);
    expect(budget.usedBytes).toBe(80);
  });

  it("rejects a single allocation larger than the whole budget", () => {
    const budget = new SurfaceGpuBudget(100);
    budget.register("earth", 80);
    const evict = vi.fn(() => true);
    expect(budget.makeRoom("jupiter", 101, evict).admitted).toBe(false);
    expect(evict).not.toHaveBeenCalled();
    expect(budget.usedBytes).toBe(80);
  });

  it("estimates two RGBA maps with mip overhead and rejects invalid resolutions", () => {
    expect(estimateSurfaceGpuBytes(2048)).toBe(Math.ceil(2048 * 1024 * 8 * 4 / 3));
    expect(estimateSurfaceGpuBytes(8192)).toBeGreaterThan(estimateSurfaceGpuBytes(2048));
    expect(() => estimateSurfaceGpuBytes(0)).toThrow(RangeError);
  });
});
