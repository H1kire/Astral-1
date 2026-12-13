/**
 * PSFE — Stage 9B: lossless initial-state adapter for Astral-1's N-body engine.
 * Produces the same structural arrays as physics.ts NBodyState without importing
 * application/rendering code into the formation engine.
 */
import type { Vector3 } from "./encounter-dynamics";
import type { FinalizedPlanetarySystem } from "./system-finalization";

export interface FinalSatelliteOrbitInput {
  id: string;
  parentId: string;
  massKg: number;
  physicalRadiusM: number;
  semiMajorAxisM: number;
  eccentricity: number;
  inclinationRad?: number;
  ascendingNodeRad?: number;
  argumentOfPeriapsisRad?: number;
  meanAnomalyRad?: number;
}

export interface NBodyCompatibleState {
  ids: string[];
  masses: number[];
  positions: Vector3[];
  velocities: Vector3[];
}

export interface NBodyTransferSnapshot {
  state: NBodyCompatibleState;
  transferredAtAgeSeconds: number;
  bodyCount: number;
  satelliteCount: number;
  totalMassKg: number;
  barycentrePositionResidualM: number;
  barycentreVelocityResidualMPerSecond: number;
  includedBodyIds: readonly string[];
  excludedEjectedBodyIds: readonly string[];
  caveats: readonly string[];
}

