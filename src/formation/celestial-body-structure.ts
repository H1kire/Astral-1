/**
 * PSFE — resolved bulk structure for modeled celestial bodies.
 *
 * A reusable, SI-only structure ledger for stars, planets, moons, minor bodies,
 * rings and debris. It accepts only explicitly supplied layer data: it never
 * guesses chemistry, density, temperature or a body's missing mass.
 */
export type CelestialBodyKind =
  | "star" | "stellar-remnant" | "planet" | "dwarf-planet" | "moon"
  | "asteroid" | "comet" | "ring-system" | "debris-cloud" | "disk";

export type StructureGeometry = "spherical" | "annular" | "irregular" | "unresolved";

export interface CelestialMaterialFraction {
  materialId: string;
  massFraction: number;
}

export interface CelestialStructureLayerInput {
  id: string;
  massKg: number;
  phase: "solid" | "liquid" | "gas" | "plasma" | "mixed" | "unknown";
  /** Required for resolved spherical layers; optional for unresolved reservoirs. */
  bulkDensityKgM3?: number;
  /** Optional mass-weighted state supplied by the relevant physics solver. */
  temperatureK?: number;
  pressurePa?: number;
  composition: readonly CelestialMaterialFraction[];
}

export interface CelestialBodyStructureInput {
  bodyId: string;
  bodyKind: CelestialBodyKind;
  geometry: StructureGeometry;
  totalMassKg: number;
  layers: readonly CelestialStructureLayerInput[];
  relativeMassTolerance?: number;
}

export interface CelestialStructureLayerSnapshot extends CelestialStructureLayerInput {
  innerRadiusM: number | null;
  outerRadiusM: number | null;
  volumeM3: number | null;
}

export interface CelestialBodyStructureSnapshot {
  bodyId: string;
  bodyKind: CelestialBodyKind;
  geometry: StructureGeometry;
  totalMassKg: number;
  accountedMassKg: number;
  massConservationErrorKg: number;
  volumeM3: number | null;
  equivalentRadiusM: number | null;
  layers: readonly CelestialStructureLayerSnapshot[];
  caveats: readonly string[];
}

const positive = (value: number, name: string): void => {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(name + " must be finite and positive.");
};
const nonNegative = (value: number, name: string): void => {
  if (!Number.isFinite(value) || value < 0) throw new RangeError(name + " must be finite and non-negative.");
};

/**
 * Validates a layer-by-layer mass budget and, where densities are supplied,
 * computes concentric spherical shells by volume addition. Annular, irregular
 * and unresolved objects retain their material ledger without a fake radius.
 */
export function buildCelestialBodyStructure(
  input: CelestialBodyStructureInput
): CelestialBodyStructureSnapshot {
  if (!input.bodyId.trim()) throw new RangeError("bodyId must not be empty.");
  positive(input.totalMassKg, "totalMassKg");
  if (input.layers.length === 0) throw new RangeError("At least one structure layer is required.");
  const tolerance = input.relativeMassTolerance ?? 1e-9;
  if (!Number.isFinite(tolerance) || tolerance < 0 || tolerance > 1e-3) {
    throw new RangeError("relativeMassTolerance must be between 0 and 1e-3.");
  }
  const ids = new Set<string>();
  let accountedMassKg = 0;
  let cumulativeVolumeM3 = 0;
  const spherical = input.geometry === "spherical";
  const layers = input.layers.map(layer => {
    if (!layer.id.trim() || ids.has(layer.id)) throw new RangeError("Layer IDs must be non-empty and unique.");
    ids.add(layer.id);
    positive(layer.massKg, layer.id + ".massKg");
    if (layer.temperatureK !== undefined) positive(layer.temperatureK, layer.id + ".temperatureK");
    if (layer.pressurePa !== undefined) nonNegative(layer.pressurePa, layer.id + ".pressurePa");
    if (layer.composition.length === 0) throw new RangeError(layer.id + " requires explicit composition fractions.");
    const materialIds = new Set<string>();
    let fractionTotal = 0;
    for (const component of layer.composition) {
      if (!component.materialId.trim() || materialIds.has(component.materialId)) {
        throw new RangeError(layer.id + " material IDs must be non-empty and unique.");
      }
      materialIds.add(component.materialId);
      nonNegative(component.massFraction, layer.id + "." + component.materialId + ".massFraction");
      fractionTotal += component.massFraction;
    }
    if (Math.abs(fractionTotal - 1) > 1e-8) {
      throw new RangeError(layer.id + " composition fractions must sum to one.");
    }
    let volumeM3: number | null = null;
    let innerRadiusM: number | null = null;
    let outerRadiusM: number | null = null;
    if (layer.bulkDensityKgM3 !== undefined) {
      positive(layer.bulkDensityKgM3, layer.id + ".bulkDensityKgM3");
      volumeM3 = layer.massKg / layer.bulkDensityKgM3;
    } else if (spherical) {
      throw new RangeError("Spherical layer " + layer.id + " requires bulkDensityKgM3.");
    }
    if (spherical && volumeM3 !== null) {
      innerRadiusM = Math.cbrt(3 * cumulativeVolumeM3 / (4 * Math.PI));
      cumulativeVolumeM3 += volumeM3;
      outerRadiusM = Math.cbrt(3 * cumulativeVolumeM3 / (4 * Math.PI));
    }
    accountedMassKg += layer.massKg;
    return Object.freeze({ ...layer, composition: Object.freeze(layer.composition.map(c => Object.freeze({ ...c }))), innerRadiusM, outerRadiusM, volumeM3 });
  });
  const massConservationErrorKg = accountedMassKg - input.totalMassKg;
  if (Math.abs(massConservationErrorKg) > tolerance * Math.max(1, input.totalMassKg)) {
    throw new RangeError("Structure layers do not close the body's total mass.");
  }
  const volumeM3 = spherical ? cumulativeVolumeM3 : null;
  return Object.freeze({
    bodyId: input.bodyId,
    bodyKind: input.bodyKind,
    geometry: input.geometry,
    totalMassKg: input.totalMassKg,
    accountedMassKg,
    massConservationErrorKg,
    volumeM3,
    equivalentRadiusM: volumeM3 === null ? null : Math.cbrt(3 * volumeM3 / (4 * Math.PI)),
    layers: Object.freeze(layers),
    caveats: Object.freeze([
      "Layer chemistry and state are only as detailed as the explicitly supplied upstream model; no elemental abundances are inferred.",
      "Spherical radii are volume-equivalent concentric shells, not a rotating or tidally distorted hydrostatic solution.",
      "Non-spherical and unresolved geometries intentionally do not receive a fabricated equivalent physical radius."
    ])
  });
}
