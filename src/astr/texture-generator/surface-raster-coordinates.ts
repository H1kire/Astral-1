/**
 * Maps raster pixel centers to the equirectangular sphere domain.
 * Using pixel centers avoids duplicated exact-pole rows and the 0/2π
 * longitude endpoint mismatch that can appear as torn edges on small bodies.
 */
export function equirectangularLongitudeAt(x: number, width: number): number {
  return ((x + 0.5) / width) * Math.PI * 2;
}

export function equirectangularLatitudeAt(y: number, height: number): number {
  return Math.PI * (0.5 - (y + 0.5) / height);
}
