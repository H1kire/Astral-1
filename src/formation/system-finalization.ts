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
}

export interface FinalSystemInput {
  id: string;
  endpointAgeSeconds: number;
  stellar: FinalStellarInput;
  dynamics: EncounterDynamicsSnapshot;
  bodyPhysics?: readonly FinalBodyPhysicsInput[];
  smallBodyReservoirs?: readonly SmallBodyReservoirSnapshot[];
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
    | "angular-momentum-drift";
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
  accountedFinalMassKg: number;
  massConservationErrorKg: number;
  relativeMassError: number;
}

export interface FinalizedPlanetarySystem {
  id: string;
  endpointAgeSeconds: number;
  stellar: FinalStellarInput;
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

function deriveOrbit(body: EncounterBodyResult, star: EncounterStarResult): FinalOrbitalElements {
  const relativePosition = subtract(body.positionM, star.positionM);
  const relativeVelocity = subtract(body.velocityMPerSecond, star.velocityMPerSecond);
  const radius = magnitude(relativePosition);
  if (radius <= 0) throw new RangeError(`Body "${body.id}" has zero star-relative distance.`);
  const mu = G * (star.massKg + body.massKg);
  const speedSquared = dot(relativeVelocity, relativeVelocity);
  const energy = speedSquared / 2 - mu / radius;
  if (energy >= 0) throw new RangeError(`Body "${body.id}" is not gravitationally bound to the final star.`);
  const semiMajorAxisM = -mu / (2 * energy);
  const angularMomentum = cross(relativePosition, relativeVelocity);
  const angularMomentumMagnitude = magnitude(angularMomentum);
  if (angularMomentumMagnitude <= 0) {
    throw new RangeError(`Body "${body.id}" has zero specific orbital angular momentum.`);
  }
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
  return Object.freeze({
    semiMajorAxisM,
    eccentricity,
    // Match Astral-1's XZ orbital plane, whose normal is the Y axis.
    inclinationRad: Math.acos(Math.max(-1, Math.min(1,
      -angularMomentum.y / angularMomentumMagnitude
    ))),
    periapsisM: semiMajorAxisM * (1 - eccentricity),
    apoapsisM: semiMajorAxisM * (1 + eccentricity),
    orbitalPeriodSeconds: 2 * Math.PI * Math.sqrt(semiMajorAxisM ** 3 / mu),
    specificOrbitalEnergyJPerKg: energy,
    angularMomentumM2PerSecond: angularMomentumMagnitude
  });
}

function attachPhysics(
  body: EncounterBodyResult,
  source: FinalBodyPhysicsInput | undefined
): Pick<FinalPlanetRecord, "classification" | "interior" | "atmosphere" | "thermal" | "metadataMassMismatch"> {
  if (!source) return {
    classification: null, interior: null, atmosphere: null, thermal: null,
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
    metadataMassMismatch: Object.freeze(mismatch)
  };
}

/**
 * Assembles the terminal system without changing its Cartesian N-body state.
 * Unbound and ejected bodies remain explicitly accounted for but are not
 * mislabeled as planets. Orbital overlap is reported as a diagnostic, not
 * silently "fixed" by moving bodies.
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
  if (Math.abs(input.stellar.massKg - input.dynamics.starMassKg) /
      input.dynamics.starMassKg > MASS_RELATIVE_TOLERANCE) {
    throw new RangeError("Final stellar mass must match the Stage 6 encounter result.");
  }
  if (input.stellar.ageSeconds > input.endpointAgeSeconds + 1) {
    throw new RangeError("Stellar age cannot exceed the system endpoint age.");
  }
  const sourceBodies = input.dynamics.remainingBodies;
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
    if (body.status === "unbound" || body.semiMajorAxisM === null) {
      remainingUnboundBodies.push(body);
      diagnostics.push(Object.freeze({
        code: "unbound-body",
        bodyIds: Object.freeze([body.id]),
        severity: "warning",
        message: "This body remains in the encounter integration output but is not a bound planet at the endpoint."
      }));
      continue;
    }
    const orbital = deriveOrbit(body, input.dynamics.starState);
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
        Math.cbrt((inner.massKg + outer.massKg) / (3 * input.dynamics.starMassKg));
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
  const accountedFinalMassKg = input.dynamics.starMassKg + finalBoundPlanetMassKg +
    remainingUnboundMassKg + ejectedMassKg;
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
    starState: input.dynamics.starState,
    planets: Object.freeze(planets),
    remainingUnboundBodies: Object.freeze(remainingUnboundBodies),
    ejectedBodies: Object.freeze(ejectedBodies),
    encounterEvents: input.dynamics.events,
    diagnostics: Object.freeze(diagnostics),
    massLedger: Object.freeze({
      initialTotalMassKg: input.dynamics.initialTotalMassKg,
      finalStellarMassKg: input.dynamics.starMassKg,
      finalBoundPlanetMassKg,
      remainingUnboundMassKg,
      ejectedMassKg,
      accountedFinalMassKg,
      massConservationErrorKg,
      relativeMassError
    }),
    angularMomentumErrorKgM2PerSecond: input.dynamics.angularMomentumErrorKgM2PerSecond,
    smallBodyReservoirs: Object.freeze([...(input.smallBodyReservoirs ?? [])]),
    caveats: Object.freeze([
      "The stellar endpoint (mass, radius, luminosity and evolutionary state) is supplied by the caller; this stage does not independently evolve stellar structure.",
      "Final orbital elements are osculating two-body elements derived from the instantaneous barycentric Cartesian state.",
      "Radial orbit overlap and mutual-Hill spacing are diagnostics only; long-term secular stability requires Stage 10 integrations.",
      "Physical metadata is attached by stable body ID. Metadata whose mass differs from the final dynamical body by more than 5% is flagged, not silently rescaled.",
      "Small-body reservoirs remain statistical populations and are not expanded into individual N-body particles."
    ])
  });
}

export const PSFE_DEFAULT_ENDPOINT_AGE_SECONDS = 13e9 * YEAR_SECONDS;
