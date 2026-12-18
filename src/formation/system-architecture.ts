/**
 * PSFE — Stage 10D: renderer-independent system architecture assessment.
 *
 * This report describes the formed population and its visual/structural
 * diversity and broad physical categories. It never changes, inserts,
 * deletes or reorders physical bodies.
 */
import type { FinalizedPlanetarySystem, FinalPlanetRecord } from "./system-finalization";

const AU_M = 149_597_870_700;
const EARTH_MASS_KG = 5.9722e24;
const EARTH_RADIUS_M = 6_371_008.4;

export interface EarthLikeCandidate {
  bodyId: string;
  massEarth: number;
  radiusEarth: number;
  semiMajorAxisAu: number;
  equilibriumTemperatureK: number;
  bulkDensityKgM3: number;
  confidence: "candidate" | "weak-candidate";
}

export interface EarthLikeVisualCandidate {
  bodyId: string;
  massEarth: number;
  radiusEarth: number;
  semiMajorAxisAu: number;
  bulkDensityKgM3: number;
}

export interface FormationVisualBody {
  id: string;
  radialOrder: number;
  semiMajorAxisAu: number;
  eccentricity: number;
  inclinationRad: number;
  massEarth: number;
  radiusEarth: number;
  /** Relative display size; physical radius remains available separately. */
  displayRadiusEarth: number;
  class: string;
  region: "inner" | "temperate" | "outer";
}

export interface FormationArchitectureReport {
  totalBoundBodies: number;
  majorPlanetCount: number;
  terrestrialCount: number;
  giantCount: number;
  earthLikeCandidates: readonly EarthLikeCandidate[];
  /** Earth-sized rocky bodies for visual presets; intentionally independent of habitability temperature. */
  earthLikeVisualCandidates: readonly EarthLikeVisualCandidate[];
  visualTarget: {
    totalPlanetCountExactlyEight: boolean;
    exactlyOneEarthLikeVisual: boolean;
    exactlyFourGiantPlanets: boolean;
    hasGiantPresetDiversity: boolean;
    giantPresetCounts: Readonly<Record<"gas-giant" | "ice-giant" | "mini-neptune", number>>;
    passed: boolean;
  };
  visualBodies: readonly FormationVisualBody[];
  architectureLabel: "compact" | "terrestrial-rich" | "giant-rich" | "mixed" | "sparse";
  caveats: readonly string[];
}

function classOf(body: FinalPlanetRecord): string {
  return body.classification?.classification ?? "unclassified";
}

function isTerrestrial(body: FinalPlanetRecord): boolean {
  const kind = classOf(body);
  return kind === "rocky" || kind === "mercury-like" ||
    kind === "super-earth" || kind === "ocean-world-candidate";
}

function isGiant(body: FinalPlanetRecord): boolean {
  const kind = classOf(body);
  return kind === "gas-giant" || kind === "ice-giant" || kind === "mini-neptune";
}

function isMajor(body: FinalPlanetRecord): boolean {
  return body.massKg >= 0.1 * EARTH_MASS_KG;
}

function earthLikeCandidate(body: FinalPlanetRecord): EarthLikeCandidate | null {
  const massEarth = body.massKg / EARTH_MASS_KG;
  const radiusEarth = body.physicalRadiusM / EARTH_RADIUS_M;
  const temperature = body.thermal?.equilibriumTemperatureK;
  const kind = classOf(body);
  if (temperature === undefined || !Number.isFinite(temperature)) return null;
  if (massEarth < 0.5 || massEarth > 2) return null;
  if (kind !== "rocky" && kind !== "mercury-like") return null;
  if ((body.classification?.gasEnvelopeMassFraction ?? 1) > 0.01) return null;
  if (body.bulkDensityKgM3 < 3_000 || body.bulkDensityKgM3 > 8_000) return null;
  if (temperature < 180 || temperature > 320) return null;
  return Object.freeze({
    bodyId: body.id,
    massEarth,
    radiusEarth,
    semiMajorAxisAu: body.orbital.semiMajorAxisM / AU_M,
    equilibriumTemperatureK: temperature,
    bulkDensityKgM3: body.bulkDensityKgM3,
    confidence: temperature >= 200 && temperature <= 300 ? "candidate" : "weak-candidate"
  });
}

function earthLikeVisualCandidate(body: FinalPlanetRecord): EarthLikeVisualCandidate | null {
  const massEarth = body.massKg / EARTH_MASS_KG;
  const radiusEarth = body.physicalRadiusM / EARTH_RADIUS_M;
  const kind = classOf(body);
  if (massEarth < 0.5 || massEarth > 2) return null;
  if (radiusEarth < 0.75 || radiusEarth > 1.25) return null;
  if (kind !== "rocky" && kind !== "mercury-like") return null;
  if ((body.classification?.gasEnvelopeMassFraction ?? 1) > 0.01) return null;
  if (body.bulkDensityKgM3 < 3_000 || body.bulkDensityKgM3 > 8_000) return null;
  return Object.freeze({
    bodyId: body.id,
    massEarth,
    radiusEarth,
    semiMajorAxisAu: body.orbital.semiMajorAxisM / AU_M,
    bulkDensityKgM3: body.bulkDensityKgM3
  });
}

