// J2000.0 planetary mean elements adapted from the former Cosmo-riders catalogue.
// Distances are SI internally. The compact secular elements are an approximation,
// not a live JPL Horizons ephemeris or a full N-body integration.
export const G = 6.67430e-11;
export const AU = 149_597_870_700;
export const DAY = 86_400;
export const SUN = Object.freeze({ id: "sun", name: "Солнце", massKg: 1.98847e30, radiusM: 695_700_000, rotationSeconds: 25.38 * DAY, axialTiltRad: 7.25 * Math.PI / 180, color: [1.0, 0.68, 0.28] });

const deg = (v) => v * Math.PI / 180;
function planet(id, name, massKg, radiusM, aAU, e, inclination, meanLongitude, perihelionLongitude, node, rotationDays, axialTilt, color, rings = false) {
  return Object.freeze({
    id, name, parentId: "sun", massKg, radiusM, rotationSeconds: rotationDays * DAY,
    axialTiltRad: deg(axialTilt), color, rings,
    aM: aAU * AU, e, inclinationRad: deg(inclination),
    nodeRad: deg(node), argumentRad: deg(perihelionLongitude - node),
    meanAnomalyRad: deg(meanLongitude - perihelionLongitude)
  });
}

export const PLANETS = Object.freeze([
  planet("mercury", "Меркурий", 3.3011e23, 2_439_700, .38709927, .20563593, 7.00497902, 252.25032350, 77.45779628, 48.33076593, 58.6462, .034, [.57,.58,.60]),
  planet("venus", "Венера", 4.8675e24, 6_051_800, .72333566, .00677672, 3.39467605, 181.97909950, 131.60246718, 76.67984255, 243.018, 177.36, [.83,.64,.39]),
  planet("earth", "Земля", 5.9722e24, 6_371_008.4, 1.00000011, .01671022, .00005, 100.46435, 102.94719, -11.26064, .99726968, 23.4393, [.24,.48,.88]),
  planet("mars", "Марс", 6.4171e23, 3_389_500, 1.52371034, .09339410, 1.84969142, -4.55343205, -23.94362959, 49.55953891, 1.02595676, 25.19, [.79,.31,.21]),
  planet("jupiter", "Юпитер", 1.8982e27, 69_911_000, 5.20288700, .04838624, 1.30439695, 34.39644051, 14.72847983, 100.47390909, .41354, 3.13, [.76,.53,.36]),
  planet("saturn", "Сатурн", 5.6834e26, 58_232_000, 9.53667594, .05386179, 2.48599187, 49.95424423, 92.59887831, 113.66242448, .44401, 26.73, [.79,.71,.52], true),
  planet("uranus", "Уран", 8.6810e25, 25_362_000, 19.18916464, .04725744, .77263783, 313.23810451, 170.95427630, 74.01692503, .71833, 97.77, [.43,.76,.79]),
  planet("neptune", "Нептун", 1.02413e26, 24_622_000, 30.06992276, .00859048, 1.77004347, 304.88003, 44.96476227, 131.78422574, .67125, 28.32, [.27,.40,.82])
]);

export function solveKepler(meanAnomaly, eccentricity, tolerance = 1e-13) {
  if (!Number.isFinite(meanAnomaly) || !Number.isFinite(eccentricity) || eccentricity < 0 || eccentricity >= 1) {
    throw new RangeError("Elliptic orbital elements require finite M and 0 <= e < 1.");
  }
  const tau = 2 * Math.PI;
  const M = ((meanAnomaly % tau) + tau) % tau;
  let E = eccentricity < .8 ? M : Math.PI;
  for (let i = 0; i < 64; i++) {
    const f = E - eccentricity * Math.sin(E) - M;
    const delta = f / (1 - eccentricity * Math.cos(E));
    E -= delta;
    if (Math.abs(delta) <= tolerance) return E;
  }
  throw new Error("Kepler equation did not converge.");
}

export function orbitalPosition(body, elapsedSeconds = 0) {
  const mu = G * (SUN.massKg + body.massKg);
  const n = Math.sqrt(mu / (body.aM ** 3));
  const E = solveKepler(body.meanAnomalyRad + n * elapsedSeconds, body.e);
  const x = body.aM * (Math.cos(E) - body.e);
  const y = body.aM * Math.sqrt(1 - body.e ** 2) * Math.sin(E);
  const co = Math.cos(body.nodeRad), so = Math.sin(body.nodeRad);
  const cw = Math.cos(body.argumentRad), sw = Math.sin(body.argumentRad);
  const ci = Math.cos(body.inclinationRad), si = Math.sin(body.inclinationRad);
  const X = (co*cw - so*sw*ci)*x + (-co*sw - so*cw*ci)*y;
  const Y = (sw*si)*x + (cw*si)*y;
  const Z = (so*cw + co*sw*ci)*x + (-so*sw + co*cw*ci)*y;
  // Convert ecliptic Z-up coordinates to the renderer's Y-up coordinates.
  return [X, Z, -Y];
}

export function orbitalPeriodSeconds(body) {
  return 2 * Math.PI * Math.sqrt(body.aM ** 3 / (G * (SUN.massKg + body.massKg)));
}
