/**
 * PSFE — Stage 7A: differentiated solid interiors.
 * Spherical, hydrostatic, composition-aware first-order model; SI units.
 * This module is headless and does not depend on the renderer or live N-body.
 */
import { DISK_G } from "./disk-model";
import type { SolidCompositionFractions } from "./planet-classification";

export type InteriorLayerKind = "iron-core" | "silicate-mantle" | "volatile-rich-layer";

export interface InteriorModelInput {
  id: string;
  totalMassKg: number;
  /** Primordial/secondary gas-envelope fraction of total planetary mass. */
  gasEnvelopeMassFraction: number;
  /** Normalized composition fractions within the solid component. */
  solidComposition: SolidCompositionFractions;
  surfaceTemperatureK: number;
  /** First-order mean radial geothermal gradient, K/m. */
  meanGeothermalGradientKPerM?: number;
  radialShellCountPerLayer?: number;
  maximumCompressionIterations?: number;
}

export interface InteriorLayerResult {
  kind: InteriorLayerKind;
  massKg: number;
  massFractionOfSolid: number;
  innerRadiusM: number;
  outerRadiusM: number;
  meanDensityKgM3: number;
  referenceBulkModulusPa: number;
}

export interface InteriorRadialSample {
  radiusM: number;
  enclosedMassKg: number;
  densityKgM3: number;
  pressurePa: number;
  temperatureK: number;
  layer: InteriorLayerKind;
}

export interface InteriorModelSnapshot {
  id: string;
  totalMassKg: number;
  solidMassKg: number;
  gasEnvelopeMassKg: number;
  physicalRadiusM: number;
  bulkDensityKgM3: number;
  centralPressurePa: number;
  centralTemperatureK: number;
  layers: readonly InteriorLayerResult[];
  radialProfile: readonly InteriorRadialSample[];
  massConservationErrorKg: number;
  compressionIterations: number;
  caveats: readonly string[];
}

interface LayerDefinition {
  kind: InteriorLayerKind;
  massKg: number;
  referenceDensityKgM3: number;
  bulkModulusPa: number;
}

interface Shell {
  layer: LayerDefinition;
  massKg: number;
  densityKgM3: number;
  innerRadiusM: number;
  outerRadiusM: number;
  enclosedMassKg: number;
  pressurePa: number;
}

const DEFAULTS = {
  meanGeothermalGradientKPerM: 5e-4,
  radialShellCountPerLayer: 32,
  maximumCompressionIterations: 12
} as const;

