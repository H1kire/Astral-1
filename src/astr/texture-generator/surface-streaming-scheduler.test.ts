import { describe, expect, it } from "vitest";
import { rankSurfaceCandidates, SurfaceStreamingTaskController } from "./surface-streaming-scheduler";

describe("surface streaming candidate priority", () => {
  it("prefers the body closest to the view axis, then apparent size", () => {
    const ranked = rankSurfaceCandidates([
      { id: "moon", alignment: 0.8, projectedRadius: 200 },
      { id: "earth", alignment: 0.95, projectedRadius: 100 },
      { id: "mars", alignment: 0.8, projectedRadius: 240 }
    ]);
    expect(ranked.map(candidate => candidate.id)).toEqual(["earth", "mars", "moon"]);
  });

  it("uses a stable id tie-break when view metrics are identical", () => {
    const ranked = rankSurfaceCandidates([
      { id: "zeta", alignment: 0.9, projectedRadius: 120 },
      { id: "alpha", alignment: 0.9, projectedRadius: 120 }
    ]);
    expect(ranked.map(candidate => candidate.id)).toEqual(["alpha", "zeta"]);
  });

  it("does not mutate the live candidate list", () => {
    const candidates = [
      { id: "b", alignment: 0.5, projectedRadius: 50 },
      { id: "a", alignment: 0.9, projectedRadius: 20 }
    ];
    rankSurfaceCandidates(candidates);
    expect(candidates.map(candidate => candidate.id)).toEqual(["b", "a"]);
  });
});

describe("SurfaceStreamingTaskController", () => {
  it("allows only one active task and exposes its cancellation signal", () => {
    const tasks = new SurfaceStreamingTaskController();
    const earth = tasks.start("earth");
    expect(earth).not.toBeNull();
    expect(tasks.isBusy).toBe(true);
    expect(tasks.activeTask?.bodyId).toBe("earth");
    expect(tasks.start("mars")).toBeNull();

    expect(tasks.cancel()).toBe(true);
    expect(earth!.signal.aborted).toBe(true);
    expect(tasks.cancel()).toBe(false);
  });

  it("does not let a stale completion clear a newer task", () => {
    const tasks = new SurfaceStreamingTaskController();
    const first = tasks.start("earth")!;
    expect(tasks.finish(first)).toBe(true);
    const second = tasks.start("mars")!;

    expect(tasks.finish(first)).toBe(false);
    expect(tasks.activeTask).toBe(second);
    expect(tasks.isBusy).toBe(true);
    expect(tasks.finish(second)).toBe(true);
    expect(tasks.isBusy).toBe(false);
  });

  it("keeps the task active after cancellation until cleanup finishes", () => {
    const tasks = new SurfaceStreamingTaskController();
    const task = tasks.start("earth")!;
    tasks.cancel();

    expect(tasks.isBusy).toBe(true);
    expect(tasks.start("mars")).toBeNull();
    expect(tasks.finish(task)).toBe(true);
    expect(tasks.start("mars")?.bodyId).toBe("mars");
  });
});
