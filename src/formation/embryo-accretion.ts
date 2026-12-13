/**
 * PSFE — Stage 4A: oligarchic embryo growth by planetesimal accretion.
 * Deterministic annulus-resolved accretion; SI units throughout.
 */
import { DISK_G, ProtoplanetaryDisk } from "./disk-model";
import type { PlanetesimalFormationSnapshot } from "./planetesimal-formation";
import { resolveCloseEncounterMergers, type EmbryoBody } from "./embryo-collisions";

export interface EmbryoSeed {
  id: string;
  semiMajorAxisM: number;
  massKg: number;
  eccentricity?: number;
  inclinationRad?: number;
}
export interface EmbryoAccretionOptions {
  bulkDensityKgM3?: number;
  planetesimalEccentricity?: number;
  feedingZoneHillRadii?: number;
  gravitationalFocusingCap?: number;
  stirringStrength?: number;
  maximumTimeStepSeconds?: number;
  maximumSubsteps?: number;
}
export interface FormedEmbryo extends EmbryoBody {
  physicalRadiusM: number;
  accretedMassKg: number;
  feedingZoneMassKg: number;
  isolationMassEstimateKg: number;
  feedingZoneDepletionFraction: number;
}
export interface EmbryoAccretionSnapshot {
  elapsedTimeSeconds: number;
  embryos: readonly FormedEmbryo[];
  remainingPlanetesimalSurfaceDensityKgM2: readonly number[];
  initialPlanetesimalMassKg: number;
  remainingPlanetesimalMassKg: number;
  initialEmbryoMassKg: number;
  totalEmbryoMassKg: number;
  accretedMassKg: number;
  massConservationErrorKg: number;
  mergerCount: number;
  mergedEmbryoIds: readonly string[];
  substepCount: number;
}
interface MutableEmbryo extends EmbryoBody { accretedMassKg: number; }

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be finite and positive.`);
}
function finiteNonNegative(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0) throw new RangeError(`${name} must be finite and non-negative.`);
}
function freeze(values: number[]): readonly number[] { return Object.freeze(values.slice()); }
function cellArea(inner: number, outer: number): number { return Math.PI * (outer * outer - inner * inner); }
function overlapArea(inner: number, outer: number, lower: number, upper: number): number {
  const lo = Math.max(inner, lower), hi = Math.min(outer, upper);
  return hi > lo ? Math.PI * (hi * hi - lo * lo) : 0;
}
function bodyRadius(massKg: number, densityKgM3: number): number {
  return Math.cbrt(3 * massKg / (4 * Math.PI * densityKgM3));
}
function total(values: readonly number[]): number { return values.reduce((sum, value) => sum + value, 0); }

/**
 * Grows a supplied set of seed embryos by accreting the Stage 3 planetesimal
 * reservoir. Embryos share each annulus' finite reservoir, so competition
 * cannot double-count solids.
 */
export function accreteEmbryos(
  disk: ProtoplanetaryDisk,
  planetesimals: PlanetesimalFormationSnapshot,
  seeds: readonly EmbryoSeed[],
  durationSeconds: number,
  options: EmbryoAccretionOptions = {}
): EmbryoAccretionSnapshot {
  positive(durationSeconds, "durationSeconds");
  if (seeds.length === 0) throw new RangeError("At least one embryo seed is required.");
  const density = options.bulkDensityKgM3 ?? 3000;
  const planetesimalE = options.planetesimalEccentricity ?? 0.01;
  const feedingFactor = options.feedingZoneHillRadii ?? 10;
  const focusingCap = options.gravitationalFocusingCap ?? 1e4;
  const stirringStrength = options.stirringStrength ?? 0.5;
  const maxStep = options.maximumTimeStepSeconds ?? 1e10;
  const maxSubsteps = options.maximumSubsteps ?? 20_000;
  positive(density, "bulkDensityKgM3");
  positive(planetesimalE, "planetesimalEccentricity");
  positive(feedingFactor, "feedingZoneHillRadii");
  positive(focusingCap, "gravitationalFocusingCap");
  positive(stirringStrength, "stirringStrength");
  positive(maxStep, "maximumTimeStepSeconds");
  positive(maxSubsteps, "maximumSubsteps");
  if (planetesimalE >= 0.5) throw new RangeError("planetesimalEccentricity must be below 0.5.");
  if (focusingCap < 1) throw new RangeError("gravitationalFocusingCap must be at least 1.");
  if (!Number.isInteger(maxSubsteps)) throw new RangeError("maximumSubsteps must be an integer.");

  const edges = disk.summary.radialGrid;
  const sigma = [...planetesimals.planetesimalSurfaceDensityKgM2];
  const n = sigma.length;
  if (n !== 128 || edges.length !== n + 1) throw new RangeError("Planetesimal snapshot must match the 128-cell disk grid.");
  if (planetesimals.remainingDustSurfaceDensityKgM2.length !== n) {
    throw new RangeError("Planetesimal snapshot arrays have inconsistent lengths.");
  }
  sigma.forEach((value, i) => finiteNonNegative(value, `planetesimalSurfaceDensityKgM2[${i}]`));

  const ids = new Set<string>();
  const embryos: MutableEmbryo[] = seeds.map((seed, index) => {
    if (!seed.id.trim() || seed.id.includes("+") || ids.has(seed.id)) throw new RangeError("Embryo IDs must be non-empty, unique, and must not contain the reserved + character.");
    ids.add(seed.id);
    positive(seed.semiMajorAxisM, `seeds[${index}].semiMajorAxisM`);
    positive(seed.massKg, `seeds[${index}].massKg`);
    if (seed.semiMajorAxisM < disk.input.innerRadiusM || seed.semiMajorAxisM > disk.input.outerRadiusM) {
      throw new RangeError(`seeds[${index}] must orbit within the modeled disk.`);
    }
    const eccentricity = seed.eccentricity ?? planetesimalE;
    const inclinationRad = seed.inclinationRad ?? eccentricity / 2;
    finiteNonNegative(eccentricity, `seeds[${index}].eccentricity`);
    finiteNonNegative(inclinationRad, `seeds[${index}].inclinationRad`);
    if (eccentricity >= 0.5 || inclinationRad >= Math.PI / 2) {
      throw new RangeError("Embryo eccentricity or inclination is outside the supported range.");
    }
    return { id: seed.id, semiMajorAxisM: seed.semiMajorAxisM, massKg: seed.massKg,
      eccentricity, inclinationRad, accretedMassKg: 0 };
  });

  const initialEmbryoMassKg = total(embryos.map(body => body.massKg));
  const initialPlanetesimalMassKg = sigma.reduce((sum, value, i) =>
    sum + value * cellArea(edges[i], edges[i + 1]), 0);
  const initialSigma = [...sigma];
  const stepCount = Math.ceil(durationSeconds / maxStep);
  if (stepCount > maxSubsteps) throw new RangeError("Requested duration exceeds maximumSubsteps; increase maximumTimeStepSeconds or maximumSubsteps.");
  const dt = durationSeconds / stepCount;
  let mergerCount = 0;
  const mergedEmbryoIds: string[] = [];

  for (let step = 0; step < stepCount; step += 1) {
    const merger = resolveCloseEncounterMergers(embryos, disk.input.stellarMassKg);
    if (merger.mergerCount > 0) {
      mergerCount += merger.mergerCount;
      mergedEmbryoIds.push(...merger.mergedIds);
      const previousEmbryos = [...embryos];
      embryos.splice(0, embryos.length, ...merger.embryos.map(body => {
        const mergedParts = new Set(body.id.split("+"));
        const accretedMassKg = previousEmbryos.reduce((sum, previous) => {
          const previousParts = previous.id.split("+");
          return previousParts.every(part => mergedParts.has(part))
            ? sum + previous.accretedMassKg : sum;
        }, 0);
        return { ...body, accretedMassKg };
      }));
    }

    const demands = embryos.map(() => new Array<number>(n).fill(0));
    for (let b = 0; b < embryos.length; b += 1) {
      const body = embryos[b];
      const hill = body.semiMajorAxisM * Math.cbrt(body.massKg / (3 * disk.input.stellarMassKg));
      const lower = Math.max(disk.input.innerRadiusM, body.semiMajorAxisM - feedingFactor * hill);
      const upper = Math.min(disk.input.outerRadiusM, body.semiMajorAxisM + feedingFactor * hill);
      let stirringSquared = planetesimalE ** 2;
      for (let other = 0; other < embryos.length; other += 1) {
        if (other === b) continue;
        const neighbour = embryos[other];
        const separation = Math.max(Math.abs(neighbour.semiMajorAxisM - body.semiMajorAxisM), hill);
        const mutualHillRatio = Math.cbrt((body.massKg + neighbour.massKg) /
          (3 * disk.input.stellarMassKg));
        stirringSquared += stirringStrength ** 2 * mutualHillRatio ** 2 *
          (body.semiMajorAxisM / separation) ** 2;
      }
      const eccentricity = Math.min(0.3, Math.max(body.eccentricity, Math.sqrt(stirringSquared)));
      const inclination = Math.max(body.inclinationRad, eccentricity / 2);
      const omega = Math.sqrt(DISK_G * disk.input.stellarMassKg / body.semiMajorAxisM ** 3);
      const keplerian = body.semiMajorAxisM * omega;
      const hillVelocity = hill * omega;
      const relativeVelocity = Math.max(eccentricity * keplerian, 0.1 * hillVelocity);
      const radius = bodyRadius(body.massKg, density);
      const escapeVelocity = Math.sqrt(2 * DISK_G * body.massKg / radius);
      const focusing = Math.min(focusingCap, 1 + (escapeVelocity / relativeVelocity) ** 2);
      const scaleHeight = Math.max(body.semiMajorAxisM * inclination, 0.1 * hill, radius);
      const volumeDensityFactor = 1 / (Math.sqrt(2 * Math.PI) * scaleHeight);
      for (let i = 0; i < n; i += 1) {
        if (sigma[i] <= 0) continue;
        const fraction = overlapArea(edges[i], edges[i + 1], lower, upper) / cellArea(edges[i], edges[i + 1]);
        if (fraction <= 0) continue;
        const massRate = sigma[i] * volumeDensityFactor * relativeVelocity *
          Math.PI * radius * radius * focusing;
        demands[b][i] = massRate * dt * fraction;
      }
    }

    const gained = new Array<number>(embryos.length).fill(0);
    for (let i = 0; i < n; i += 1) {
      const available = sigma[i] * cellArea(edges[i], edges[i + 1]);
      const requested = embryos.reduce((sum, _, b) => sum + demands[b][i], 0);
      if (available <= 0 || requested <= 0) continue;
      const scale = Math.min(1, available / requested);
      const removed = Math.min(available, requested * scale);
      sigma[i] = Math.max(0, (available - removed) / cellArea(edges[i], edges[i + 1]));
      for (let b = 0; b < embryos.length; b += 1) gained[b] += demands[b][i] * scale;
    }
    for (let b = 0; b < embryos.length; b += 1) {
      embryos[b].massKg += gained[b];
      embryos[b].accretedMassKg += gained[b];
    }
  }

  const remainingPlanetesimalMassKg = sigma.reduce((sum, value, i) =>
    sum + value * cellArea(edges[i], edges[i + 1]), 0);
  const totalEmbryoMassKg = total(embryos.map(body => body.massKg));
  const accretedMassKg = total(embryos.map(body => body.accretedMassKg));
  const massConservationErrorKg = remainingPlanetesimalMassKg + totalEmbryoMassKg -
    (initialPlanetesimalMassKg + initialEmbryoMassKg);
  const formed: FormedEmbryo[] = embryos.map(body => {
    const hill = body.semiMajorAxisM * Math.cbrt(body.massKg / (3 * disk.input.stellarMassKg));
    const lower = Math.max(disk.input.innerRadiusM, body.semiMajorAxisM - feedingFactor * hill);
    const upper = Math.min(disk.input.outerRadiusM, body.semiMajorAxisM + feedingFactor * hill);
    let initialZone = 0, remainingZone = 0;
    for (let i = 0; i < n; i += 1) {
      const fraction = overlapArea(edges[i], edges[i + 1], lower, upper) / cellArea(edges[i], edges[i + 1]);
      initialZone += initialSigma[i] * cellArea(edges[i], edges[i + 1]) * fraction;
      remainingZone += sigma[i] * cellArea(edges[i], edges[i + 1]) * fraction;
    }
    const feedingZoneMassKg = remainingZone;
    const depletion = initialZone > 0 ? Math.max(0, Math.min(1, 1 - remainingZone / initialZone)) : 0;
    return Object.freeze({
      ...body,
      physicalRadiusM: bodyRadius(body.massKg, density),
      feedingZoneMassKg,
      isolationMassEstimateKg: body.massKg + feedingZoneMassKg,
      feedingZoneDepletionFraction: depletion
    });
  });

  return Object.freeze({
    elapsedTimeSeconds: planetesimals.elapsedTimeSeconds + durationSeconds,
    embryos: Object.freeze(formed),
    remainingPlanetesimalSurfaceDensityKgM2: freeze(sigma),
    initialPlanetesimalMassKg,
    remainingPlanetesimalMassKg,
    initialEmbryoMassKg,
    totalEmbryoMassKg,
    accretedMassKg,
    massConservationErrorKg,
    mergerCount,
    mergedEmbryoIds: Object.freeze(mergedEmbryoIds),
    substepCount: stepCount
  });
}
