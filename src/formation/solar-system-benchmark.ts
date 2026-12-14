/**
 * PSFE — Stage 10: Solar System calibration benchmark.
 *
 * This compares a finalized PSFE endpoint against the eight major planets
 * represented by Astral-1's J2000 Solar System reference catalogue.
 * Planetary masses and mean radii use the JPL Solar System Dynamics physical
 * parameter table; initial osculating elements are the application's pinned
 * J2000 baseline until a Horizons state-vector import is added.
 * The score is a normalized engineering tolerance score, not a probability
 * or a claim of universal scientific accuracy.
 */
import type { FinalizedPlanetarySystem } from "./system-finalization";

const AU_M = 149_597_870_700;
const EARTH_MASS_KG = 5.97217e24;
const EARTH_RADIUS_M = 6_371_008.4;
const SOLAR_MASS_KG = 1.98847e30;
const SOLAR_RADIUS_M = 695_700_000;
const SOLAR_LUMINOSITY_W = 3.828e26;
const YEAR_SECONDS = 365.25 * 24 * 60 * 60;

/** Approximate present-day Solar System age used by this calibration scenario. */
export const SOLAR_SYSTEM_REFERENCE_AGE_SECONDS = 4.567e9 * YEAR_SECONDS;

/**
 * Reference values intentionally mirror the stable J2000 orbital/physical
 * baseline already used by Astral-1's live Solar System model. For independent
 * scientific validation, replace/update these from a pinned JPL Horizons
 * solution and record its epoch, centre and reference frame.
 */
export interface SolarSystemReferencePlanet {
  id: string;
  massKg: number;
  radiusM: number;
  semiMajorAxisM: number;
  eccentricity: number;
  inclinationRad: number;
}
export const SOLAR_SYSTEM_REFERENCE_PLANETS: readonly SolarSystemReferencePlanet[] =
  Object.freeze([
    { id: "mercury", massKg: 3.30103e23, radiusM: 2_439_400, semiMajorAxisM: 0.38709927 * AU_M, eccentricity: 0.20563593, inclinationRad: 7.00497902 * Math.PI / 180 },
    { id: "venus", massKg: 4.86731e24, radiusM: 6_051_800, semiMajorAxisM: 0.72333566 * AU_M, eccentricity: 0.00677672, inclinationRad: 3.39467605 * Math.PI / 180 },
    { id: "earth", massKg: EARTH_MASS_KG, radiusM: EARTH_RADIUS_M, semiMajorAxisM: 1.00000011 * AU_M, eccentricity: 0.01671022, inclinationRad: 0.00005 * Math.PI / 180 },
    { id: "mars", massKg: 6.41691e23, radiusM: 3_389_500, semiMajorAxisM: 1.52371034 * AU_M, eccentricity: 0.09339410, inclinationRad: 1.84969142 * Math.PI / 180 },
    { id: "jupiter", massKg: 1.898125e27, radiusM: 69_911_000, semiMajorAxisM: 5.202887 * AU_M, eccentricity: 0.04838624, inclinationRad: 1.30439695 * Math.PI / 180 },
    { id: "saturn", massKg: 5.68317e26, radiusM: 58_232_000, semiMajorAxisM: 9.53667594 * AU_M, eccentricity: 0.05386179, inclinationRad: 2.48599187 * Math.PI / 180 },
    { id: "uranus", massKg: 8.68099e25, radiusM: 25_362_000, semiMajorAxisM: 19.18916464 * AU_M, eccentricity: 0.04725744, inclinationRad: 0.77263783 * Math.PI / 180 },
    { id: "neptune", massKg: 1.024092e26, radiusM: 24_622_000, semiMajorAxisM: 30.06992276 * AU_M, eccentricity: 0.00859048, inclinationRad: 1.77004347 * Math.PI / 180 }
  ]);

export type SolarSystemBenchmarkParameter =
  | "stellar-mass"
  | "stellar-radius"
  | "stellar-luminosity"
  | "system-age"
  | "planet-mass"
  | "planet-radius"
  | "semi-major-axis"
  | "eccentricity"
  | "inclination"
  | "planet-count";

