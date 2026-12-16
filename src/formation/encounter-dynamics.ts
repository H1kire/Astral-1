/**
 * PSFE — Stage 6B: direct gravitational encounter dynamics.
 * Resolves orbital scattering, physical collisions, mergers and stellar ejections.
 * Deterministic 3D Newtonian point-mass gravity with finite-radius collision checks.
 */
import { DISK_G } from "./disk-model";
import type { EmbryoBody } from "./embryo-collisions";

export interface EncounterBodyInput extends EmbryoBody {
  physicalRadiusM?: number;
  meanAnomalyRad?: number;
  ascendingNodeRad?: number;
  argumentOfPeriapsisRad?: number;
}

export interface EncounterDynamicsOptions {
  maximumTimeStepSeconds?: number;
  maximumSubsteps?: number;
  timestepSafetyFactor?: number;
  bulkDensityKgM3?: number;
  stellarRadiusM?: number;
  ejectionRadiusM?: number;
  encounterHillFactor?: number;
}

export interface EncounterEvent {
  type: "close-encounter" | "collision-merger" | "stellar-impact" | "ejection";
  elapsedTimeSeconds: number;
  bodyIds: readonly string[];
  resultingBodyId?: string;
  separationM?: number;
  relativeSpeedMPerSecond?: number;
  /** Physical pre-merger state exported for the downstream impact/debris solver. */
  impact?: {
    targetId: string;
    impactorId: string;
    targetMassKg: number;
    targetRadiusM: number;
    impactorMassKg: number;
    impactorRadiusM: number;
    relativeSpeedMps: number;
    impactParameterFraction: number;
    parentSemiMajorAxisM: number;
    stellarMassKg: number;
    disruptionSpecificEnergyJPerKg: number;
  };
}

export interface EncounterBodyResult {
  id: string;
  massKg: number;
  physicalRadiusM: number;
  positionM: Vector3;
  velocityMPerSecond: Vector3;
  semiMajorAxisM: number | null;
  eccentricity: number;
  inclinationRad: number;
  orbitalEnergyJPerKg: number;
  spinAngularMomentumKgM2PerSecond: Vector3;
  status: "bound" | "unbound";
}

export interface Vector3 {
  x: number;
  y: number;
  z: number;
}

export interface EncounterStarResult {
  id: "star";
  massKg: number;
  positionM: Vector3;
  velocityMPerSecond: Vector3;
  spinAngularMomentumKgM2PerSecond: Vector3;
}

export interface EncounterDynamicsSnapshot {
  elapsedTimeSeconds: number;
  /** Initial total gravitating mass before mergers, impacts or ejections. */
  initialTotalMassKg: number;
  starMassKg: number;
  /** Final barycentric stellar state required for lossless N-body handoff. */
  starState: EncounterStarResult;
  remainingBodies: readonly EncounterBodyResult[];
  ejectedBodies: readonly EncounterBodyResult[];
  events: readonly EncounterEvent[];
  collisionCount: number;
  mergerCount: number;
  stellarImpactCount: number;
  ejectionCount: number;
  closeEncounterCount: number;
  initialAngularMomentumKgM2PerSecond: Vector3;
  finalAccountedAngularMomentumKgM2PerSecond: Vector3;
  angularMomentumErrorKgM2PerSecond: number;
  substepCount: number;
}

interface MassiveBody {
  id: string;
  massKg: number;
  radiusM: number;
  position: Vector3;
  velocity: Vector3;
  spinAngularMomentum: Vector3;
}
const DEFAULTS = {
  maximumTimeStepSeconds: 1e6,
  maximumSubsteps: 20_000,
  timestepSafetyFactor: 0.04,
  bulkDensityKgM3: 3000,
  stellarRadiusM: 695_700_000,
  ejectionRadiusM: 100 * 149_597_870_700,
  encounterHillFactor: 3
} as const;

