/**
 * Compensates the solar source for the camera's viewing distance.
 * The PointLight still uses inverse-square decay; this is the renderer's
 * exposure adaptation so a planet remains readable when viewed up close
 * at Saturn/Neptune distances instead of becoming nearly black.
 */
export function viewAdjustedStellarIntensity(
  cameraDistanceAU: number,
  referenceIntensity = 1.25,
): number {
  if (!Number.isFinite(cameraDistanceAU) || cameraDistanceAU <= 0) return referenceIntensity;
  const adaptedDistance = Math.min(50, Math.max(1, cameraDistanceAU));
  return referenceIntensity * adaptedDistance * adaptedDistance;
}
