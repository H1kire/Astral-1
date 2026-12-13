/**
 * PSFE — Stage 3B: conversion of concentrated pebbles into planetesimals.
 * A deterministic streaming-instability-inspired threshold model.
 */
import { DISK_G, ProtoplanetaryDisk } from "./disk-model";
import type { DustGrowthSnapshot } from "./dust-growth";

export interface PlanetesimalFormationOptions {
  midplaneMetallicityThreshold?: number;
  minimumStokesNumber?: number;
  maximumStokesNumber?: number;
  conversionTimescaleSeconds?: number;
  /** Lower pressure-gradient bound for dust-rich ring shoulders. */
  minimumPressureGradient?: number;
}
export interface PlanetesimalFormationSnapshot {
  elapsedTimeSeconds: number;
  remainingDustSurfaceDensityKgM2: readonly number[];
  planetesimalSurfaceDensityKgM2: readonly number[];
  formedMassKg: number;
  remainingSolidMassKg: number;
  streamingUnstableCellCount: number;
  eligibleCellCount: number;
}
function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be finite and positive.`);
}
const freeze = (values: number[]) => Object.freeze(values.slice());

/**
 * Converts a bounded fraction of solids where midplane enrichment and pebble
 * concentration conditions indicate possible streaming instability. A configurable
 * pressure-gradient floor admits dense dust rings on the shoulder of a trap.
 */
export function formPlanetesimals(
  disk: ProtoplanetaryDisk,
  growth: DustGrowthSnapshot,
  durationSeconds: number,
  options: PlanetesimalFormationOptions = {}
): PlanetesimalFormationSnapshot {
  positive(durationSeconds, "durationSeconds");
  const threshold = options.midplaneMetallicityThreshold ?? 0.02;
  const minStokes = options.minimumStokesNumber ?? 1e-3;
  const maxStokes = options.maximumStokesNumber ?? 1;
  const timescale = options.conversionTimescaleSeconds ?? 1e5 * 365.25 * 86400;
  const minimumPressureGradient = options.minimumPressureGradient ?? -0.5;
  positive(threshold, "midplaneMetallicityThreshold");
  positive(minStokes, "minimumStokesNumber");
  positive(maxStokes, "maximumStokesNumber");
  positive(timescale, "conversionTimescaleSeconds");
  if (!Number.isFinite(minimumPressureGradient)) {
    throw new RangeError("minimumPressureGradient must be finite.");
  }
  if (maxStokes <= minStokes) throw new RangeError("maximumStokesNumber must exceed minimumStokesNumber.");

  const n = growth.dustSurfaceDensityKgM2.length;
  const arrays = [growth.gasSurfaceDensityKgM2, growth.particleStokesNumber,
    growth.pressureGradient, growth.particleRadiusM];
  if (arrays.some(values => values.length !== n) || n !== 128) {
    throw new RangeError("Growth snapshot must contain 128 matching radial cells.");
  }
  const edges = disk.summary.radialGrid;
  const remaining = [...growth.dustSurfaceDensityKgM2];
  const planetesimals = new Array<number>(n).fill(0);
  let formedMassKg = 0, remainingSolidMassKg = 0;
  let unstable = 0, eligible = 0;
  const conversionFraction = 1 - Math.exp(-durationSeconds / timescale);

  for (let i = 0; i < n; i += 1) {
    const gas = growth.gasSurfaceDensityKgM2[i];
    const dust = growth.dustSurfaceDensityKgM2[i];
    const st = growth.particleStokesNumber[i];
    const alpha = disk.input.alphaViscosity;
    const midplaneEnrichment = gas > 0
      ? (dust / gas) * Math.sqrt((alpha + st) / alpha) : 0;
    const pressureConcentration = growth.pressureGradient[i] > minimumPressureGradient;
    const streamingEligible = st >= minStokes && st <= maxStokes &&
      midplaneEnrichment >= threshold && pressureConcentration;
    if (streamingEligible) {
      unstable += 1;
      eligible += 1;
      const converted = dust * conversionFraction;
      remaining[i] -= converted;
      planetesimals[i] = converted;
      const area = Math.PI * (edges[i + 1] ** 2 - edges[i] ** 2);
      formedMassKg += converted * area;
    }
    remainingSolidMassKg += remaining[i] * Math.PI * (edges[i + 1] ** 2 - edges[i] ** 2);
  }

  return Object.freeze({
    elapsedTimeSeconds: growth.elapsedTimeSeconds + durationSeconds,
    remainingDustSurfaceDensityKgM2: freeze(remaining),
    planetesimalSurfaceDensityKgM2: freeze(planetesimals),
    formedMassKg,
    remainingSolidMassKg,
    streamingUnstableCellCount: unstable,
    eligibleCellCount: eligible
  });
}
