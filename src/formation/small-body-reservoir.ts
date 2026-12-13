/**
 * PSFE — Stage 8E: statistical reservoirs of leftover small bodies.
 * Annular solid mass is partitioned into belts and cometary reservoirs;
 * size distributions are statistical, not individually spawned particles.
 */
export interface SmallBodyComposition {
  silicates: number;
  carbonaceous: number;
  waterIce: number;
  metals: number;
}
export type SmallBodyReservoirKind =
  | "asteroid-belt"
  | "classical-kuiper-belt"
  | "scattered-disk"
  | "detached-comet-reservoir";

export interface SmallBodyRegionInput {
  id: string;
  kind: SmallBodyReservoirKind;
  innerRadiusM: number;
  outerRadiusM: number;
  /** Fraction of this region's residual solids surviving long-term clearing. */
  retentionFraction: number;
  bulkDensityKgM3: number;
  minimumBodyRadiusM: number;
  maximumBodyRadiusM: number;
  differentialSizeExponent: number;
  sizeBinCount?: number;
  composition: SmallBodyComposition;
}
export interface EjectedSmallBodyInput {
  id: string;
  massKg: number;
}
export interface SmallBodyReservoirInput {
  id: string;
  radialEdgesM: readonly number[];
  residualSolidSurfaceDensityKgM2: readonly number[];
  regions: readonly SmallBodyRegionInput[];
  ejectedBodies?: readonly EjectedSmallBodyInput[];
}
export interface SmallBodySizeBin {
  minimumRadiusM: number;
  maximumRadiusM: number;
  expectedObjectCount: number;
  massKg: number;
}
export interface SmallBodyReservoir {
  id: string;
  kind: SmallBodyReservoirKind;
  innerRadiusM: number;
  outerRadiusM: number;
  sourceMassKg: number;
  retainedMassKg: number;
  dynamicallyClearedMassKg: number;
  expectedObjectCount: number;
  bulkDensityKgM3: number;
  differentialSizeExponent: number;
  composition: SmallBodyComposition;
  sizeBins: readonly SmallBodySizeBin[];
}
export interface SmallBodyReservoirSnapshot {
  id: string;
  initialResidualDiskMassKg: number;
  assignedSourceMassKg: number;
  retainedReservoirMassKg: number;
  dynamicallyClearedMassKg: number;
  unassignedDiskMassKg: number;
  ejectedBodyCount: number;
  ejectedMassKg: number;
  massConservationErrorKg: number;
  reservoirs: readonly SmallBodyReservoir[];
  caveats: readonly string[];
}