export interface SolarSystemBenchmarkMetric {
  bodyId: string;
  /** Actual generated body ID when orbital-order matching is used. */
  actualBodyId?: string;
  parameter: SolarSystemBenchmarkParameter;
  referenceValue: number;
  actualValue: number | null;
  absoluteError: number | null;
  normalizedError: number | null;
  score: number;
  passed: boolean;
  unit: string;
}
export interface SolarSystemBenchmarkReport {
  benchmarkId: "solar-system-major-planets-j2000-v2";
  referenceEpochAgeSeconds: number;
  evaluatedEpochAgeSeconds: number;
  score: number;
  passed: boolean;
  metrics: readonly SolarSystemBenchmarkMetric[];
  missingPlanetIds: readonly string[];
  unexpectedPlanetIds: readonly string[];
  summary: Readonly<Record<string, { passed: number; total: number }>>;
  caveats: readonly string[];
}

const TOLERANCES: Readonly<Record<Exclude<SolarSystemBenchmarkParameter,
  "planet-count">, number>> = Object.freeze({
  "stellar-mass": 0.02,
  "stellar-radius": 0.05,
  "stellar-luminosity": 0.1,
  "system-age": 0.02,
  "planet-mass": 0.1,
  "planet-radius": 0.1,
  "semi-major-axis": 0.1,
  "eccentricity": 0.02,
  "inclination": 2 * Math.PI / 180
});

function metric(
  bodyId: string,
  parameter: Exclude<SolarSystemBenchmarkParameter, "planet-count">,
  referenceValue: number,
  actualValue: number | null,
  unit: string,
  absoluteTolerance = false,
  actualBodyId?: string
): SolarSystemBenchmarkMetric {
  const absoluteError = actualValue === null ? null : Math.abs(actualValue - referenceValue);
  const tolerance = absoluteTolerance
    ? TOLERANCES[parameter]
    : Math.abs(referenceValue) * TOLERANCES[parameter];
  const normalizedError = absoluteError === null
    ? Number.POSITIVE_INFINITY
    : absoluteError / Math.max(tolerance, Number.MIN_VALUE);
  // A value at the declared tolerance boundary still earns 90/100.
  // This makes the score consistent with the 5–10% engineering acceptance band.
  const score = Number.isFinite(normalizedError)
    ? Math.max(0, 100 - 10 * normalizedError)
    : 0;
  return Object.freeze({
    bodyId, ...(actualBodyId ? { actualBodyId } : {}), parameter, referenceValue, actualValue, absoluteError,
    normalizedError, score, passed: normalizedError <= 1, unit
  });
}

/**
 * Matching cost is expressed in tolerance units. Semimajor axis carries the
 * largest weight because it defines radial identity; mass and radius help
 * distinguish bodies occupying nearby orbits.
 */
function orbitalMatchCost(
  reference: SolarSystemReferencePlanet,
  actual: FinalizedPlanetarySystem["planets"][number]
): number {
  const relative = (value: number, target: number, tolerance: number) =>
    Math.log(Math.max(value, Number.MIN_VALUE) / target) / tolerance;
  const absolute = (value: number, target: number, tolerance: number) =>
    (value - target) / tolerance;
  const axis = relative(actual.orbital.semiMajorAxisM, reference.semiMajorAxisM, TOLERANCES["semi-major-axis"]);
  const mass = relative(actual.massKg, reference.massKg, TOLERANCES["planet-mass"]);
  const radius = relative(actual.physicalRadiusM, reference.radiusM, TOLERANCES["planet-radius"]);
  const eccentricity = absolute(actual.orbital.eccentricity, reference.eccentricity, TOLERANCES.eccentricity);
  const inclination = absolute(actual.orbital.inclinationRad, reference.inclinationRad, TOLERANCES.inclination);
  return 5 * axis * axis + 2 * mass * mass + radius * radius +
    0.25 * eccentricity * eccentricity + 0.25 * inclination * inclination;
}

/**
 * Sequence alignment matches procedural bodies to the reference catalogue.
 * Both missing reference planets and unexpected formed bodies are explicit
 * gaps. A gap costs 25 squared tolerance units; this lets a missing inner
 * planet remain missing instead of shifting every outer planet inward.
 */
