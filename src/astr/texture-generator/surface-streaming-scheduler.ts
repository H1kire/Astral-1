export interface SurfaceCandidatePriority {
  id?: string;
  body?: { id: string };
  alignment: number;
  projectedRadius: number;
}

/** Deterministic single-target priority ordering for visible SOI candidates. */
export function rankSurfaceCandidates<T extends SurfaceCandidatePriority>(candidates: readonly T[]): T[] {
  return [...candidates].sort((a, b) =>
    b.alignment - a.alignment ||
    b.projectedRadius - a.projectedRadius ||
    (a.id ?? a.body?.id ?? "").localeCompare(b.id ?? b.body?.id ?? "")
  );
}

export interface SurfaceStreamingTask {
  readonly bodyId: string;
  readonly controller: AbortController;
  readonly signal: AbortSignal;
}

/**
 * Owns the one active surface operation. Handles are identity-checked so a
 * late completion from an aborted task cannot clear a newer task's state.
 */
export class SurfaceStreamingTaskController {
  private active: SurfaceStreamingTask | null = null;

  get isBusy(): boolean { return this.active !== null; }
  get activeTask(): SurfaceStreamingTask | null { return this.active; }

  start(bodyId: string): SurfaceStreamingTask | null {
    if (this.active) return null;
    const controller = new AbortController();
    const task: SurfaceStreamingTask = { bodyId, controller, signal: controller.signal };
    this.active = task;
    return task;
  }

  cancel(): boolean {
    if (!this.active || this.active.signal.aborted) return false;
    this.active.controller.abort();
    return true;
  }

  finish(task: SurfaceStreamingTask): boolean {
    if (this.active !== task) return false;
    this.active = null;
    return true;
  }
}
