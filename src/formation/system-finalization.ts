/**
 * PSFE — Stage 9A: final system assembly and dynamical audit.
 * Converts the final Stage 6 encounter state plus Stage 5/7 physical outputs
 * into a renderer-independent, epoch-stamped system record.
 */
import type {
  EncounterBodyResult,
  EncounterDynamicsSnapshot,
  EncounterEvent,
  EncounterStarResult,
  Vector3
} from "./encounter-dynamics";
import type { PlanetClassificationResult } from "./planet-classification";
import type { InteriorModelSnapshot } from "./interior-model";
import type { AtmosphereEvolutionSnapshot } from "./atmosphere-evolution";
import type { PlanetaryThermalEvolutionSnapshot } from "./planetary-thermal-evolution";
import type { SmallBodyReservoirSnapshot } from "./small-body-reservoir";
import type { StellarEvolutionSnapshot } from "./stellar-evolution";
import type { CelestialBodyStructureSnapshot } from "./celestial-body-structure";

export type StellarEvolutionState =
  | "main-sequence"
  | "subgiant"
  | "giant"
  | "supergiant"
  | "white-dwarf"
  | "neutron-star"
  | "black-hole";

export interface FinalStellarInput {
  id: "star";
  name: string;
  massKg: number;
  radiusM: number;
  luminosityW: number;
  ageSeconds: number;
  evolutionState: StellarEvolutionState;
}

export interface FinalBodyPhysicsInput {
  id: string;
  classification?: PlanetClassificationResult;
  interior?: InteriorModelSnapshot;
  atmosphere?: AtmosphereEvolutionSnapshot;
  thermal?: PlanetaryThermalEvolutionSnapshot;
  structure?: CelestialBodyStructureSnapshot;
}

export interface FinalSystemInput {
  id: string;
  endpointAgeSeconds: number;
  stellar: FinalStellarInput;
  dynamics: EncounterDynamicsSnapshot;
  bodyPhysics?: readonly FinalBodyPhysicsInput[];
  smallBodyReservoirs?: readonly SmallBodyReservoirSnapshot[];
  stellarEvolution?: StellarEvolutionSnapshot;
}

export interface FinalOrbitalElements {
  semiMajorAxisM: number;
  eccentricity: number;
  inclinationRad: number;
  periapsisM: number;
  apoapsisM: number;
  orbitalPeriodSeconds: number;
  specificOrbitalEnergyJPerKg: number;
  angularMomentumM2PerSecond: number;
  longitudeAscendingNodeRad: number;
  argumentOfPeriapsisRad: number;
  meanAnomalyRad: number;
}

export interface FinalPlanetRecord {
  id: string;
  massKg: number;
  physicalRadiusM: number;
  bulkDensityKgM3: number;
  barycentricPositionM: Vector3;
  barycentricVelocityMPerSecond: Vector3;
  orbital: FinalOrbitalElements;
  classification: PlanetClassificationResult | null;
  interior: InteriorModelSnapshot | null;
  atmosphere: AtmosphereEvolutionSnapshot | null;
  thermal: PlanetaryThermalEvolutionSnapshot | null;
  structure?: CelestialBodyStructureSnapshot | null;
  metadataMassMismatch: readonly string[];
}

export interface FinalSystemDiagnostic {
  code:
    | "orbit-crossing"
    | "tight-mutual-hill-spacing"
    | "metadata-mass-mismatch"
    | "mass-conservation-error"
    | "unbound-body"
    | "ejected-body"
    | "angular-momentum-drift"
    | "stellar-mass-loss";
  bodyIds: readonly string[];
  severity: "info" | "warning";
  message: string;
}

export interface FinalSystemMassLedger {
  initialTotalMassKg: number;
  finalStellarMassKg: number;
  finalBoundPlanetMassKg: number;
  remainingUnboundMassKg: number;
  ejectedMassKg: number;
  stellarMassLostKg: number;
  accountedFinalMassKg: number;
  massConservationErrorKg: number;
  relativeMassError: number;
}