const add = (a: Vector3, b: Vector3): Vector3 => ({ x: a.x + b.x, y: a.y + b.y, z: a.z + b.z });
const subtract = (a: Vector3, b: Vector3): Vector3 => ({ x: a.x - b.x, y: a.y - b.y, z: a.z - b.z });
const scale = (a: Vector3, factor: number): Vector3 => ({ x: a.x * factor, y: a.y * factor, z: a.z * factor });
const magnitude = (a: Vector3): number => Math.hypot(a.x, a.y, a.z);
const dot = (a: Vector3, b: Vector3): number => a.x * b.x + a.y * b.y + a.z * b.z;
const cross = (a: Vector3, b: Vector3): Vector3 => ({
  x: a.y * b.z - a.z * b.y,
  y: a.z * b.x - a.x * b.z,
  z: a.x * b.y - a.y * b.x
});
function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be finite and positive.`);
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
  let anomaly = eccentricity < 0.8 ? meanAnomaly : Math.PI;
  for (let iteration = 0; iteration < 64; iteration += 1) {
    const delta = (anomaly - eccentricity * Math.sin(anomaly) - meanAnomaly) /
      (1 - eccentricity * Math.cos(anomaly));
    anomaly -= delta;
    if (Math.abs(delta) < 1e-13) return anomaly;
  }
  throw new RangeError("Encounter initial Kepler orbit did not converge.");
}
function orbitalState(
  body: EncounterBodyInput,
  stellarMassKg: number
): { position: Vector3; velocity: Vector3 } {
  const meanAnomaly = body.meanAnomalyRad ?? hashPhase(body.id);
  const node = body.ascendingNodeRad ?? 0;
  const argument = body.argumentOfPeriapsisRad ?? 0;
  const eccentricAnomaly = solveEccentricAnomaly(meanAnomaly, body.eccentricity);
  const a = body.semiMajorAxisM, e = body.eccentricity;
  const root = Math.sqrt(1 - e * e);
  const x = a * (Math.cos(eccentricAnomaly) - e);
  const y = a * root * Math.sin(eccentricAnomaly);
  const n = Math.sqrt(DISK_G * (stellarMassKg + body.massKg) / (a * a * a));
  const edot = n / (1 - e * Math.cos(eccentricAnomaly));
  const vx = -a * Math.sin(eccentricAnomaly) * edot;
  const vy = a * root * Math.cos(eccentricAnomaly) * edot;
  const co = Math.cos(node), so = Math.sin(node);
  const cw = Math.cos(argument), sw = Math.sin(argument);
  const ci = Math.cos(body.inclinationRad), si = Math.sin(body.inclinationRad);
  const transform = (px: number, py: number): Vector3 => ({
    x: (co * cw - so * sw * ci) * px + (-co * sw - so * cw * ci) * py,
    y: (sw * si) * px + (cw * si) * py,
    z: (so * cw + co * sw * ci) * px + (-so * sw + co * cw * ci) * py
  });
  return { position: transform(x, y), velocity: transform(vx, vy) };
}
function acceleration(bodies: readonly MassiveBody[]): Vector3[] {
  const output = bodies.map(() => ({ x: 0, y: 0, z: 0 }));
  for (let i = 0; i < bodies.length; i += 1) {
    for (let j = i + 1; j < bodies.length; j += 1) {
      const delta = subtract(bodies[j].position, bodies[i].position);
      const distance = magnitude(delta);
      if (distance <= 0) throw new RangeError("Encounter integration encountered coincident point masses.");
      const factor = DISK_G / (distance * distance * distance);
      output[i] = add(output[i], scale(delta, factor * bodies[j].massKg));
      output[j] = add(output[j], scale(delta, -factor * bodies[i].massKg));
    }
  }
  return output;
}
function angularMomentum(bodies: readonly MassiveBody[]): Vector3 {
  return bodies.reduce((sum, body) =>
    add(sum, add(
      scale(cross(body.position, body.velocity), body.massKg),
      body.spinAngularMomentum
    )),
  { x: 0, y: 0, z: 0 });
}
function pairAngularMomentum(first: MassiveBody, second: MassiveBody): Vector3 {
  return add(
    add(scale(cross(first.position, first.velocity), first.massKg), first.spinAngularMomentum),
    add(scale(cross(second.position, second.velocity), second.massKg), second.spinAngularMomentum)
  );
}
function centreOfMassState(a: MassiveBody, b: MassiveBody): { position: Vector3; velocity: Vector3 } {
  const mass = a.massKg + b.massKg;
  return {
    position: scale(add(scale(a.position, a.massKg), scale(b.position, b.massKg)), 1 / mass),
    velocity: scale(add(scale(a.velocity, a.massKg), scale(b.velocity, b.massKg)), 1 / mass)
  };
}
function relativeOrbit(body: MassiveBody, star: MassiveBody): {
  semiMajorAxisM: number | null; eccentricity: number; inclinationRad: number; energy: number; status: "bound" | "unbound";
} {
  const r = subtract(body.position, star.position);
  const v = subtract(body.velocity, star.velocity);
  const radius = magnitude(r);
  const mu = DISK_G * (star.massKg + body.massKg);
  const energy = dot(v, v) / 2 - mu / radius;
  const h = cross(r, v);
  const hMagnitude = magnitude(h);
  const vCrossH = cross(v, h);
  const eVector = subtract(scale(vCrossH, 1 / mu), scale(r, 1 / radius));
  const eccentricity = magnitude(eVector);
  return {
    semiMajorAxisM: energy < 0 ? -mu / (2 * energy) : null,
    eccentricity,
    // Astral-1 uses the XZ orbital plane; +Y is the north-pole axis.
    inclinationRad: hMagnitude > 0 ? Math.acos(Math.max(-1, Math.min(1, -h.y / hMagnitude))) : 0,
    energy,
    status: energy < 0 ? "bound" : "unbound"
  };
}
function resultBody(body: MassiveBody, star: MassiveBody): EncounterBodyResult {
  const orbit = relativeOrbit(body, star);
  return Object.freeze({
    id: body.id,
    massKg: body.massKg,
    physicalRadiusM: body.radiusM,
    positionM: Object.freeze({ ...body.position }),
    velocityMPerSecond: Object.freeze({ ...body.velocity }),
    ...orbit,
    orbitalEnergyJPerKg: orbit.energy,
    spinAngularMomentumKgM2PerSecond: Object.freeze({ ...body.spinAngularMomentum })
  });
}

/**
 * Integrates a star plus a bounded set of embryos using direct pairwise Newtonian
 * gravity. Deterministic orbital phases are derived from IDs unless explicitly
 * supplied. Close encounters are integrated; collisions merge bodies inelastically.
 */
export function resolveGravitationalEncounters(
  stellarMassKg: number,
  source: readonly EncounterBodyInput[],
  durationSeconds: number,
  options: EncounterDynamicsOptions = {}
): EncounterDynamicsSnapshot {
  positive(stellarMassKg, "stellarMassKg");
  positive(durationSeconds, "durationSeconds");
  if (source.length === 0) throw new RangeError("At least one encounter body is required.");
  const settings = { ...DEFAULTS, ...options };
  positive(settings.maximumTimeStepSeconds, "maximumTimeStepSeconds");
  positive(settings.maximumSubsteps, "maximumSubsteps");
  positive(settings.timestepSafetyFactor, "timestepSafetyFactor");
  positive(settings.bulkDensityKgM3, "bulkDensityKgM3");
  positive(settings.stellarRadiusM, "stellarRadiusM");
  positive(settings.ejectionRadiusM, "ejectionRadiusM");
  positive(settings.encounterHillFactor, "encounterHillFactor");
  if (!Number.isInteger(settings.maximumSubsteps)) throw new RangeError("maximumSubsteps must be an integer.");
  if (settings.timestepSafetyFactor > 0.2) throw new RangeError("timestepSafetyFactor must not exceed 0.2.");

  const ids = new Set<string>();
  const star: MassiveBody = {
    id: "star",
    massKg: stellarMassKg,
    radiusM: settings.stellarRadiusM,
    position: { x: 0, y: 0, z: 0 },
    velocity: { x: 0, y: 0, z: 0 },
    spinAngularMomentum: { x: 0, y: 0, z: 0 }
  };
  const bodies: MassiveBody[] = source.map((body, index) => {
    if (!body.id.trim() || ids.has(body.id) || body.id === "star") {
      throw new RangeError("Encounter body IDs must be non-empty, unique and must not be 'star'.");
    }
    ids.add(body.id);
    positive(body.massKg, `bodies[${index}].massKg`);
    positive(body.semiMajorAxisM, `bodies[${index}].semiMajorAxisM`);
    if (!Number.isFinite(body.eccentricity) || body.eccentricity < 0 || body.eccentricity >= 1) {
      throw new RangeError(`bodies[${index}].eccentricity must be in [0, 1).`);
    }
    if (!Number.isFinite(body.inclinationRad) || body.inclinationRad < 0 || body.inclinationRad >= Math.PI / 2) {
      throw new RangeError(`bodies[${index}].inclinationRad must be in [0, π/2).`);
    }
    for (const [name, value] of [
      ["meanAnomalyRad", body.meanAnomalyRad],
      ["ascendingNodeRad", body.ascendingNodeRad],
      ["argumentOfPeriapsisRad", body.argumentOfPeriapsisRad]
    ] as const) {
      if (value !== undefined && !Number.isFinite(value)) throw new RangeError(`bodies[${index}].${name} must be finite.`);
    }
    const radiusM = body.physicalRadiusM ??
      Math.cbrt(3 * body.massKg / (4 * Math.PI * settings.bulkDensityKgM3));
    positive(radiusM, `bodies[${index}].physicalRadiusM`);
    const orbit = orbitalState(body, stellarMassKg);
    return {
      id: body.id, massKg: body.massKg, radiusM,
      position: orbit.position, velocity: orbit.velocity,
      spinAngularMomentum: { x: 0, y: 0, z: 0 }
    };
  });

  let totalMass = star.massKg + bodies.reduce((sum, body) => sum + body.massKg, 0);
  let centre = { x: 0, y: 0, z: 0 }, momentum = { x: 0, y: 0, z: 0 };
  for (const body of bodies) {
    centre = add(centre, scale(body.position, body.massKg));
    momentum = add(momentum, scale(body.velocity, body.massKg));
  }
  centre = scale(centre, 1 / totalMass);
  momentum = scale(momentum, 1 / totalMass);
  star.position = scale(centre, -1);
  star.velocity = scale(momentum, -1);
  for (const body of bodies) {
    body.position = subtract(body.position, centre);
    body.velocity = subtract(body.velocity, momentum);
  }

  const active: MassiveBody[] = [star, ...bodies];
  const ejected: MassiveBody[] = [];
  const ejectedIds = new Set<string>();
  const events: EncounterEvent[] = [];
  const reportedPairs = new Set<string>();
  const initialAngularMomentum = angularMomentum(active);
  let elapsed = 0, steps = 0, collisionCount = 0, mergerCount = 0, stellarImpactCount = 0;
  let ejectionCount = 0, closeEncounterCount = 0;

  const resolveCollisions = (time: number): void => {
    let changed = true;
    while (changed) {
      changed = false;
      for (let i = 0; i < active.length; i += 1) {
        for (let j = i + 1; j < active.length; j += 1) {
          const first = active[i], second = active[j];
          const separation = magnitude(subtract(second.position, first.position));
          if (separation > first.radiusM + second.radiusM) continue;
          collisionCount += 1;
          const mergedState = centreOfMassState(first, second);
          const totalPairAngularMomentum = pairAngularMomentum(first, second);
          const mergedMass = first.massKg + second.massKg;
          const mergedSpin = subtract(
            totalPairAngularMomentum,
            scale(cross(mergedState.position, mergedState.velocity), mergedMass)
          );
          if (first.id === "star" || second.id === "star") {
            const planet = first.id === "star" ? second : first;
            const central = first.id === "star" ? first : second;
            central.massKg += planet.massKg;
            central.position = mergedState.position;
            central.velocity = mergedState.velocity;
            central.spinAngularMomentum = mergedSpin;
            active.splice(active.indexOf(planet), 1);
            stellarImpactCount += 1;
            events.push(Object.freeze({
              type: "stellar-impact", elapsedTimeSeconds: time,
              bodyIds: Object.freeze([planet.id, "star"]),
              resultingBodyId: "star", separationM: separation
            }));
          } else {
            const mergedId = [first.id, second.id].sort().join("+");
            const merged: MassiveBody = {
              id: mergedId,
              massKg: first.massKg + second.massKg,
              radiusM: Math.cbrt(first.radiusM ** 3 + second.radiusM ** 3),
              position: mergedState.position,
              velocity: mergedState.velocity,
              spinAngularMomentum: mergedSpin
            };
            active.splice(j, 1);
            active.splice(i, 1, merged);
            mergerCount += 1;
            const target = first.massKg >= second.massKg ? first : second;
            const impactor = target === first ? second : first;
            const relativePosition = subtract(second.position, first.position);
            const relativeVelocity = subtract(second.velocity, first.velocity);
            const relativeSpeedMps = magnitude(relativeVelocity);
            const impactParameterFraction = relativeSpeedMps > 0 && separation > 0
              ? Math.min(1, magnitude(cross(relativePosition, relativeVelocity)) /
                (separation * relativeSpeedMps))
              : 0;
            const combinedRadiusM = Math.cbrt(first.radiusM ** 3 + second.radiusM ** 3);
            const mergedOrbit = relativeOrbit({
              id: mergedId, massKg: mergedMass, radiusM: combinedRadiusM,
              position: mergedState.position, velocity: mergedState.velocity,
              spinAngularMomentum: mergedSpin
            }, active[0]);
            // Gravity-regime binding-energy proxy, not a material-calibrated Q*_RD law.
            const disruptionSpecificEnergyJPerKg =
              0.5 * DISK_G * mergedMass / combinedRadiusM;
            events.push(Object.freeze({
              type: "collision-merger", elapsedTimeSeconds: time,
              bodyIds: Object.freeze([first.id, second.id]),
              resultingBodyId: mergedId, separationM: separation,
              relativeSpeedMPerSecond: relativeSpeedMps,
              impact: Object.freeze({
                targetId: target.id, impactorId: impactor.id,
                targetMassKg: target.massKg, targetRadiusM: target.radiusM,
                impactorMassKg: impactor.massKg, impactorRadiusM: impactor.radiusM,
                relativeSpeedMps, impactParameterFraction,
                parentSemiMajorAxisM: mergedOrbit.semiMajorAxisM ?? Math.min(first.radiusM, second.radiusM),
                stellarMassKg: active[0].massKg,
                disruptionSpecificEnergyJPerKg
              })
            }));
          }
          changed = true;
          break;
        }
        if (changed) break;
      }
    }
  };

  resolveCollisions(0);
  while (elapsed < durationSeconds) {
    if (++steps > settings.maximumSubsteps) {
      throw new RangeError("Encounter integration exceeded maximumSubsteps; shorten the interval or increase the bound.");
    }
    let dt = Math.min(settings.maximumTimeStepSeconds, durationSeconds - elapsed);
    for (let i = 0; i < active.length; i += 1) {
      for (let j = i + 1; j < active.length; j += 1) {
        const separation = magnitude(subtract(active[j].position, active[i].position));
        const dynamicalTime = Math.sqrt(separation ** 3 /
          (DISK_G * (active[i].massKg + active[j].massKg)));
        dt = Math.min(dt, settings.timestepSafetyFactor * dynamicalTime);
      }
    }
    if (!Number.isFinite(dt) || dt <= 0) throw new RangeError("Encounter solver produced an invalid timestep.");

    const initialAcceleration = acceleration(active);
    for (let i = 0; i < active.length; i += 1) {
      active[i].velocity = add(active[i].velocity, scale(initialAcceleration[i], dt / 2));
      active[i].position = add(active[i].position, scale(active[i].velocity, dt));
    }
    elapsed = Math.min(durationSeconds, elapsed + dt);
    resolveCollisions(elapsed);

    const starNow = active[0];
    for (let i = 1; i < active.length; i += 1) {
      const body = active[i];
      const separation = magnitude(subtract(body.position, starNow.position));
      const orbit = relativeOrbit(body, starNow);
      const relativeVelocity = subtract(body.velocity, starNow.velocity);
      const radialVelocity = dot(relativeVelocity, subtract(body.position, starNow.position)) /
        Math.max(separation, 1);
      if (orbit.status === "unbound" && separation >= settings.ejectionRadiusM &&
          radialVelocity > 0 && !ejectedIds.has(body.id)) {
        // Keep the escaped body in the gravitational integration. It is removed
        // from the bound-planet output, but still contributes to momentum accounting.
        ejected.push(body);
        ejectedIds.add(body.id);
        events.push(Object.freeze({
          type: "ejection", elapsedTimeSeconds: elapsed,
          bodyIds: Object.freeze([body.id]), separationM: separation,
          relativeSpeedMPerSecond: magnitude(relativeVelocity)
        }));
        ejectionCount += 1;
      }
    }

    const currentAcceleration = acceleration(active);
    for (let i = 0; i < active.length; i += 1) {
      active[i].velocity = add(active[i].velocity, scale(currentAcceleration[i], dt / 2));
    }

    const central = active[0];
    for (let i = 1; i < active.length; i += 1) {
      for (let j = i + 1; j < active.length; j += 1) {
        const first = active[i], second = active[j];
        const distance = magnitude(subtract(second.position, first.position));
        const firstStarDistance = magnitude(subtract(first.position, central.position));
        const secondStarDistance = magnitude(subtract(second.position, central.position));
        const mutualHill = 0.5 * (firstStarDistance + secondStarDistance) *
          Math.cbrt((first.massKg + second.massKg) / (3 * central.massKg));
        const key = [first.id, second.id].sort().join("|");
        if (distance < settings.encounterHillFactor * mutualHill && !reportedPairs.has(key)) {
          reportedPairs.add(key);
          closeEncounterCount += 1;
          events.push(Object.freeze({
            type: "close-encounter", elapsedTimeSeconds: elapsed,
            bodyIds: Object.freeze([first.id, second.id]),
            separationM: distance,
            relativeSpeedMPerSecond: magnitude(subtract(first.velocity, second.velocity))
          }));
        }
      }
    }
  }

  const finalAngularMomentum = angularMomentum(active);
  const angularMomentumError = magnitude(subtract(finalAngularMomentum, initialAngularMomentum));
  const starFinal = active[0];
  const remainingBodies = active.slice(1).filter(body => !ejectedIds.has(body.id))
    .map(body => resultBody(body, starFinal));
  const ejectedBodies = ejected.map(body => resultBody(body, starFinal));
  return Object.freeze({
    elapsedTimeSeconds: durationSeconds,
    initialTotalMassKg: totalMass,
    starMassKg: starFinal.massKg,
    starState: Object.freeze({
      id: "star" as const,
      massKg: starFinal.massKg,
      positionM: Object.freeze({ ...starFinal.position }),
      velocityMPerSecond: Object.freeze({ ...starFinal.velocity }),
      spinAngularMomentumKgM2PerSecond: Object.freeze({ ...starFinal.spinAngularMomentum })
    }),
    remainingBodies: Object.freeze(remainingBodies),
    ejectedBodies: Object.freeze(ejectedBodies),
    events: Object.freeze(events),
    collisionCount,
    mergerCount,
    stellarImpactCount,
    ejectionCount,
    closeEncounterCount,
    initialAngularMomentumKgM2PerSecond: Object.freeze(initialAngularMomentum),
    finalAccountedAngularMomentumKgM2PerSecond: Object.freeze(finalAngularMomentum),
    angularMomentumErrorKgM2PerSecond: angularMomentumError,
    substepCount: steps
  });
}
