/**
 * Keeps direct stellar illumination stable around the current scene target.
 * Scene distances are expressed in AU, so the point-light source intensity is
 * compensated by the target's heliocentric distance while retaining inverse-square falloff.
 */
export function viewAdjustedStellarIntensity(
  targetDistanceFromStarAU: number,
  referenceIntensity = 4,
): number {
  if (!Number.isFinite(targetDistanceFromStarAU) || targetDistanceFromStarAU <= 0) return referenceIntensity;
  const adaptedDistance = Math.min(50, Math.max(1, targetDistanceFromStarAU));
  return referenceIntensity * adaptedDistance * adaptedDistance;
}
