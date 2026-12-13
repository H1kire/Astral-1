/**
 * PSFE — Stage 3A: solid-particle growth and growth barriers.
 * Local, deterministic annulus model; SI units throughout.
 */
import { DISK_G, ProtoplanetaryDisk } from "./disk-model";
import type { DiskEvolutionSnapshot } from "./disk-evolution";

export interface DustGrowthOptions {
  fragmentationVelocityMPerSecond?: number;
  solidDensityKgM3?: number;
  growthEfficiency?: number;
}
export interface DustGrowthSnapshot {
  elapsedTimeSeconds: number;
  particleStokesNumber: readonly number[];
  particleRadiusM: readonly number[];
  fragmentationBarrierStokes: readonly number[];
  driftBarrierStokes: readonly number[];
  effectiveBarrierStokes: readonly number[];
  gasSurfaceDensityKgM2: readonly number[];
  dustSurfaceDensityKgM2: readonly number[];
  pressureGradient: readonly number[];
}
const freeze = (values: number[]) => Object.freeze(values.slice());
function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be finite and positive.`);
}

/** Advances a representative single-size dust population for one interval. */
export function evolveDustGrowth(
  disk: ProtoplanetaryDisk,
  diskState: DiskEvolutionSnapshot,
  durationSeconds: number,
  options: DustGrowthOptions = {}
): DustGrowthSnapshot {
  positive(durationSeconds, "durationSeconds");
  const fragmentationVelocity = options.fragmentationVelocityMPerSecond ?? 10;
  const solidDensity = options.solidDensityKgM3 ?? 1500;
  const efficiency = options.growthEfficiency ?? 0.5;
  positive(fragmentationVelocity, "fragmentationVelocityMPerSecond");
  positive(solidDensity, "solidDensityKgM3");
  positive(efficiency, "growthEfficiency");
  if (efficiency > 1) throw new RangeError("growthEfficiency must not exceed 1.");

  const n = diskState.gasSurfaceDensityKgM2.length;
  if (n < 3 || diskState.dustSurfaceDensityKgM2.length !== n || diskState.temperatureK.length !== n) {
    throw new RangeError("Disk snapshot arrays must have the same length and at least three cells.");
  }
  const edges = disk.summary.radialGrid;
  if (edges.length !== n + 1) throw new RangeError("Disk snapshot does not match the disk radial grid.");

  const radius = Array.from({ length: n }, (_, i) => Math.sqrt(edges[i] * edges[i + 1]));
  const pressure = radius.map((r, i) => {
    const omega = Math.sqrt(DISK_G * disk.input.stellarMassKg / r ** 3);
    const soundSpeedSquared = 1.380649e-23 * diskState.temperatureK[i] /
      (disk.input.meanMolecularWeight * 1.67262192369e-27);
    return Math.max(1e-300, diskState.gasSurfaceDensityKgM2[i] *
      Math.sqrt(soundSpeedSquared) * omega / Math.sqrt(2 * Math.PI));
  });
  const gradient = radius.map((_, i) => {
    const left = Math.max(0, i - 1), right = Math.min(n - 1, i + 1);
    return (Math.log(pressure[right]) - Math.log(pressure[left])) /
      (Math.log(radius[right]) - Math.log(radius[left]));
  });

  const stokes: number[] = [], fragmentation: number[] = [], drift: number[] = [];
  const barrier: number[] = [], particleRadius: number[] = [];
  for (let i = 0; i < n; i += 1) {
    const gas = diskState.gasSurfaceDensityKgM2[i];
    const solids = diskState.dustSurfaceDensityKgM2[i];
    const omega = Math.sqrt(DISK_G * disk.input.stellarMassKg / radius[i] ** 3);
    const soundSpeed = Math.sqrt(1.380649e-23 * diskState.temperatureK[i] /
      (disk.input.meanMolecularWeight * 1.67262192369e-27));
    const z = gas > 0 ? solids / gas : 0;
    const frag = Math.max(1e-6, Math.min(1, fragmentationVelocity ** 2 /
      (3 * disk.input.alphaViscosity * soundSpeed ** 2)));
    const driftLimit = Math.max(1e-6, Math.min(1, 0.55 * z /
      Math.max(Math.abs(gradient[i]), 1e-3)));
    const limit = Math.min(frag, driftLimit);
    const initial = disk.input.dustStokesNumber;
    const growthTime = 1 / Math.max(z * omega * efficiency, 1e-30);
    const grown = initial * Math.exp(Math.min(50, durationSeconds / growthTime));
    const current = Math.max(1e-6, Math.min(limit, grown));
    stokes.push(current);
    fragmentation.push(frag);
    drift.push(driftLimit);
    barrier.push(limit);
    // Epstein-regime conversion; the drag-regime transition is not modeled yet.
    particleRadius.push(2 * gas * current / (Math.PI * solidDensity));
  }
  return Object.freeze({
    elapsedTimeSeconds: diskState.elapsedTimeSeconds + durationSeconds,
    particleStokesNumber: freeze(stokes),
    particleRadiusM: freeze(particleRadius),
    fragmentationBarrierStokes: freeze(fragmentation),
    driftBarrierStokes: freeze(drift),
    effectiveBarrierStokes: freeze(barrier),
    gasSurfaceDensityKgM2: freeze([...diskState.gasSurfaceDensityKgM2]),
    dustSurfaceDensityKgM2: freeze([...diskState.dustSurfaceDensityKgM2]),
    pressureGradient: freeze(gradient)
  });
}