// The linearized rho(P) relation is only valid for modest compression.
// Limiting its fractional increment prevents the central-shell discretization
// from feeding an unphysical positive-feedback density runaway.
const MAXIMUM_LINEAR_COMPRESSION_FRACTION = 2;

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${name} must be finite and positive.`);
  }
}
function fraction(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0 || value > 1) {
    throw new RangeError(`${name} must be between 0 and 1.`);
  }
}
function buildShells(
  layers: readonly LayerDefinition[],
  densities: ReadonlyMap<InteriorLayerKind, number>,
  shellCount: number
): Shell[] {
  const shells: Shell[] = [];
  for (const layer of layers) {
    const density = densities.get(layer.kind)!;
    const shellMass = layer.massKg / shellCount;
    for (let index = 0; index < shellCount; index += 1) {
      shells.push({
        layer,
        massKg: index === shellCount - 1
          ? layer.massKg - shellMass * (shellCount - 1)
          : shellMass,
        densityKgM3: density,
        innerRadiusM: 0,
        outerRadiusM: 0,
        enclosedMassKg: 0,
        pressurePa: 0
      });
    }
  }
  let enclosedMass = 0;
  let enclosedVolume = 0;
  for (const shell of shells) {
    const volume = shell.massKg / shell.densityKgM3;
    shell.innerRadiusM = Math.cbrt(3 * enclosedVolume / (4 * Math.PI));
    enclosedVolume += volume;
    shell.outerRadiusM = Math.cbrt(3 * enclosedVolume / (4 * Math.PI));
    enclosedMass += shell.massKg;
    shell.enclosedMassKg = enclosedMass;
  }
  let pressure = 0;
  for (let index = shells.length - 1; index >= 0; index -= 1) {
    const shell = shells[index];
    const midpointRadius = Math.max((shell.innerRadiusM + shell.outerRadiusM) / 2, 1);
    const midpointMass = shell.enclosedMassKg - shell.massKg / 2;
    const deltaPressure = DISK_G * midpointMass * shell.massKg /
      (4 * Math.PI * Math.pow(midpointRadius, 4));
    shell.pressurePa = pressure + deltaPressure / 2;
    pressure += deltaPressure;
  }
  return shells;
}

/**
 * Builds a three-reservoir differentiated interior and a bounded radial profile.
 * Pressure compression uses a capped linearized bulk-modulus relation:
 * rho(P) = rho0 * (1 + min(P/K, 2)). This first-order closure is intentionally
 * bounded; it is not a high-pressure mineral-physics equation of state.
 */
export function modelPlanetaryInterior(input: InteriorModelInput): InteriorModelSnapshot {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  positive(input.totalMassKg, "totalMassKg");
  positive(input.surfaceTemperatureK, "surfaceTemperatureK");
  fraction(input.gasEnvelopeMassFraction, "gasEnvelopeMassFraction");

  const composition = input.solidComposition;
  const fractions = [composition.iron, composition.silicates, composition.waterIce, composition.carbonaceous];
  fractions.forEach((value, index) => fraction(value, `solidComposition[${index}]`));
  const compositionSum = fractions.reduce((sum, value) => sum + value, 0);
  if (Math.abs(compositionSum - 1) > 1e-6) {
    throw new RangeError("Solid composition fractions must sum to 1.");
  }

  const settings = {
    meanGeothermalGradientKPerM: input.meanGeothermalGradientKPerM ?? DEFAULTS.meanGeothermalGradientKPerM,
    radialShellCountPerLayer: input.radialShellCountPerLayer ?? DEFAULTS.radialShellCountPerLayer,
    maximumCompressionIterations: input.maximumCompressionIterations ?? DEFAULTS.maximumCompressionIterations
  };
  positive(settings.meanGeothermalGradientKPerM, "meanGeothermalGradientKPerM");
  positive(settings.radialShellCountPerLayer, "radialShellCountPerLayer");
  positive(settings.maximumCompressionIterations, "maximumCompressionIterations");
  if (!Number.isInteger(settings.radialShellCountPerLayer) ||
      settings.radialShellCountPerLayer < 8 || settings.radialShellCountPerLayer > 128) {
    throw new RangeError("radialShellCountPerLayer must be an integer from 8 to 128.");
  }
  if (!Number.isInteger(settings.maximumCompressionIterations) ||
      settings.maximumCompressionIterations > 40) {
    throw new RangeError("maximumCompressionIterations must be an integer from 1 to 40.");
  }

  const solidMassKg = input.totalMassKg * (1 - input.gasEnvelopeMassFraction);
  if (solidMassKg <= 0) throw new RangeError("A solid interior requires a non-zero solid mass.");
  const ironMass = solidMassKg * composition.iron;
  const silicateMass = solidMassKg * composition.silicates;
  const waterMass = solidMassKg * composition.waterIce;
  const carbonMass = solidMassKg * composition.carbonaceous;
  const volatileMass = waterMass + carbonMass;

  const layers: LayerDefinition[] = [];
  if (ironMass > 0) layers.push({
    kind: "iron-core", massKg: ironMass, referenceDensityKgM3: 7800, bulkModulusPa: 160e9
  });
  if (silicateMass > 0) layers.push({
    kind: "silicate-mantle", massKg: silicateMass, referenceDensityKgM3: 3500, bulkModulusPa: 250e9
  });
  if (volatileMass > 0) {
    const referenceVolume = waterMass / 1200 + carbonMass / 1600;
    layers.push({
      kind: "volatile-rich-layer",
      massKg: volatileMass,
      referenceDensityKgM3: volatileMass / referenceVolume,
      bulkModulusPa: 15e9
    });
  }
  if (layers.length === 0) throw new RangeError("At least one solid material component is required.");

  const densities = new Map(layers.map(layer => [layer.kind, layer.referenceDensityKgM3]));
  let shells: Shell[] = [];
  let iterations = 0;
  for (; iterations < settings.maximumCompressionIterations; iterations += 1) {
    shells = buildShells(layers, densities, settings.radialShellCountPerLayer);
    let maximumRelativeChange = 0;
    for (const layer of layers) {
      const layerShells = shells.filter(shell => shell.layer.kind === layer.kind);
      const meanPressure = layerShells.reduce((sum, shell) => sum + shell.pressurePa, 0) /
        layerShells.length;
      const compressionFraction = Math.min(
        meanPressure / layer.bulkModulusPa,
        MAXIMUM_LINEAR_COMPRESSION_FRACTION
      );
      const nextDensity = layer.referenceDensityKgM3 * (1 + compressionFraction);
      const previousDensity = densities.get(layer.kind)!;
      maximumRelativeChange = Math.max(maximumRelativeChange,
        Math.abs(nextDensity - previousDensity) / previousDensity);
      densities.set(layer.kind, nextDensity);
    }
    if (maximumRelativeChange < 1e-7) {
      iterations += 1;
      break;
    }
  }
  shells = buildShells(layers, densities, settings.radialShellCountPerLayer);
  const outermost = shells[shells.length - 1];
  const physicalRadiusM = outermost.outerRadiusM;
  const centralPressurePa = shells[0].pressurePa +
    DISK_G * shells[0].enclosedMassKg * shells[0].massKg /
      (8 * Math.PI * Math.pow(Math.max(shells[0].innerRadiusM + shells[0].outerRadiusM / 2, 1), 4));
  const centralTemperatureK = input.surfaceTemperatureK +
    settings.meanGeothermalGradientKPerM * physicalRadiusM;
  const radialProfile = shells.map(shell => {
    const radiusM = (shell.innerRadiusM + shell.outerRadiusM) / 2;
    return Object.freeze({
      radiusM,
      enclosedMassKg: shell.enclosedMassKg,
      densityKgM3: shell.densityKgM3,
      pressurePa: shell.pressurePa,
      temperatureK: input.surfaceTemperatureK +
        settings.meanGeothermalGradientKPerM * (physicalRadiusM - radiusM),
      layer: shell.layer.kind
    });
  });
  const layerResults: InteriorLayerResult[] = [];
  for (const layer of layers) {
    const layerShells = shells.filter(shell => shell.layer.kind === layer.kind);
    layerResults.push(Object.freeze({
      kind: layer.kind,
      massKg: layer.massKg,
      massFractionOfSolid: layer.massKg / solidMassKg,
      innerRadiusM: layerShells[0].innerRadiusM,
      outerRadiusM: layerShells[layerShells.length - 1].outerRadiusM,
      meanDensityKgM3: densities.get(layer.kind)!,
      referenceBulkModulusPa: layer.bulkModulusPa
    }));
  }
  const accountedSolidMass = layers.reduce((sum, layer) => sum + layer.massKg, 0);
  const massConservationErrorKg = accountedSolidMass - solidMassKg;
  const caveats = [
    "Spherical hydrostatic structure; rotation, tides, nonsphericity and lateral mantle convection are omitted.",
    "Three bulk reservoirs are used: iron, silicates, and a combined water/carbonaceous volatile-rich layer.",
    "Pressure compression uses a capped linearized bulk-modulus closure; high-pressure phase transitions and mineral-specific equations of state are not resolved.",
    "Temperature is a prescribed mean radial geothermal gradient; this is not a time-dependent thermal-convection solver.",
    "The gas envelope is accounted for in the mass budget but its radial structure is modeled separately by Stage 7B."
  ];

  return Object.freeze({
    id: input.id,
    totalMassKg: input.totalMassKg,
    solidMassKg,
    gasEnvelopeMassKg: input.totalMassKg - solidMassKg,
    physicalRadiusM,
    bulkDensityKgM3: solidMassKg / ((4 / 3) * Math.PI * physicalRadiusM ** 3),
    centralPressurePa: Math.max(centralPressurePa, shells[0].pressurePa),
    centralTemperatureK,
    layers: Object.freeze(layerResults),
    radialProfile: Object.freeze(radialProfile),
    massConservationErrorKg,
    compressionIterations: iterations,
    caveats: Object.freeze(caveats)
  });
}