/**
 * PSFE — Stage 10C: conservative allocation of nebular gas to embryo feeding zones.
 * SI units; overlapping feeding zones share each finite annulus without duplication.
 */
export interface GasReservoirBody {
  id: string;
  massKg: number;
  semiMajorAxisM: number;
}

export interface GasReservoirAllocationInput {
  stellarMassKg: number;
  radialEdgesM: readonly number[];
  gasSurfaceDensityKgM2: readonly number[];
  bodies: readonly GasReservoirBody[];
  feedingZoneHillRadii?: number;
}

export interface GasReservoirBodyAllocation {
  bodyId: string;
  availableGasMassKg: number;
  feedingZoneInnerRadiusM: number;
  feedingZoneOuterRadiusM: number;
}

export interface GasReservoirAllocationSnapshot {
  initialGasMassKg: number;
  allocatedGasMassKg: number;
  unallocatedGasMassKg: number;
  massConservationErrorKg: number;
  allocations: readonly GasReservoirBodyAllocation[];
}

const G = 6.6743e-11;

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${name} must be finite and positive.`);
  }
}

function annularArea(innerRadiusM: number, outerRadiusM: number): number {
  return Math.PI * (outerRadiusM * outerRadiusM - innerRadiusM * innerRadiusM);
}

function overlapArea(
  innerRadiusM: number,
  outerRadiusM: number,
  zoneInnerRadiusM: number,
  zoneOuterRadiusM: number
): number {
  const inner = Math.max(innerRadiusM, zoneInnerRadiusM);
  const outer = Math.min(outerRadiusM, zoneOuterRadiusM);
  return outer > inner ? annularArea(inner, outer) : 0;
}

/**
 * Розподіляє газ кожного кільця між зародками за площею перетину зон живлення.
 * Перекриті зони ділять один резервуар, а не отримують його копії.
 */
export function allocateNebularGas(
  input: GasReservoirAllocationInput
): GasReservoirAllocationSnapshot {
  positive(input.stellarMassKg, "stellarMassKg");
  const feedingZoneHillRadii = input.feedingZoneHillRadii ?? 10;
  positive(feedingZoneHillRadii, "feedingZoneHillRadii");
  if (input.radialEdgesM.length < 2 ||
      input.gasSurfaceDensityKgM2.length !== input.radialEdgesM.length - 1) {
    throw new RangeError("Gas annulus arrays must have matching radial dimensions.");
  }

  for (let index = 0; index < input.radialEdgesM.length; index += 1) {
    positive(input.radialEdgesM[index], `radialEdgesM[${index}]`);
    if (index > 0 && input.radialEdgesM[index] <= input.radialEdgesM[index - 1]) {
      throw new RangeError("radialEdgesM must be strictly increasing.");
    }
  }
  input.gasSurfaceDensityKgM2.forEach((density, index) => {
    if (!Number.isFinite(density) || density < 0) {
      throw new RangeError(`gasSurfaceDensityKgM2[${index}] must be finite and non-negative.`);
    }
  });

  const ids = new Set<string>();
  const zones = input.bodies.map((body, index) => {
    if (!body.id.trim() || ids.has(body.id)) {
      throw new RangeError("Gas allocation body IDs must be non-empty and unique.");
    }
    ids.add(body.id);
    positive(body.massKg, `bodies[${index}].massKg`);
    positive(body.semiMajorAxisM, `bodies[${index}].semiMajorAxisM`);
    const hillRadiusM = body.semiMajorAxisM *
      Math.cbrt(body.massKg / (3 * input.stellarMassKg));
    return {
      body,
      inner: Math.max(0, body.semiMajorAxisM - feedingZoneHillRadii * hillRadiusM),
      outer: body.semiMajorAxisM + feedingZoneHillRadii * hillRadiusM
    };
  });

  const allocated = new Array<number>(zones.length).fill(0);
  let initialGasMassKg = 0;
  let allocatedGasMassKg = 0;

  for (let cell = 0; cell < input.gasSurfaceDensityKgM2.length; cell += 1) {
    const inner = input.radialEdgesM[cell];
    const outer = input.radialEdgesM[cell + 1];
    const cellArea = annularArea(inner, outer);
    const cellMass = input.gasSurfaceDensityKgM2[cell] * cellArea;
    initialGasMassKg += cellMass;
    if (cellMass <= 0) continue;

    const overlaps = zones.map(zone => overlapArea(inner, outer, zone.inner, zone.outer) / cellArea);
    const totalOverlap = overlaps.reduce((sum, value) => sum + value, 0);
    if (totalOverlap <= 0) continue;
    const assignedFraction = Math.min(1, totalOverlap);
    for (let bodyIndex = 0; bodyIndex < zones.length; bodyIndex += 1) {
      if (overlaps[bodyIndex] <= 0) continue;
      const share = assignedFraction * overlaps[bodyIndex] / totalOverlap;
      const mass = cellMass * share;
      allocated[bodyIndex] += mass;
      allocatedGasMassKg += mass;
    }
  }

  const allocations = zones.map((zone, index) => Object.freeze({
    bodyId: zone.body.id,
    availableGasMassKg: allocated[index],
    feedingZoneInnerRadiusM: zone.inner,
    feedingZoneOuterRadiusM: zone.outer
  }));
  const unallocatedGasMassKg = Math.max(0, initialGasMassKg - allocatedGasMassKg);
  const massConservationErrorKg = initialGasMassKg -
    allocatedGasMassKg - unallocatedGasMassKg;

  return Object.freeze({
    initialGasMassKg,
    allocatedGasMassKg,
    unallocatedGasMassKg,
    massConservationErrorKg,
    allocations: Object.freeze(allocations)
  });
}
