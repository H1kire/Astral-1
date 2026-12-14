/**
 * PSFE Stage 10D-26 — lossless handoff from formed physical records to Astral-1.
 *
 * This is an export adapter only. It does not modify the current game's
 * hard-coded Solar System or renderer. Physical SI values remain authoritative.
 */
import type { OrbitalBody } from "../physics";
import type { FinalizedPlanetarySystem } from "./system-finalization";

const AU_M = 149_597_870_700;
const EARTH_RADIUS_M = 6_371_008.4;

export interface FormationSystemExport {
  sourceSystemId: string;
  epochAgeSeconds: number;
  centralBody: {
    id: "sun";
    name: string;
    massKg: number;
    radiusM: number;
    luminosityW: number;
  };
  planets: readonly OrbitalBody[];
  presentation: readonly {
    id: string;
    classification: string;
    displayRadiusScale: number;
    semiMajorAxisAu: number;
  }[];
  caveats: readonly string[];
}

const CLASS_COLORS: Readonly<Record<string, string>> = Object.freeze({
  "mercury-like": "#92918c",
  rocky: "#4b8de0",
  "super-earth": "#d38b66",
  "ocean-world-candidate": "#2f9eb5",
  "icy-world": "#80c8d0",
  "mini-neptune": "#5a9bb5",
  "ice-giant": "#80c8d0",
  "gas-giant": "#c69b76",
  "dwarf-planet-candidate": "#b9a99b",
  unclassified: "#a0a0a0"
});

function displayName(id: string): string {
  return id.split(/[-_]+/).filter(Boolean)
    .map(part => part.charAt(0).toUpperCase() + part.slice(1))
    .join(" ") || "Unnamed planet";
}

/**
 * Converts bound PSFE planets into the same orbital-body shape consumed by
 * Astral-1's scene. The final osculating elements reconstruct each star-relative
 * position and velocity at the archived endpoint epoch.
 */
export function exportFormationSystemForAstral(
  system: FinalizedPlanetarySystem
): FormationSystemExport {
  const ordered = [...system.planets].sort((a, b) =>
    a.orbital.semiMajorAxisM - b.orbital.semiMajorAxisM || a.id.localeCompare(b.id)
  );
  const planets: OrbitalBody[] = ordered.map(body => {
    const classification = body.classification?.classification ?? "unclassified";
    return Object.freeze({
      id: body.id,
      name: displayName(body.id),
      parentId: "sun",
      massKg: body.massKg,
      radiusM: body.physicalRadiusM,
      color: CLASS_COLORS[classification] ?? CLASS_COLORS.unclassified,
      aM: body.orbital.semiMajorAxisM,
      e: body.orbital.eccentricity,
      inclinationRad: body.orbital.inclinationRad,
      nodeRad: body.orbital.longitudeAscendingNodeRad,
      argumentRad: body.orbital.argumentOfPeriapsisRad,
      meanAnomalyRad: body.orbital.meanAnomalyRad,
      periodSeconds: body.orbital.orbitalPeriodSeconds
    });
  });
  const presentation = ordered.map(body => {
    const classification = body.classification?.classification ?? "unclassified";
    const radiusEarth = body.physicalRadiusM / EARTH_RADIUS_M;
    return Object.freeze({
      id: body.id,
      classification,
      // Purely a render hint; never written back to physicalRadiusM.
      displayRadiusScale: Math.max(0.22, Math.min(12, Math.cbrt(radiusEarth) * 1.45)),
      semiMajorAxisAu: body.orbital.semiMajorAxisM / AU_M
    });
  });
  return Object.freeze({
    sourceSystemId: system.id,
    epochAgeSeconds: system.endpointAgeSeconds,
    centralBody: Object.freeze({
      id: "sun",
      name: system.stellar.name,
      massKg: system.stellar.massKg,
      radiusM: system.stellar.radiusM,
      luminosityW: system.stellar.luminosityW
    }),
    planets: Object.freeze(planets),
    presentation: Object.freeze(presentation),
    caveats: Object.freeze([
      "The current Astral-1 scene is not switched to this export; this adapter is a tested handoff contract only.",
      "Planetary spin periods, axial tilts, rings and satellites are not yet part of the global PSFE-to-renderer handoff.",
      "The star is normalized to the renderer's existing central-body ID 'sun'; its physical properties are retained."
    ])
  });
}
