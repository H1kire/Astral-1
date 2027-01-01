/**
 * Stable game-lighting values for an AU-scaled solar-system scene.
 *
 * Three.js point-light attenuation operates in scene units. Here one scene unit
 * is one astronomical unit, so physical inverse-square attenuation would require
 * a separately calibrated stellar luminosity and camera exposure. Until that
 * physically calibrated pipeline exists, use constant star illumination and
 * environment fill to keep every planet readable throughout the system.
 */
export const STELLAR_DIRECT_INTENSITY = 3.2;
export const STELLAR_HEMISPHERE_INTENSITY = 0.022;
export const STELLAR_AMBIENT_INTENSITY = 0.012;
