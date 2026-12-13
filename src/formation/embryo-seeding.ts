/**
 * PSFE — Stage 4A: deterministic embryo seed extraction from planetesimal peaks.
 * Seeds are taken from the local reservoir; their mass is never duplicated.
 */
import type { ProtoplanetaryDisk } from "./disk-model";
import type { PlanetesimalFormationSnapshot } from "./planetesimal-formation";
import type { EmbryoSeed } from "./embryo-accretion";

export interface EmbryoSeedingOptions {
  targetSeedMassKg?: number;
  minimumSeedMassKg?: number;
  maximumCellMassFraction?: number;
  minimumPeakContrast?: number;
  minimumSpacingMutualHillRadii?: number;
  maximumEmbryos?: number;
  /** Use every streaming-unstable cell instead of only radial local maxima. */
  candidateMode?: "local-maxima" | "all-unstable-cells";
}
export interface EmbryoSeedingResult {
  seeds: readonly EmbryoSeed[];
  remainingPlanetesimals: PlanetesimalFormationSnapshot;
  seededMassKg: number;
  selectedCellIndices: readonly number[];
}
function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be finite and positive.`);
}
function area(inner: number, outer: number): number { return Math.PI * (outer * outer - inner * inner); }

/**
 * Selects radial local maxima or all streaming-unstable cells, ranks them by
 * concentration, and extracts a bounded seed mass from each selected cell.
 * The process is deterministic and consumes the reservoir mass it seeds.
 */
export function seedEmbryosFromPlanetesimals(
  disk: ProtoplanetaryDisk,
  source: PlanetesimalFormationSnapshot,
  options: EmbryoSeedingOptions = {}
): EmbryoSeedingResult {
  const targetMass = options.targetSeedMassKg ?? 1e20;
  const minimumMass = options.minimumSeedMassKg ?? 1e18;
  const maximumFraction = options.maximumCellMassFraction ?? 0.1;
  const peakContrast = options.minimumPeakContrast ?? 1.05;
  const spacing = options.minimumSpacingMutualHillRadii ?? 8;
  const maximumEmbryos = options.maximumEmbryos ?? 64;
  const candidateMode = options.candidateMode ?? "local-maxima";
  if (candidateMode !== "local-maxima" && candidateMode !== "all-unstable-cells") {
    throw new RangeError("candidateMode must be local-maxima or all-unstable-cells.");
  }
  positive(targetMass, "targetSeedMassKg");
  positive(minimumMass, "minimumSeedMassKg");
  positive(peakContrast, "minimumPeakContrast");
  positive(spacing, "minimumSpacingMutualHillRadii");
  positive(maximumEmbryos, "maximumEmbryos");
  if (maximumFraction <= 0 || maximumFraction > 0.5 || !Number.isFinite(maximumFraction)) {
    throw new RangeError("maximumCellMassFraction must be in (0, 0.5].");
  }
  if (maximumEmbryos < 1 || !Number.isInteger(maximumEmbryos)) {
    throw new RangeError("maximumEmbryos must be a positive integer.");
  }
  if (source.planetesimalSurfaceDensityKgM2.length !== 128 ||
      source.remainingDustSurfaceDensityKgM2.length !== 128) {
    throw new RangeError("Planetesimal snapshot must contain 128 radial cells.");
  }
  const edges = disk.summary.radialGrid;
  const sigma = [...source.planetesimalSurfaceDensityKgM2];
  const peaks: { index: number; radiusM: number; cellMassKg: number; seedMassKg: number; sigma: number }[] = [];
  for (let i = 0; i < sigma.length; i += 1) {
    const value = sigma[i];
    if (!Number.isFinite(value) || value < 0) throw new RangeError(`Invalid planetesimal density in cell ${i}.`);
    if (value <= 0) continue;
    const previous = i === 0 ? 0 : sigma[i - 1];
    const next = i === sigma.length - 1 ? 0 : sigma[i + 1];
    if (candidateMode === "local-maxima" &&
        (value < previous * peakContrast || value < next * peakContrast)) continue;
    const cellMassKg = value * area(edges[i], edges[i + 1]);
    const seedMassKg = Math.min(targetMass, cellMassKg * maximumFraction);
    if (seedMassKg < minimumMass) continue;
    peaks.push({ index: i, radiusM: Math.sqrt(edges[i] * edges[i + 1]), cellMassKg, seedMassKg, sigma: value });
  }
  peaks.sort((a, b) => b.sigma - a.sigma || a.radiusM - b.radiusM);

  const seeds: EmbryoSeed[] = [];
  const selectedCellIndices: number[] = [];
  let seededMassKg = 0;
  for (const peak of peaks) {
    if (seeds.length >= maximumEmbryos) break;
    const isolated = seeds.every(seed => {
      const mutualHill = 0.5 * (seed.semiMajorAxisM + peak.radiusM) *
        Math.cbrt((seed.massKg + peak.seedMassKg) / (3 * disk.input.stellarMassKg));
      return Math.abs(seed.semiMajorAxisM - peak.radiusM) >= spacing * mutualHill;
    });
    if (!isolated) continue;
    const cellArea = area(edges[peak.index], edges[peak.index + 1]);
    const remainingMass = sigma[peak.index] * cellArea - peak.seedMassKg;
    sigma[peak.index] = Math.max(0, remainingMass / cellArea);
    const seed: EmbryoSeed = Object.freeze({
      id: `embryo-${String(peak.index + 1).padStart(3, "0")}`,
      semiMajorAxisM: peak.radiusM,
      massKg: peak.seedMassKg
    });
    seeds.push(seed);
    selectedCellIndices.push(peak.index);
    seededMassKg += peak.seedMassKg;
  }

  const remainingPlanetesimals: PlanetesimalFormationSnapshot = Object.freeze({
    ...source,
    planetesimalSurfaceDensityKgM2: Object.freeze(sigma)
  });
  return Object.freeze({
    seeds: Object.freeze(seeds),
    remainingPlanetesimals,
    seededMassKg,
    selectedCellIndices: Object.freeze(selectedCellIndices)
  });
}