const DEFAULT_SIZE_BIN_COUNT = 8;
const PI_4_OVER_3 = (4 / 3) * Math.PI;

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${name} must be finite and positive.`);
  }
}
function nonNegative(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0) {
    throw new RangeError(`${name} must be finite and non-negative.`);
  }
}
function fraction(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0 || value > 1) {
    throw new RangeError(`${name} must be between 0 and 1.`);
  }
}
function composition(value: SmallBodyComposition, name: string): SmallBodyComposition {
  const values = [value.silicates, value.carbonaceous, value.waterIce, value.metals];
  values.forEach((part, index) => fraction(part, `${name}[${index}]`));
  if (Math.abs(values.reduce((sum, part) => sum + part, 0) - 1) > 1e-6) {
    throw new RangeError(`${name} fractions must sum to 1.`);
  }
  return Object.freeze({ ...value });
}
function powerIntegral(lower: number, upper: number, exponent: number): number {
  return (upper ** exponent - lower ** exponent) / exponent;
}
function annularMass(surfaceDensityKgM2: number, innerRadiusM: number, outerRadiusM: number): number {
  return outerRadiusM > innerRadiusM
    ? Math.PI * surfaceDensityKgM2 * (outerRadiusM ** 2 - innerRadiusM ** 2)
    : 0;
}
function sizeDistribution(
  massKg: number,
  densityKgM3: number,
  minimumRadiusM: number,
  maximumRadiusM: number,
  exponent: number,
  binCount: number
): { expectedObjectCount: number; bins: readonly SmallBodySizeBin[] } {
  if (massKg <= 0) return { expectedObjectCount: 0, bins: Object.freeze([]) };
  const numberIntegral = powerIntegral(
    minimumRadiusM, maximumRadiusM, 1 - exponent
  );
  const massIntegral = powerIntegral(
    minimumRadiusM, maximumRadiusM, 4 - exponent
  );
  const particleMassFactor = PI_4_OVER_3 * densityKgM3;
  const normalization = massKg / (particleMassFactor * massIntegral);
  const bins: SmallBodySizeBin[] = [];
  for (let index = 0; index < binCount; index += 1) {
    const lower = minimumRadiusM *
      Math.pow(maximumRadiusM / minimumRadiusM, index / binCount);
    const upper = minimumRadiusM *
      Math.pow(maximumRadiusM / minimumRadiusM, (index + 1) / binCount);
    const count = normalization * powerIntegral(lower, upper, 1 - exponent);
    const binMass = normalization * particleMassFactor *
      powerIntegral(lower, upper, 4 - exponent);
    bins.push(Object.freeze({
      minimumRadiusM: lower,
      maximumRadiusM: upper,
      expectedObjectCount: count,
      massKg: binMass
    }));
  }
  return {
    expectedObjectCount: normalization * numberIntegral,
    bins: Object.freeze(bins)
  };
}

/**
 * Partitions a piecewise-constant residual solid disk into non-overlapping
 * user-defined asteroid/Kuiper/scattered/comet regions and derives statistical
 * power-law size distributions for each retained reservoir.
 */
export function buildSmallBodyReservoirs(
  input: SmallBodyReservoirInput
): SmallBodyReservoirSnapshot {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  if (input.radialEdgesM.length < 2 ||
      input.residualSolidSurfaceDensityKgM2.length !== input.radialEdgesM.length - 1) {
    throw new RangeError("radialEdgesM must contain one more value than residualSolidSurfaceDensityKgM2.");
  }
  input.radialEdgesM.forEach((radius, index) => {
    positive(radius, `radialEdgesM[${index}]`);
    if (index > 0 && radius <= input.radialEdgesM[index - 1]) {
      throw new RangeError("radialEdgesM must be strictly increasing.");
    }
  });
  input.residualSolidSurfaceDensityKgM2.forEach((density, index) =>
    nonNegative(density, `residualSolidSurfaceDensityKgM2[${index}]`)
  );
  if (input.regions.length === 0 || input.regions.length > 16) {
    throw new RangeError("regions must contain between 1 and 16 entries.");
  }

  const sortedRegions = [...input.regions].sort((a, b) =>
    a.innerRadiusM - b.innerRadiusM || a.id.localeCompare(b.id)
  );
  const ids = new Set<string>();
  for (let index = 0; index < sortedRegions.length; index += 1) {
    const region = sortedRegions[index];
    if (!region.id.trim() || ids.has(region.id)) {
      throw new RangeError("Small-body region IDs must be non-empty and unique.");
    }
    ids.add(region.id);
    positive(region.innerRadiusM, `${region.id}.innerRadiusM`);
    positive(region.outerRadiusM, `${region.id}.outerRadiusM`);
    if (region.outerRadiusM <= region.innerRadiusM) {
      throw new RangeError(`${region.id} must have outerRadiusM greater than innerRadiusM.`);
    }
    if (index > 0 && region.innerRadiusM < sortedRegions[index - 1].outerRadiusM) {
      throw new RangeError("Small-body reservoir regions cannot overlap.");
    }
    fraction(region.retentionFraction, `${region.id}.retentionFraction`);
    positive(region.bulkDensityKgM3, `${region.id}.bulkDensityKgM3`);
    positive(region.minimumBodyRadiusM, `${region.id}.minimumBodyRadiusM`);
    positive(region.maximumBodyRadiusM, `${region.id}.maximumBodyRadiusM`);
    if (region.maximumBodyRadiusM <= region.minimumBodyRadiusM) {
      throw new RangeError(`${region.id} maximumBodyRadiusM must exceed minimumBodyRadiusM.`);
    }
    if (!Number.isFinite(region.differentialSizeExponent) ||
        region.differentialSizeExponent <= 1.05 ||
        region.differentialSizeExponent >= 3.95) {
      throw new RangeError(`${region.id} differentialSizeExponent must lie between 1.05 and 3.95.`);
    }
    const bins = region.sizeBinCount ?? DEFAULT_SIZE_BIN_COUNT;
    if (!Number.isInteger(bins) || bins < 2 || bins > 32) {
      throw new RangeError(`${region.id} sizeBinCount must be an integer from 2 to 32.`);
    }
    composition(region.composition, `${region.id}.composition`);
  }

  let initialResidualDiskMassKg = 0;
  for (let index = 0; index < input.residualSolidSurfaceDensityKgM2.length; index += 1) {
    initialResidualDiskMassKg += annularMass(
      input.residualSolidSurfaceDensityKgM2[index],
      input.radialEdgesM[index],
      input.radialEdgesM[index + 1]
    );
  }

  let assignedSourceMassKg = 0;
  let retainedReservoirMassKg = 0;
  let dynamicallyClearedMassKg = 0;
  const reservoirs: SmallBodyReservoir[] = [];
  for (const region of sortedRegions) {
    let sourceMassKg = 0;
    for (let index = 0; index < input.residualSolidSurfaceDensityKgM2.length; index += 1) {
      const inner = Math.max(input.radialEdgesM[index], region.innerRadiusM);
      const outer = Math.min(input.radialEdgesM[index + 1], region.outerRadiusM);
      sourceMassKg += annularMass(
        input.residualSolidSurfaceDensityKgM2[index], inner, outer
      );
    }
    const retainedMassKg = sourceMassKg * region.retentionFraction;
    const dynamicallyClearedMassKg = sourceMassKg - retainedMassKg;
    const distribution = sizeDistribution(
      retainedMassKg,
      region.bulkDensityKgM3,
      region.minimumBodyRadiusM,
      region.maximumBodyRadiusM,
      region.differentialSizeExponent,
      region.sizeBinCount ?? DEFAULT_SIZE_BIN_COUNT
    );
    assignedSourceMassKg += sourceMassKg;
    retainedReservoirMassKg += retainedMassKg;
    // Accumulate per-region cleared mass into the global ledger below.
    reservoirs.push(Object.freeze({
      id: region.id,
      kind: region.kind,
      innerRadiusM: region.innerRadiusM,
      outerRadiusM: region.outerRadiusM,
      sourceMassKg,
      retainedMassKg,
      dynamicallyClearedMassKg,
      expectedObjectCount: distribution.expectedObjectCount,
      bulkDensityKgM3: region.bulkDensityKgM3,
      differentialSizeExponent: region.differentialSizeExponent,
      composition: Object.freeze({ ...region.composition }),
      sizeBins: distribution.bins
    }));
  }
  dynamicallyClearedMassKg = reservoirs.reduce(
    (sum, reservoir) => sum + reservoir.dynamicallyClearedMassKg, 0
  );
  const unassignedDiskMassKg = Math.max(
    0, initialResidualDiskMassKg - assignedSourceMassKg
  );
  const accountedMassKg = retainedReservoirMassKg +
    dynamicallyClearedMassKg + unassignedDiskMassKg;
  const massConservationErrorKg = initialResidualDiskMassKg - accountedMassKg;

  const ejectedBodies = input.ejectedBodies ?? [];
  const ejectedIds = new Set<string>();
  let ejectedMassKg = 0;
  for (const body of ejectedBodies) {
    if (!body.id.trim() || ejectedIds.has(body.id)) {
      throw new RangeError("Ejected small-body IDs must be non-empty and unique.");
    }
    ejectedIds.add(body.id);
    nonNegative(body.massKg, `${body.id}.massKg`);
    ejectedMassKg += body.massKg;
  }

  return Object.freeze({
    id: input.id,
    initialResidualDiskMassKg,
    assignedSourceMassKg,
    retainedReservoirMassKg,
    dynamicallyClearedMassKg,
    unassignedDiskMassKg,
    ejectedBodyCount: ejectedBodies.length,
    ejectedMassKg,
    massConservationErrorKg,
    reservoirs: Object.freeze(reservoirs),
    caveats: Object.freeze([
      "The residual disk is represented by annulus-averaged surface density; individual planetesimal orbits and collisional histories are not integrated.",
      "Retention fractions are explicit dynamical-survival inputs. This module does not independently simulate long-term secular chaos, resonance sweeping or planetary scattering.",
      "Size distributions are statistical power laws and expected counts may be non-integer; no individual asteroids, KBOs or comets are spawned.",
      "A detached-comet reservoir is a parameterized distant bound population, not a dynamically formed Oort cloud. Galactic tides, stellar passages and external capture are not modeled.",
      "Ejected bodies are reported separately from the residual-disk mass ledger because their masses may already have been removed by earlier formation/dynamics stages."
    ])
  });
}