/**
 * Sequence alignment maps every available procedural body to a reference slot.
 * If fewer than eight bodies formed, only reference slots may be skipped; if
 * more than eight formed, only actual bodies may be skipped. This preserves
 * radial identity without silently shifting outer planets or discarding a
 * badly matching formed body instead of reporting its parameter errors.
 */
function matchProceduralBodies(
  orderedActual: FinalizedPlanetarySystem["planets"]
): Map<string, FinalizedPlanetarySystem["planets"][number]> {
  const references = SOLAR_SYSTEM_REFERENCE_PLANETS;
  const rows = references.length + 1;
  const columns = orderedActual.length + 1;
  const hasMissingReferences = orderedActual.length < references.length;
  const costs = Array.from({ length: rows }, () =>
    Array<number>(columns).fill(Number.POSITIVE_INFINITY));
  const actions = Array.from({ length: rows }, () =>
    Array<"match" | "skip-reference" | "skip-actual" | null>(columns).fill(null));

  costs[0][0] = 0;
  if (hasMissingReferences) {
    for (let i = 1; i < rows; i += 1) {
      costs[i][0] = 0;
      actions[i][0] = "skip-reference";
    }
  } else {
    for (let j = 1; j < columns; j += 1) {
      costs[0][j] = 0;
      actions[0][j] = "skip-actual";
    }
  }

  for (let i = 1; i < rows; i += 1) {
    for (let j = 1; j < columns; j += 1) {
      const matchCost = costs[i - 1][j - 1] +
        orbitalMatchCost(references[i - 1], orderedActual[j - 1]);
      const gapCost = hasMissingReferences
        ? costs[i - 1][j]
        : costs[i][j - 1];
      if (matchCost <= gapCost) {
        costs[i][j] = matchCost;
        actions[i][j] = "match";
      } else {
        costs[i][j] = gapCost;
        actions[i][j] = hasMissingReferences ? "skip-reference" : "skip-actual";
      }
    }
  }

  const actualByReferenceId = new Map<string, FinalizedPlanetarySystem["planets"][number]>();
  let i = references.length;
  let j = orderedActual.length;
  while (i > 0 || j > 0) {
    const action = actions[i][j];
    if (action === "match") {
      actualByReferenceId.set(references[i - 1].id, orderedActual[j - 1]);
      i -= 1;
      j -= 1;
    } else if (action === "skip-reference") {
      i -= 1;
    } else if (action === "skip-actual") {
      j -= 1;
    } else {
      throw new RangeError("Solar benchmark sequence alignment could not be reconstructed.");
    }
  }
  return actualByReferenceId;
}

/**
 * Evaluates a finalized PSFE system against the current eight-planet reference.
 * A pass requires >=90 points overall and every individual tolerance to pass.
 */
