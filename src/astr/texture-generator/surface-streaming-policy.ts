export interface SurfaceViewMetrics {
  distanceM: number;
  soiRadiusM: number;
  alignment: number;
  projectedRadius: number;
  minimumProjectedRadius: number;
  onScreen: boolean;
}

/**
 * Shared admission policy for both starting and canceling a surface stream.
 * A small SOI multiplier provides hysteresis without changing the other
 * visibility requirements between the two paths.
 */
export function isSurfaceViewEligible(metrics: SurfaceViewMetrics, soiMultiplier = 1): boolean {
  return Number.isFinite(metrics.distanceM) &&
    Number.isFinite(metrics.soiRadiusM) &&
    Number.isFinite(metrics.alignment) &&
    Number.isFinite(metrics.projectedRadius) &&
    Number.isFinite(metrics.minimumProjectedRadius) &&
    metrics.distanceM <= metrics.soiRadiusM * soiMultiplier &&
    metrics.alignment > 0 &&
    metrics.projectedRadius >= metrics.minimumProjectedRadius &&
    metrics.onScreen;
}