/**
 * Builds a descriptive report of the generated exoplanet architecture.
 * "Earth-like" means a bulk rocky candidate in a broad temperate equilibrium-
 * temperature band; it does not claim habitability or compare to the Solar System.
 */
export function evaluateFormationArchitecture(
  system: FinalizedPlanetarySystem
): FormationArchitectureReport {
  const ordered = [...system.planets].sort((a, b) =>
    a.orbital.semiMajorAxisM - b.orbital.semiMajorAxisM || a.id.localeCompare(b.id)
  );
  const major = ordered.filter(isMajor);
  const terrestrial = major.filter(isTerrestrial);
  const giants = major.filter(isGiant);
  const candidates = ordered.map(earthLikeCandidate)
    .filter((value): value is EarthLikeCandidate => value !== null);
  const visualCandidates = ordered.map(earthLikeVisualCandidate)
    .filter((value): value is EarthLikeVisualCandidate => value !== null);
  const giantPresetCounts = {
    "gas-giant": major.filter(body => classOf(body) === "gas-giant").length,
    "ice-giant": major.filter(body => classOf(body) === "ice-giant").length,
    "mini-neptune": major.filter(body => classOf(body) === "mini-neptune").length
  };
  const presentGiantPresetCount = Object.values(giantPresetCounts).filter(count => count > 0).length;
  const visualTarget = {
    totalPlanetCountExactlyEight: ordered.length === 8,
    exactlyOneEarthLikeVisual: visualCandidates.length === 1,
    exactlyFourGiantPlanets: giants.length === 4,
    hasGiantPresetDiversity: presentGiantPresetCount >= 3,
    giantPresetCounts,
    passed: ordered.length === 8 && visualCandidates.length === 1 &&
      giants.length === 4 && presentGiantPresetCount >= 3
  };
  const visualBodies = ordered.map((body, radialOrder) => {
    const semiMajorAxisAu = body.orbital.semiMajorAxisM / AU_M;
    const kind = classOf(body);
    const region = semiMajorAxisAu < 2 ? "inner"
      : semiMajorAxisAu <= 5 ? "temperate" : "outer";
    // Cube-root compression keeps giant planets legible without changing
    // physical radius or mass in the exported formation result.
    const radiusEarth = body.physicalRadiusM / EARTH_RADIUS_M;
    const displayRadiusEarth = Math.max(0.22, Math.min(12, Math.cbrt(radiusEarth) * 1.45));
    return Object.freeze({
      id: body.id,
      radialOrder,
      semiMajorAxisAu,
      eccentricity: body.orbital.eccentricity,
      inclinationRad: body.orbital.inclinationRad,
      massEarth: body.massKg / EARTH_MASS_KG,
      radiusEarth,
      displayRadiusEarth,
      class: kind,
      region
    });
  });

  let architectureLabel: FormationArchitectureReport["architectureLabel"] = "mixed";
  if (major.length <= 2) architectureLabel = "sparse";
  else if (major.length >= 8 && terrestrial.length >= 3 && giants.length >= 2) architectureLabel = "mixed";
  else if (terrestrial.length >= giants.length * 2 && terrestrial.length > 0) architectureLabel = "terrestrial-rich";
  else if (giants.length > terrestrial.length) architectureLabel = "giant-rich";
  else if (major.length <= 5) architectureLabel = "compact";

  const caveats = [
    "The Earth-like label is a bulk-composition and equilibrium-temperature candidate, not proof of surface liquid water, atmosphere retention or habitability.",
    "Small-body reservoirs, rings and satellite systems are not counted as major planets in this report."
  ];
  if (candidates.length === 0) caveats.push("No Earth-like rocky candidate was found in the broad 0.5–2 Earth-mass and 180–320 K equilibrium-temperature band.");
  if (major.length < 8) caveats.push("Fewer than eight major bound planets survived; no bodies are inserted to meet a target count.");

  return Object.freeze({
    totalBoundBodies: ordered.length,
    majorPlanetCount: major.length,
    terrestrialCount: terrestrial.length,
    giantCount: giants.length,
    earthLikeCandidates: Object.freeze(candidates),
    earthLikeVisualCandidates: Object.freeze(visualCandidates),
    visualTarget: Object.freeze(visualTarget),
    visualBodies: Object.freeze(visualBodies),
    architectureLabel,
    caveats: Object.freeze(caveats)
  });
}