export function evaluateSolarSystemBenchmark(
  system: FinalizedPlanetarySystem
): SolarSystemBenchmarkReport {
  const referenceIds = new Set(SOLAR_SYSTEM_REFERENCE_PLANETS.map(planet => planet.id));
  // Generated PSFE bodies have procedural IDs. In that case compare by radial
  // order, while preserving strict ID matching for explicitly named reference
  // systems (including benchmark unit tests and imported catalogues).
  const useOrbitalOrder = system.planets.some(planet => !referenceIds.has(planet.id));
  const orderedActual = [...system.planets].sort((a, b) =>
    a.orbital.semiMajorAxisM - b.orbital.semiMajorAxisM || a.id.localeCompare(b.id)
  );
  const actualByReferenceId = useOrbitalOrder
    ? matchProceduralBodies(orderedActual)
    : new Map<string, typeof system.planets[number]>();
  if (!useOrbitalOrder) {
    for (const planet of system.planets) {
      if (referenceIds.has(planet.id)) actualByReferenceId.set(planet.id, planet);
    }
  }
  const matchedActualIds = new Set([...actualByReferenceId.values()].map(planet => planet.id));
  const missingPlanetIds = SOLAR_SYSTEM_REFERENCE_PLANETS
    .filter(planet => !actualByReferenceId.has(planet.id)).map(planet => planet.id);
  const unexpectedPlanetIds = useOrbitalOrder
    ? orderedActual.filter(planet => !matchedActualIds.has(planet.id)).map(planet => planet.id)
    : system.planets.filter(planet => !referenceIds.has(planet.id)).map(planet => planet.id);
  const metrics: SolarSystemBenchmarkMetric[] = [
    metric("star", "stellar-mass", SOLAR_MASS_KG, system.stellar.massKg, "kg"),
    metric("star", "stellar-radius", SOLAR_RADIUS_M, system.stellar.radiusM, "m"),
    metric("star", "stellar-luminosity", SOLAR_LUMINOSITY_W, system.stellar.luminosityW, "W"),
    metric("star", "system-age", SOLAR_SYSTEM_REFERENCE_AGE_SECONDS,
      system.endpointAgeSeconds, "s")
  ];

  for (const reference of SOLAR_SYSTEM_REFERENCE_PLANETS) {
    const actual = actualByReferenceId.get(reference.id);
    metrics.push(
      metric(reference.id, "planet-mass", reference.massKg, actual?.massKg ?? null, "kg", false, actual?.id),
      metric(reference.id, "planet-radius", reference.radiusM, actual?.physicalRadiusM ?? null, "m", false, actual?.id),
      metric(reference.id, "semi-major-axis", reference.semiMajorAxisM,
        actual?.orbital.semiMajorAxisM ?? null, "m", false, actual?.id),
      metric(reference.id, "eccentricity", reference.eccentricity,
        actual?.orbital.eccentricity ?? null, "dimensionless", true, actual?.id),
      metric(reference.id, "inclination", reference.inclinationRad,
        actual?.orbital.inclinationRad ?? null, "rad", true, actual?.id)
    );
  }

  const planetCountPassed = system.planets.length === SOLAR_SYSTEM_REFERENCE_PLANETS.length;
  metrics.push(Object.freeze({
    bodyId: "system",
    parameter: "planet-count",
    referenceValue: SOLAR_SYSTEM_REFERENCE_PLANETS.length,
    actualValue: system.planets.length,
    absoluteError: Math.abs(system.planets.length - SOLAR_SYSTEM_REFERENCE_PLANETS.length),
    normalizedError: planetCountPassed ? 0 : 1,
    score: planetCountPassed ? 100 : 0,
    passed: planetCountPassed,
    unit: "planets"
  }));

  const score = metrics.reduce((sum, item) => sum + item.score, 0) / metrics.length;
  const passed = score >= 90 && metrics.every(item => item.passed);
  const summary: Record<string, { passed: number; total: number }> = {};
  for (const item of metrics) {
    const current = summary[item.parameter] ?? { passed: 0, total: 0 };
    current.total += 1;
    if (item.passed) current.passed += 1;
    summary[item.parameter] = current;
  }
  return Object.freeze({
    benchmarkId: "solar-system-major-planets-j2000-v1",
    referenceEpochAgeSeconds: SOLAR_SYSTEM_REFERENCE_AGE_SECONDS,
    evaluatedEpochAgeSeconds: system.endpointAgeSeconds,
    score,
    passed,
    metrics: Object.freeze(metrics),
    missingPlanetIds: Object.freeze(missingPlanetIds),
    unexpectedPlanetIds: Object.freeze(unexpectedPlanetIds),
    summary: Object.freeze(summary),
    caveats: Object.freeze([
      "The reference values mirror Astral-1's existing Solar System catalogue and are not yet an independent JPL Horizons ephemeris import.",
      "This score measures agreement with declared tolerances; it is not a statistical confidence level or a literal percentage of scientific truth.",
      "Orbital elements are compared as osculating values at the benchmark epoch. A production calibration must pin the epoch, coordinate origin, reference plane and ephemeris source.",
      "The benchmark checks the eight major planets only; dwarf planets, satellites, rings, small-body populations, atmospheres and interiors require separate reference datasets.",
      "Passing this benchmark does not prove long-term stability or validate the entire formation history."
    ])
  });
}