export interface FinalizedPlanetarySystem {
  id: string;
  endpointAgeSeconds: number;
  stellar: FinalStellarInput;
  stellarEvolution: StellarEvolutionSnapshot | null;
  starState: EncounterStarResult;
  planets: readonly FinalPlanetRecord[];
  remainingUnboundBodies: readonly EncounterBodyResult[];
  ejectedBodies: readonly EncounterBodyResult[];
  encounterEvents: readonly EncounterEvent[];
  diagnostics: readonly FinalSystemDiagnostic[];
  massLedger: FinalSystemMassLedger;
  angularMomentumErrorKgM2PerSecond: number;
  smallBodyReservoirs: readonly SmallBodyReservoirSnapshot[];
  caveats: readonly string[];
}

const G = 6.6743e-11;
const YEAR_SECONDS = 365.25 * 24 * 60 * 60;
const MASS_RELATIVE_TOLERANCE = 1e-8;
const METADATA_RELATIVE_TOLERANCE = 0.05;

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${name} must be finite and positive.`);
  }
}
function finite(value: number, name: string): void {
  if (!Number.isFinite(value)) throw new RangeError(`${name} must be finite.`);
}
function magnitude(vector: Vector3): number {
  return Math.hypot(vector.x, vector.y, vector.z);
}
function subtract(a: Vector3, b: Vector3): Vector3 {
  return { x: a.x - b.x, y: a.y - b.y, z: a.z - b.z };
}
function dot(a: Vector3, b: Vector3): number {
  return a.x * b.x + a.y * b.y + a.z * b.z;
}
function cross(a: Vector3, b: Vector3): Vector3 {
  return {
    x: a.y * b.z - a.z * b.y,
    y: a.z * b.x - a.x * b.z,
    z: a.x * b.y - a.y * b.x
  };
}

/** Orbital angles use the same XZ-plane convention as Astral-1's renderer. */
function wrapAngle(angle: number): number {
  const full = 2 * Math.PI;
  return ((angle % full) + full) % full;
}

function deriveOrbit(body: EncounterBodyResult, star: EncounterStarResult): FinalOrbitalElements | null {
  const relativePosition = subtract(body.positionM, star.positionM);
  const relativeVelocity = subtract(body.velocityMPerSecond, star.velocityMPerSecond);
  const radius = magnitude(relativePosition);
  if (radius <= 0) throw new RangeError(`Body "${body.id}" has zero star-relative distance.`);
  const mu = G * (star.massKg + body.massKg);
  const speedSquared = dot(relativeVelocity, relativeVelocity);
  const energy = speedSquared / 2 - mu / radius;
  if (energy >= 0) return null;
  const semiMajorAxisM = -mu / (2 * energy);
  const angularMomentum = cross(relativePosition, relativeVelocity);
  const angularMomentumMagnitude = magnitude(angularMomentum);
  if (angularMomentumMagnitude <= 0) {
    throw new RangeError(`Body "${body.id}" has zero specific orbital angular momentum.`);
  }
  const angularMomentumUnit = {
    x: angularMomentum.x / angularMomentumMagnitude,
    y: angularMomentum.y / angularMomentumMagnitude,
    z: angularMomentum.z / angularMomentumMagnitude
  };
  const velocityCrossAngularMomentum = cross(relativeVelocity, angularMomentum);
  const eccentricityVector = {
    x: velocityCrossAngularMomentum.x / mu - relativePosition.x / radius,
    y: velocityCrossAngularMomentum.y / mu - relativePosition.y / radius,
    z: velocityCrossAngularMomentum.z / mu - relativePosition.z / radius
  };
  const eccentricity = magnitude(eccentricityVector);
  if (!Number.isFinite(eccentricity) || eccentricity >= 1) {
    throw new RangeError(`Body "${body.id}" has a non-elliptic final orbit.`);
  }

  // Astral-1 uses XZ as its reference orbital plane and +Y as its normal.
  // The ascending-node direction is +Y × h; for a coplanar orbit Ω is undefined
  // and is set to zero while periapsis/phase retain the in-plane orientation.
  const nodeVector = { x: angularMomentum.z, y: 0, z: -angularMomentum.x };
  const nodeMagnitude = magnitude(nodeVector);
  const nodeDefined = nodeMagnitude > angularMomentumMagnitude * 1e-12;
  const nodeUnit = nodeDefined
    ? { x: nodeVector.x / nodeMagnitude, y: 0, z: nodeVector.z / nodeMagnitude }
    : { x: 1, y: 0, z: 0 };
  const longitudeAscendingNodeRad = nodeDefined
    ? wrapAngle(Math.atan2(nodeUnit.z, nodeUnit.x))
    : 0;

  const argumentOfPeriapsisRad = eccentricity > 1e-10
    ? nodeDefined
      ? wrapAngle(Math.atan2(
          dot(cross(nodeUnit, eccentricityVector), angularMomentumUnit),
          dot(nodeUnit, eccentricityVector)
        ))
      : wrapAngle(Math.atan2(eccentricityVector.z, eccentricityVector.x))
    : 0;

  const trueAnomalyRad = eccentricity > 1e-10
    ? Math.atan2(
        dot(cross(eccentricityVector, relativePosition), angularMomentumUnit),
        dot(eccentricityVector, relativePosition)
      )
    : nodeDefined
      ? Math.atan2(
          dot(cross(nodeUnit, relativePosition), angularMomentumUnit),
          dot(nodeUnit, relativePosition)
        )
      : Math.atan2(relativePosition.z, relativePosition.x);
  const eccentricAnomalyRad = Math.atan2(
    Math.sqrt(Math.max(0, 1 - eccentricity * eccentricity)) * Math.sin(trueAnomalyRad),
    eccentricity + Math.cos(trueAnomalyRad)
  );
  const meanAnomalyRad = wrapAngle(
    eccentricAnomalyRad - eccentricity * Math.sin(eccentricAnomalyRad)
  );

  return Object.freeze({
    semiMajorAxisM,
    eccentricity,
    inclinationRad: Math.acos(Math.max(-1, Math.min(1,
      -angularMomentum.y / angularMomentumMagnitude
    ))),
    periapsisM: semiMajorAxisM * (1 - eccentricity),
    apoapsisM: semiMajorAxisM * (1 + eccentricity),
    orbitalPeriodSeconds: 2 * Math.PI * Math.sqrt(semiMajorAxisM ** 3 / mu),
    specificOrbitalEnergyJPerKg: energy,
    angularMomentumM2PerSecond: angularMomentumMagnitude,
    longitudeAscendingNodeRad,
    argumentOfPeriapsisRad,
    meanAnomalyRad
  });
}
function applyStellarEndpoint(
  input: FinalSystemInput
): { starState: EncounterStarResult; bodies: readonly EncounterBodyResult[]; stellarMassLostKg: number } {
  const dynamics = input.dynamics;
  const evolution = input.stellarEvolution;
  if (!evolution) {
    if (Math.abs(input.stellar.massKg - dynamics.starMassKg) /
        dynamics.starMassKg > MASS_RELATIVE_TOLERANCE) {
      throw new RangeError("Final stellar mass must match the Stage 6 encounter result unless a stellar-evolution snapshot is supplied.");
    }
    return {
      starState: dynamics.starState,
      bodies: dynamics.remainingBodies,
      stellarMassLostKg: 0
    };
  }
  if (evolution.id !== input.stellar.id) {
    throw new RangeError("Stellar-evolution snapshot ID must match the final star ID.");
  }
  if (Math.abs(evolution.initialMassKg - dynamics.starMassKg) /
      dynamics.starMassKg > MASS_RELATIVE_TOLERANCE) {
    throw new RangeError("Stellar-evolution initial mass must match the Stage 6 star mass.");
  }
  if (Math.abs(evolution.finalMassKg - input.stellar.massKg) /
      input.stellar.massKg > MASS_RELATIVE_TOLERANCE) {
    throw new RangeError("Final stellar mass must match the stellar-evolution endpoint.");
  }
  if (Math.abs(evolution.finalAgeSeconds - input.endpointAgeSeconds) >
      Math.max(1, input.endpointAgeSeconds * 1e-12)) {
    throw new RangeError("Stellar-evolution endpoint age must match the final system epoch.");
  }
  if (input.stellar.evolutionState !== evolution.finalState) {
    throw new RangeError("Final stellar evolutionary state must match the stellar-evolution snapshot.");
  }
  if (Math.abs(evolution.massLostKg - (evolution.initialMassKg - evolution.finalMassKg)) /
      evolution.initialMassKg > MASS_RELATIVE_TOLERANCE) {
    throw new RangeError("Stellar-evolution mass-loss ledger is inconsistent.");
  }
  if (Math.abs(input.stellar.radiusM - evolution.finalRadiusM) /
      evolution.finalRadiusM > MASS_RELATIVE_TOLERANCE ||
      Math.abs(input.stellar.luminosityW - evolution.finalLuminosityW) /
      evolution.finalLuminosityW > MASS_RELATIVE_TOLERANCE) {
    throw new RangeError("Final stellar radius and luminosity must match the stellar-evolution snapshot.");
  }
  const expansion = evolution.massLossRegime === "adiabatic"
    ? evolution.initialMassKg / evolution.finalMassKg
    : 1;
  const provisionalBodies = dynamics.remainingBodies.map(body => {
    const relativePosition = subtract(body.positionM, dynamics.starState.positionM);
    const relativeVelocity = subtract(body.velocityMPerSecond, dynamics.starState.velocityMPerSecond);
    return {
      ...body,
      positionM: {
        x: dynamics.starState.positionM.x + relativePosition.x * expansion,
        y: dynamics.starState.positionM.y + relativePosition.y * expansion,
        z: dynamics.starState.positionM.z + relativePosition.z * expansion
      },
      velocityMPerSecond: {
        x: dynamics.starState.velocityMPerSecond.x + relativeVelocity.x / expansion,
        y: dynamics.starState.velocityMPerSecond.y + relativeVelocity.y / expansion,
        z: dynamics.starState.velocityMPerSecond.z + relativeVelocity.z / expansion
      }
    };
  });
  const provisionalStar = {
    ...dynamics.starState,
    massKg: evolution.finalMassKg
  };
  const totalMassKg = provisionalStar.massKg +
    provisionalBodies.reduce((sum, body) => sum + body.massKg, 0);
  let weightedPosition = { x: 0, y: 0, z: 0 };
  let weightedVelocity = { x: 0, y: 0, z: 0 };
  weightedPosition = {
    x: provisionalStar.positionM.x * provisionalStar.massKg,
    y: provisionalStar.positionM.y * provisionalStar.massKg,
    z: provisionalStar.positionM.z * provisionalStar.massKg
  };
  weightedVelocity = {
    x: provisionalStar.velocityMPerSecond.x * provisionalStar.massKg,
    y: provisionalStar.velocityMPerSecond.y * provisionalStar.massKg,
    z: provisionalStar.velocityMPerSecond.z * provisionalStar.massKg
  };
  for (const body of provisionalBodies) {
    weightedPosition.x += body.positionM.x * body.massKg;
    weightedPosition.y += body.positionM.y * body.massKg;
    weightedPosition.z += body.positionM.z * body.massKg;
    weightedVelocity.x += body.velocityMPerSecond.x * body.massKg;
    weightedVelocity.y += body.velocityMPerSecond.y * body.massKg;
    weightedVelocity.z += body.velocityMPerSecond.z * body.massKg;
  }
  const centre = {
    x: weightedPosition.x / totalMassKg,
    y: weightedPosition.y / totalMassKg,
    z: weightedPosition.z / totalMassKg
  };
  const barycentricVelocity = {
    x: weightedVelocity.x / totalMassKg,
    y: weightedVelocity.y / totalMassKg,
    z: weightedVelocity.z / totalMassKg
  };
  const starState: EncounterStarResult = Object.freeze({
    ...provisionalStar,
    positionM: Object.freeze(subtract(provisionalStar.positionM, centre)),
    velocityMPerSecond: Object.freeze(subtract(provisionalStar.velocityMPerSecond, barycentricVelocity))
  });
  const bodies = provisionalBodies.map(body => Object.freeze({
    ...body,
    positionM: Object.freeze(subtract(body.positionM, centre)),
    velocityMPerSecond: Object.freeze(subtract(body.velocityMPerSecond, barycentricVelocity))
  }));
  return {
    starState,
    bodies: Object.freeze(bodies),
    stellarMassLostKg: evolution.massLostKg
  };
}

function attachPhysics(
  body: EncounterBodyResult,
  source: FinalBodyPhysicsInput | undefined
): Pick<FinalPlanetRecord, "classification" | "interior" | "atmosphere" | "thermal" | "structure" | "metadataMassMismatch"> {
  if (!source) return {
    classification: null, interior: null, atmosphere: null, thermal: null, structure: null,
    metadataMassMismatch: Object.freeze([])
  };
  if (source.id !== body.id) throw new RangeError("Body-physics metadata key must match its body ID.");
  const mismatch: string[] = [];
  const checkMass = (label: string, mass: number | undefined): void => {
    if (mass === undefined || !Number.isFinite(mass) || mass <= 0) return;
    if (Math.abs(mass - body.massKg) / body.massKg > METADATA_RELATIVE_TOLERANCE) {
      mismatch.push(label);
    }
  };
  checkMass("classification mass", source.classification
    ? source.classification.massEarth * 5.9722e24 : undefined);
  checkMass("interior total mass", source.interior?.totalMassKg);
  checkMass("atmosphere final mass", source.atmosphere?.finalPlanetMassKg);
  return {
    classification: source.classification ?? null,
    interior: source.interior ?? null,
    atmosphere: source.atmosphere ?? null,
    thermal: source.thermal ?? null,
    structure: source.structure ?? null,
    metadataMassMismatch: Object.freeze(mismatch)
  };
}

/**
 * Assembles the terminal system and optionally applies stellar mass-loss
 * response to star-relative Cartesian states. Unbound and ejected bodies remain
 * explicitly accounted for; orbital overlap is diagnosed, never auto-repaired.
 */
export function finalizePlanetarySystem(input: FinalSystemInput): FinalizedPlanetarySystem {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  positive(input.endpointAgeSeconds, "endpointAgeSeconds");
  positive(input.stellar.massKg, "stellar.massKg");
  positive(input.stellar.radiusM, "stellar.radiusM");
  positive(input.stellar.luminosityW, "stellar.luminosityW");
  positive(input.stellar.ageSeconds, "stellar.ageSeconds");
  if (input.stellar.id !== "star" || input.dynamics.starState.id !== "star") {
    throw new RangeError("The final stellar ID must be 'star'.");
  }
  if (input.stellar.ageSeconds > input.endpointAgeSeconds + 1) {
    throw new RangeError("Stellar age cannot exceed the system endpoint age.");
  }
  if (input.stellarEvolution &&
      Math.abs(input.stellar.ageSeconds - input.stellarEvolution.finalAgeSeconds) >
      Math.max(1, input.endpointAgeSeconds * 1e-12)) {
    throw new RangeError("Final stellar age must match the stellar-evolution snapshot.");
  }
  const endpoint = applyStellarEndpoint(input);
  const finalStarState = endpoint.starState;
  const sourceBodies = endpoint.bodies;
  const physicsById = new Map<string, FinalBodyPhysicsInput>();
  for (const metadata of input.bodyPhysics ?? []) {
    if (!metadata.id.trim() || physicsById.has(metadata.id)) {
      throw new RangeError("Body-physics metadata IDs must be non-empty and unique.");
    }
    physicsById.set(metadata.id, metadata);
  }

  const planets: FinalPlanetRecord[] = [];
  const remainingUnboundBodies: EncounterBodyResult[] = [];
  const diagnostics: FinalSystemDiagnostic[] = [];
  for (const body of sourceBodies) {
    const orbital = body.status === "unbound"
      ? null
      : deriveOrbit(body, finalStarState);
    if (!orbital) {
      remainingUnboundBodies.push(body);
      diagnostics.push(Object.freeze({
        code: "unbound-body",
        bodyIds: Object.freeze([body.id]),
        severity: "warning",
        message: "This body is not gravitationally bound to the final stellar mass at the endpoint."
      }));
      continue;
    }
    const physical = attachPhysics(body, physicsById.get(body.id));
    if (physical.metadataMassMismatch.length > 0) {
      diagnostics.push(Object.freeze({
        code: "metadata-mass-mismatch",
        bodyIds: Object.freeze([body.id]),
        severity: "warning",
        message: `Physical snapshots differ from final dynamical mass by more than 5%: ${physical.metadataMassMismatch.join(", ")}.`
      }));
    }
    planets.push(Object.freeze({
      id: body.id,
      massKg: body.massKg,
      physicalRadiusM: body.physicalRadiusM,
      bulkDensityKgM3: body.massKg /
        ((4 / 3) * Math.PI * body.physicalRadiusM ** 3),
      barycentricPositionM: Object.freeze({ ...body.positionM }),
      barycentricVelocityMPerSecond: Object.freeze({ ...body.velocityMPerSecond }),
      orbital,
      ...physical
    }));
  }
  planets.sort((a, b) => a.orbital.semiMajorAxisM - b.orbital.semiMajorAxisM);

  for (let index = 0; index < planets.length; index += 1) {
    const inner = planets[index];
    for (let outerIndex = index + 1; outerIndex < planets.length; outerIndex += 1) {
      const outer = planets[outerIndex];
      const overlap = inner.orbital.apoapsisM >= outer.orbital.periapsisM;
      const mutualHill = 0.5 * (inner.orbital.semiMajorAxisM + outer.orbital.semiMajorAxisM) *
        Math.cbrt((inner.massKg + outer.massKg) / (3 * input.stellar.massKg));
      const separation = (outer.orbital.semiMajorAxisM - inner.orbital.semiMajorAxisM) /
        mutualHill;
      if (overlap) diagnostics.push(Object.freeze({
        code: "orbit-crossing",
        bodyIds: Object.freeze([inner.id, outer.id]),
        severity: "warning",
        message: "The radial ranges of these osculating orbits overlap; this is a risk indicator, not proof of an immediate collision."
      }));
      if (separation < 3.5) diagnostics.push(Object.freeze({
        code: "tight-mutual-hill-spacing",
        bodyIds: Object.freeze([inner.id, outer.id]),
        severity: "warning",
        message: "Adjacent planets are separated by fewer than 3.5 mutual Hill radii; long-term stability is not established."
      }));
    }
  }

  if (endpoint.stellarMassLostKg > 0) diagnostics.push(Object.freeze({
    code: "stellar-mass-loss",
    bodyIds: Object.freeze(["star"]),
    severity: "info",
    message: `The star lost ${endpoint.stellarMassLostKg} kg; orbital response used the ${input.stellarEvolution?.massLossRegime ?? "none"} mass-loss regime.`
  }));
  const ejectedBodies = [...input.dynamics.ejectedBodies];
  for (const body of ejectedBodies) diagnostics.push(Object.freeze({
    code: "ejected-body",
    bodyIds: Object.freeze([body.id]),
    severity: "info",
    message: "This body is recorded in the ejection ledger and is excluded from the bound N-body seed."
  }));
  const remainingUnboundMassKg = remainingUnboundBodies.reduce((sum, body) => sum + body.massKg, 0);
  const ejectedMassKg = ejectedBodies.reduce((sum, body) => sum + body.massKg, 0);
  const finalBoundPlanetMassKg = planets.reduce((sum, body) => sum + body.massKg, 0);
  const accountedFinalMassKg = input.stellar.massKg + finalBoundPlanetMassKg +
    remainingUnboundMassKg + ejectedMassKg + endpoint.stellarMassLostKg;
  const massConservationErrorKg = input.dynamics.initialTotalMassKg - accountedFinalMassKg;
  const relativeMassError = massConservationErrorKg / input.dynamics.initialTotalMassKg;
  if (Math.abs(relativeMassError) > MASS_RELATIVE_TOLERANCE) {
    diagnostics.push(Object.freeze({
      code: "mass-conservation-error",
      bodyIds: Object.freeze([]),
      severity: "warning",
      message: "The mass ledger does not close within the configured relative tolerance."
    }));
  }
  finite(input.dynamics.angularMomentumErrorKgM2PerSecond, "angularMomentumErrorKgM2PerSecond");
  const initialAngularMomentumMagnitude = magnitude(
    input.dynamics.initialAngularMomentumKgM2PerSecond
  );
  const relativeAngularMomentumError = input.dynamics.angularMomentumErrorKgM2PerSecond /
    Math.max(initialAngularMomentumMagnitude, 1);
  if (relativeAngularMomentumError > 1e-6) {
    diagnostics.push(Object.freeze({
      code: "angular-momentum-drift",
      bodyIds: Object.freeze([]),
      severity: "warning",
      message: "The Stage 6 angular-momentum ledger drift exceeds 1e-6 relative to its initial magnitude."
    }));
  }

  return Object.freeze({
    id: input.id,
    endpointAgeSeconds: input.endpointAgeSeconds,
    stellar: Object.freeze({ ...input.stellar }),
    stellarEvolution: input.stellarEvolution ?? null,
    starState: finalStarState,
    planets: Object.freeze(planets),
    remainingUnboundBodies: Object.freeze(remainingUnboundBodies),
    ejectedBodies: Object.freeze(ejectedBodies),
    encounterEvents: input.dynamics.events,
    diagnostics: Object.freeze(diagnostics),
    massLedger: Object.freeze({
      initialTotalMassKg: input.dynamics.initialTotalMassKg,
      finalStellarMassKg: input.stellar.massKg,
      finalBoundPlanetMassKg,
      remainingUnboundMassKg,
      ejectedMassKg,
      stellarMassLostKg: endpoint.stellarMassLostKg,
      accountedFinalMassKg,
      massConservationErrorKg,
      relativeMassError
    }),
    angularMomentumErrorKgM2PerSecond: input.dynamics.angularMomentumErrorKgM2PerSecond,
    smallBodyReservoirs: Object.freeze([...(input.smallBodyReservoirs ?? [])]),
    caveats: Object.freeze([
      "If a Stage 9D stellar-evolution snapshot is supplied, isotropic giant-branch mass loss expands bound orbits adiabatically and core-collapse mass loss is applied impulsively; detailed stellar structure and natal kicks remain outside this approximation.",
      "Final orbital elements are osculating two-body elements derived from the instantaneous barycentric Cartesian state.",
      "Radial orbit overlap and mutual-Hill spacing are diagnostics only; long-term secular stability requires Stage 10 integrations.",
      "Physical metadata is attached by stable body ID. Metadata whose mass differs from the final dynamical body by more than 5% is flagged, not silently rescaled.",
      "Small-body reservoirs remain statistical populations and are not expanded into individual N-body particles."
    ])
  });
}

export const PSFE_DEFAULT_ENDPOINT_AGE_SECONDS = 13e9 * YEAR_SECONDS;
