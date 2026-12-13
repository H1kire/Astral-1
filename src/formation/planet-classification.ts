/**
 * PSFE — Stage 5: composition- and envelope-based planetary classification.
 * Deterministic, renderer-independent, SI units throughout.
 *
 * Stage 4 does not yet resolve embryo composition or gas capture. Those values
 * are therefore explicit inputs rather than silently invented defaults.
 */
export const EARTH_MASS_KG = 5.9722e24;
export const JUPITER_MASS_KG = 1.89813e27;

export type PlanetClass =
  | "mercury-like"
  | "rocky"
  | "super-earth"
  | "ocean-world-candidate"
  | "icy-world"
  | "mini-neptune"
  | "ice-giant"
  | "gas-giant"
  | "dwarf-planet-candidate";

export interface SolidCompositionFractions {
  iron: number;
  silicates: number;
  waterIce: number;
  carbonaceous: number;
}

export interface PlanetClassificationInput {
  id: string;
  massKg: number;
  physicalRadiusM: number;
  semiMajorAxisM: number;
  equilibriumTemperatureK: number;
  /** Mass fraction of the complete body in a primordial/secondary gas envelope. */
  gasEnvelopeMassFraction: number;
  /** Normalized mass fractions within the solid component (must sum to 1). */
  solidComposition: SolidCompositionFractions;
  /** Optional evidence from a later shape/interior model; not inferred from mass alone. */
  hydrostaticEquilibriumLikely?: boolean;
}

export interface PlanetClassificationResult {
  id: string;
  classification: PlanetClass;
  massEarth: number;
  massJupiter: number;
  bulkDensityKgM3: number;
  gasEnvelopeMassFraction: number;
  waterIceMassFraction: number;
  volatileSolidMassFraction: number;
  confidence: "high" | "moderate" | "low";
  rationale: readonly string[];
  caveats: readonly string[];
}

const FRACTION_TOLERANCE = 1e-6;
const MAX_MASS_FRACTION = 1;

function finitePositive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${name} must be finite and positive.`);
  }
}

function fraction(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0 || value > MAX_MASS_FRACTION) {
    throw new RangeError(`${name} must be between 0 and 1.`);
  }
}

/**
 * Classifies one formed body from its physical state.
 *
 * Thresholds are intentionally broad formation-regime boundaries, not IAU
 * definitions or a substitute for a differentiated interior/equation-of-state
 * solver. Composition fractions refer to the solid component; the gas-envelope
 * fraction refers to the complete body's mass.
 */
export function classifyPlanet(input: PlanetClassificationInput): PlanetClassificationResult {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  finitePositive(input.massKg, "massKg");
  finitePositive(input.physicalRadiusM, "physicalRadiusM");
  finitePositive(input.semiMajorAxisM, "semiMajorAxisM");
  finitePositive(input.equilibriumTemperatureK, "equilibriumTemperatureK");
  fraction(input.gasEnvelopeMassFraction, "gasEnvelopeMassFraction");

  const composition = input.solidComposition;
  const components = [
    composition.iron,
    composition.silicates,
    composition.waterIce,
    composition.carbonaceous
  ];
  components.forEach((value, index) => fraction(value, `solidComposition[${index}]`));
  const compositionSum = components.reduce((sum, value) => sum + value, 0);
  if (Math.abs(compositionSum - 1) > FRACTION_TOLERANCE) {
    throw new RangeError("Solid composition fractions must sum to 1.");
  }

  const massEarth = input.massKg / EARTH_MASS_KG;
  const massJupiter = input.massKg / JUPITER_MASS_KG;
  const bulkDensityKgM3 = input.massKg /
    ((4 / 3) * Math.PI * input.physicalRadiusM ** 3);
  const envelope = input.gasEnvelopeMassFraction;
  const water = composition.waterIce * (1 - envelope);
  const volatile = (composition.waterIce + composition.carbonaceous) * (1 - envelope);
  const rationale: string[] = [];
  const caveats: string[] = [];
  let classification: PlanetClass;
  let confidence: PlanetClassificationResult["confidence"] = "moderate";

  if (massEarth < 0.1 && input.hydrostaticEquilibriumLikely === true) {
    classification = "dwarf-planet-candidate";
    rationale.push("Low planetary mass and supplied evidence that self-gravity may have rounded the body.");
    caveats.push("Dwarf-planet status also requires orbital-clearing and orbital-context criteria not modeled here.");
  } else if (massEarth < 0.1 && volatile >= 0.2) {
    classification = "dwarf-planet-candidate";
    rationale.push("Small, volatile-rich body is a plausible dwarf-planet candidate.");
    caveats.push("Hydrostatic equilibrium and orbital-clearing criteria are not resolved by this stage.");
    confidence = "low";
  } else if (massEarth >= 30 && envelope >= 0.1) {
    classification = "gas-giant";
    rationale.push("High total mass (at least 30 Earth masses) and a substantial gas envelope.");
  } else if (massEarth >= 5 && massEarth < 30 && envelope >= 0.01 && volatile >= 0.2) {
    classification = "ice-giant";
    rationale.push("Intermediate giant-planet mass, measurable gas envelope and volatile-rich solid component.");
  } else if (massEarth >= 2 && envelope >= 0.01) {
    classification = "mini-neptune";
    rationale.push("Planetary mass and a measurable low-to-moderate-mass gas envelope.");
  } else if (water >= 0.35 && envelope < 0.01) {
    classification = "ocean-world-candidate";
    rationale.push("Water ice accounts for at least 35% of total body mass, with no substantial gas envelope.");
    caveats.push("The model tracks bulk water inventory, not liquid phase, ocean depth, pressure or surface state; an actual liquid ocean is not proven.");
  } else if (volatile >= 0.35 && envelope < 0.01) {
    classification = "icy-world";
    rationale.push("Water ice and carbonaceous solids dominate the volatile-rich solid inventory.");
  } else if (composition.iron >= 0.45 && massEarth <= 2 && envelope < 0.01) {
    classification = "mercury-like";
    rationale.push("Iron-rich solid composition and terrestrial-scale mass.");
  } else if (massEarth < 2 && envelope < 0.01) {
    classification = "rocky";
    rationale.push("Low-mass, predominantly refractory solid body without a substantial gas envelope.");
  } else {
    classification = "super-earth";
    rationale.push("High-mass solid-dominated planet, without the envelope fraction required for a Neptune-like classification.");
  }

  if (input.equilibriumTemperatureK > 1000 && volatile > 0.2) {
    caveats.push("High equilibrium temperature may drive volatile loss; this classification uses supplied bulk composition and does not calculate atmospheric escape.");
    confidence = "low";
  }
  if (input.equilibriumTemperatureK < 80 && water > 0.2) {
    rationale.push("Low equilibrium temperature is compatible with long-term retention of water ice.");
  }
  if (bulkDensityKgM3 < 500 || bulkDensityKgM3 > 25000) {
    caveats.push("Derived bulk density is outside the broad range expected for ordinary planetary bodies; verify mass, radius and composition inputs.");
    confidence = "low";
  }
  if (envelope > 0 && envelope < 0.01) {
    caveats.push("A trace envelope is represented, but this classifier treats it as insufficient for a Neptune-like class.");
  }

  return Object.freeze({
    id: input.id,
    classification,
    massEarth,
    massJupiter,
    bulkDensityKgM3,
    gasEnvelopeMassFraction: envelope,
    waterIceMassFraction: water,
    volatileSolidMassFraction: volatile,
    confidence,
    rationale: Object.freeze(rationale),
    caveats: Object.freeze(caveats)
  });
}
