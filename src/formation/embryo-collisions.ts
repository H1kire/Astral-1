/**
 * PSFE — Stage 4B: unresolved close-encounter merger approximation.
 * This is an oligarchic-instability proxy, not direct N-body collision detection.
 */
export interface EmbryoBody {
  id: string;
  semiMajorAxisM: number;
  massKg: number;
  eccentricity: number;
  inclinationRad: number;
}
export interface EmbryoMergerResult {
  embryos: readonly EmbryoBody[];
  mergerCount: number;
  mergedIds: readonly string[];
}
function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be finite and positive.`);
}

/**
 * Merges pairs whose circular guiding centres become closer than two mutual
 * Hill radii. Mass and near-circular orbital angular momentum are conserved
 * approximately through a mass-weighted semimajor axis.
 */
export function resolveCloseEncounterMergers(
  source: readonly EmbryoBody[],
  stellarMassKg: number
): EmbryoMergerResult {
  positive(stellarMassKg, "stellarMassKg");
  const embryos = source.map(body => ({ ...body }));
  const mergedIds: string[] = [];
  let mergerCount = 0;
  let changed = true;
  while (changed) {
    changed = false;
    embryos.sort((a, b) => a.semiMajorAxisM - b.semiMajorAxisM || a.id.localeCompare(b.id));
    for (let i = 0; i < embryos.length - 1; i += 1) {
      const left = embryos[i], right = embryos[i + 1];
      const mutualMass = (left.massKg + right.massKg) / (3 * stellarMassKg);
      const mutualHill = 0.5 * (left.semiMajorAxisM + right.semiMajorAxisM) *
        Math.cbrt(mutualMass);
      if (right.semiMajorAxisM - left.semiMajorAxisM > 2 * mutualHill) continue;
      const totalMass = left.massKg + right.massKg;
      const merged: EmbryoBody = {
        id: [left.id, right.id].sort().join("+"),
        semiMajorAxisM: (left.massKg * left.semiMajorAxisM + right.massKg * right.semiMajorAxisM) / totalMass,
        massKg: totalMass,
        eccentricity: Math.min(0.5, (left.massKg * left.eccentricity + right.massKg * right.eccentricity) / totalMass),
        inclinationRad: (left.massKg * left.inclinationRad + right.massKg * right.inclinationRad) / totalMass
      };
      mergedIds.push(left.id, right.id);
      embryos.splice(i, 2, merged);
      mergerCount += 1;
      changed = true;
      break;
    }
  }
  return Object.freeze({
    embryos: Object.freeze(embryos.map(body => Object.freeze(body))),
    mergerCount,
    mergedIds: Object.freeze(mergedIds)
  });
}