const G = 6.6743e-11;

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${name} must be finite and positive.`);
  }
}
function finite(value: number, name: string): void {
  if (!Number.isFinite(value)) throw new RangeError(`${name} must be finite.`);
}
function add(a: Vector3, b: Vector3): Vector3 {
  return { x: a.x + b.x, y: a.y + b.y, z: a.z + b.z };
}
function subtract(a: Vector3, b: Vector3): Vector3 {
  return { x: a.x - b.x, y: a.y - b.y, z: a.z - b.z };
}
function scale(a: Vector3, factor: number): Vector3 {
  return { x: a.x * factor, y: a.y * factor, z: a.z * factor };
}
function magnitude(a: Vector3): number {
  return Math.hypot(a.x, a.y, a.z);
}
function hashPhase(id: string): number {
  let hash = 2166136261;
  for (let index = 0; index < id.length; index += 1) {
    hash ^= id.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return ((hash >>> 0) / 0x1_0000_0000) * 2 * Math.PI;
}
function solveEccentricAnomaly(meanAnomaly: number, eccentricity: number): number {
  const tau = 2 * Math.PI;
  const mean = ((meanAnomaly % tau) + tau) % tau;
  let anomaly = eccentricity < 0.8 ? mean : Math.PI;
  for (let iteration = 0; iteration < 64; iteration += 1) {
    const delta = (anomaly - eccentricity * Math.sin(anomaly) - mean) /
      (1 - eccentricity * Math.cos(anomaly));
    anomaly -= delta;
    if (Math.abs(delta) < 1e-13) return anomaly;
  }
  throw new RangeError("Satellite Kepler equation did not converge.");
}
function satelliteRelativeState(
  satellite: FinalSatelliteOrbitInput,
  parentMassKg: number
): { position: Vector3; velocity: Vector3 } {
  const inclination = satellite.inclinationRad ?? 0;
  const node = satellite.ascendingNodeRad ?? 0;
  const argument = satellite.argumentOfPeriapsisRad ?? 0;
  const meanAnomaly = satellite.meanAnomalyRad ?? hashPhase(satellite.id);
  const eccentricAnomaly = solveEccentricAnomaly(meanAnomaly, satellite.eccentricity);
  const a = satellite.semiMajorAxisM;
  const e = satellite.eccentricity;
  const root = Math.sqrt(1 - e * e);
  const x = a * (Math.cos(eccentricAnomaly) - e);
  const y = a * root * Math.sin(eccentricAnomaly);
  const mu = G * (parentMassKg + satellite.massKg);
  const meanMotion = Math.sqrt(mu / a ** 3);
  const eccentricAnomalyRate = meanMotion /
    (1 - e * Math.cos(eccentricAnomaly));
  const vx = -a * Math.sin(eccentricAnomaly) * eccentricAnomalyRate;
  const vy = a * root * Math.cos(eccentricAnomaly) * eccentricAnomalyRate;
  const co = Math.cos(node), so = Math.sin(node);
  const cw = Math.cos(argument), sw = Math.sin(argument);
  const ci = Math.cos(inclination), si = Math.sin(inclination);
  const rotate = (px: number, py: number): Vector3 => ({
    x: (co * cw - so * sw * ci) * px + (-co * sw - so * cw * ci) * py,
    y: sw * si * px + cw * si * py,
    z: (so * cw + co * sw * ci) * px + (-so * sw + co * cw * ci) * py
  });
  return { position: rotate(x, y), velocity: rotate(vx, vy) };
}

/**
 * Creates a drop-in NBodyState-shaped object. Planet/star Cartesian states
 * come directly from Stage 6. Satellite states are built relative to their
 * final parent, then the complete set is recentered to its barycentre.
 */
export function buildNBodyInitialState(
  system: FinalizedPlanetarySystem,
  satellites: readonly FinalSatelliteOrbitInput[] = []
): NBodyTransferSnapshot {
  const ids = new Set<string>(["star"]);
  const masses: number[] = [system.starState.massKg];
  const positions: Vector3[] = [{ ...system.starState.positionM }];
  const velocities: Vector3[] = [{ ...system.starState.velocityMPerSecond }];
  const parentById = new Map(system.planets.map(body => [body.id, body] as const));
  const positionById = new Map<string, Vector3>();
  const velocityById = new Map<string, Vector3>();
  for (const planet of system.planets) {
    if (ids.has(planet.id)) throw new RangeError(`Duplicate N-body body ID "${planet.id}".`);
    ids.add(planet.id);
    masses.push(planet.massKg);
    positions.push({ ...planet.barycentricPositionM });
    velocities.push({ ...planet.barycentricVelocityMPerSecond });
    positionById.set(planet.id, planet.barycentricPositionM);
    velocityById.set(planet.id, planet.barycentricVelocityMPerSecond);
  }

  for (const satellite of satellites) {
    if (!satellite.id.trim() || ids.has(satellite.id)) {
      throw new RangeError("N-body satellite IDs must be non-empty and unique.");
    }
    const parent = parentById.get(satellite.parentId);
    const parentPosition = positionById.get(satellite.parentId);
    const parentVelocity = velocityById.get(satellite.parentId);
    if (!parent || !parentPosition || !parentVelocity) {
      throw new RangeError(`Satellite "${satellite.id}" references an unknown bound parent "${satellite.parentId}".`);
    }
    positive(satellite.massKg, `${satellite.id}.massKg`);
    positive(satellite.physicalRadiusM, `${satellite.id}.physicalRadiusM`);
    positive(satellite.semiMajorAxisM, `${satellite.id}.semiMajorAxisM`);
    if (!Number.isFinite(satellite.eccentricity) ||
        satellite.eccentricity < 0 || satellite.eccentricity >= 1) {
      throw new RangeError(`${satellite.id}.eccentricity must be in [0, 1).`);
    }
    for (const [name, value] of [
      ["inclinationRad", satellite.inclinationRad],
      ["ascendingNodeRad", satellite.ascendingNodeRad],
      ["argumentOfPeriapsisRad", satellite.argumentOfPeriapsisRad],
      ["meanAnomalyRad", satellite.meanAnomalyRad]
    ] as const) {
      if (value !== undefined) finite(value, `${satellite.id}.${name}`);
    }
    const inclination = satellite.inclinationRad ?? 0;
    if (inclination < 0 || inclination > Math.PI) {
      throw new RangeError(`${satellite.id}.inclinationRad must be in [0, π].`);
    }
    const hillRadiusM = parent.orbital.semiMajorAxisM *
      Math.cbrt(parent.massKg / (3 * system.stellar.massKg));
    const stableOuterRadiusM = 0.4 * hillRadiusM;
    const pericenterM = satellite.semiMajorAxisM * (1 - satellite.eccentricity);
    const apocenterM = satellite.semiMajorAxisM * (1 + satellite.eccentricity);
    if (pericenterM <= parent.physicalRadiusM + satellite.physicalRadiusM) {
      throw new RangeError(`Satellite "${satellite.id}" intersects its parent.`);
    }
    if (apocenterM >= stableOuterRadiusM) {
      throw new RangeError(`Satellite "${satellite.id}" exceeds the first-order stable Hill boundary.`);
    }
    const relative = satelliteRelativeState(satellite, parent.massKg);
    ids.add(satellite.id);
    masses.push(satellite.massKg);
    positions.push(add(parentPosition, relative.position));
    velocities.push(add(parentVelocity, relative.velocity));
  }

  const totalMassKg = masses.reduce((sum, mass) => sum + mass, 0);
  let weightedPosition = { x: 0, y: 0, z: 0 };
  let weightedVelocity = { x: 0, y: 0, z: 0 };
  for (let index = 0; index < masses.length; index += 1) {
    weightedPosition = add(weightedPosition, scale(positions[index], masses[index]));
    weightedVelocity = add(weightedVelocity, scale(velocities[index], masses[index]));
  }
  const barycentrePosition = scale(weightedPosition, 1 / totalMassKg);
  const barycentreVelocity = scale(weightedVelocity, 1 / totalMassKg);
  const centredPositions = positions.map(position => subtract(position, barycentrePosition));
  const centredVelocities = velocities.map(velocity => subtract(velocity, barycentreVelocity));

  let positionResidual = { x: 0, y: 0, z: 0 };
  let velocityResidual = { x: 0, y: 0, z: 0 };
  for (let index = 0; index < masses.length; index += 1) {
    positionResidual = add(positionResidual, scale(centredPositions[index], masses[index]));
    velocityResidual = add(velocityResidual, scale(centredVelocities[index], masses[index]));
  }
  positionResidual = scale(positionResidual, 1 / totalMassKg);
  velocityResidual = scale(velocityResidual, 1 / totalMassKg);

  return Object.freeze({
    state: Object.freeze({
      ids: Object.freeze(ids.size === masses.length
        ? ["star", ...system.planets.map(body => body.id), ...satellites.map(body => body.id)]
        : [] ) as unknown as string[],
      masses: Object.freeze(masses),
      positions: Object.freeze(centredPositions.map(position => Object.freeze(position))),
      velocities: Object.freeze(centredVelocities.map(velocity => Object.freeze(velocity)))
    }),
    transferredAtAgeSeconds: system.endpointAgeSeconds,
    bodyCount: masses.length,
    satelliteCount: satellites.length,
    totalMassKg,
    barycentrePositionResidualM: magnitude(positionResidual),
    barycentreVelocityResidualMPerSecond: magnitude(velocityResidual),
    includedBodyIds: Object.freeze([...ids]),
    excludedEjectedBodyIds: Object.freeze(system.ejectedBodies.map(body => body.id)),
    caveats: Object.freeze([
      "The returned arrays are structurally compatible with Astral-1's NBodyState; the live engine is not mutated by this adapter.",
      "The adapter transfers the star and bound planets plus explicitly supplied satellites. Ejected and still-unbound bodies are kept in the finalization ledger but excluded from the bound-system seed.",
      "Satellite orbital phases omitted by the caller are deterministically derived from the satellite ID; this is reproducible, not a physically sampled phase.",
      "Statistical asteroid/comet reservoirs and unresolved ring/debris populations are not converted into individual N-body particles.",
      "The system is recentered after satellite insertion so the complete transferred mass has zero barycentric position and velocity."
    ])
  });
}
