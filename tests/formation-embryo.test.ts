import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT, ProtoplanetaryDisk } from "../src/formation/disk-model";
import { accreteEmbryos } from "../src/formation/embryo-accretion";
import { resolveCloseEncounterMergers } from "../src/formation/embryo-collisions";
import { seedEmbryosFromPlanetesimals } from "../src/formation/embryo-seeding";
import type { PlanetesimalFormationSnapshot } from "../src/formation/planetesimal-formation";

const makeDisk = () => new ProtoplanetaryDisk({
  stellarMassKg: 1.98847e30, stellarLuminosityW: 3.828e26, stellarRadiusM: 6.957e8,
  diskMassKg: 0.03 * 1.98847e30,
  innerRadiusM: 0.1 * ASTRONOMICAL_UNIT, outerRadiusM: 100 * ASTRONOMICAL_UNIT,
  characteristicRadiusM: 30 * ASTRONOMICAL_UNIT
});
function makeReservoir(disk: ProtoplanetaryDisk, index = 64, surfaceDensity = 1000): PlanetesimalFormationSnapshot {
  const sigma = new Array<number>(128).fill(0);
  sigma[index] = surfaceDensity;
  return {
    elapsedTimeSeconds: 0,
    remainingDustSurfaceDensityKgM2: new Array<number>(128).fill(0),
    planetesimalSurfaceDensityKgM2: sigma,
    formedMassKg: 0,
    remainingSolidMassKg: surfaceDensity * Math.PI *
      (disk.summary.radialGrid[index + 1] ** 2 - disk.summary.radialGrid[index] ** 2),
    streamingUnstableCellCount: 1,
    eligibleCellCount: 1
  };
}
describe("PSFE stage 4 embryo accretion", () => {
  it("extracts deterministic embryo seeds from planetesimal concentration peaks without duplicating mass", () => {
    const disk = makeDisk();
    const reservoir = makeReservoir(disk);
    const first = seedEmbryosFromPlanetesimals(disk, reservoir, { targetSeedMassKg: 1e20 });
    const second = seedEmbryosFromPlanetesimals(disk, reservoir, { targetSeedMassKg: 1e20 });
    expect(first.seeds).toEqual(second.seeds);
    expect(first.seeds).toHaveLength(1);
    expect(first.seededMassKg).toBeGreaterThan(0);
    const edges = disk.summary.radialGrid;
    const remainingMass = first.remainingPlanetesimals.planetesimalSurfaceDensityKgM2.reduce((sum, value, i) =>
      sum + value * Math.PI * (edges[i + 1] ** 2 - edges[i] ** 2), 0);
    expect(Math.abs(remainingMass + first.seededMassKg - reservoir.remainingSolidMassKg)).toBeLessThan(1e-12 * reservoir.remainingSolidMassKg);
  });

  it("can seed multiple embryos across distinct streaming-unstable cells", () => {
    const disk = makeDisk();
    const source = makeReservoir(disk, 64, 1000);
    const sigma = [...source.planetesimalSurfaceDensityKgM2];
    sigma[63] = 800;
    sigma[65] = 900;
    sigma[67] = 700;
    const distributed: PlanetesimalFormationSnapshot = {
      ...source,
      planetesimalSurfaceDensityKgM2: sigma,
      streamingUnstableCellCount: 4,
      eligibleCellCount: 4
    };
    const result = seedEmbryosFromPlanetesimals(disk, distributed, {
      candidateMode: "all-unstable-cells",
      targetSeedMassKg: 1e20,
      minimumSeedMassKg: 1e18,
      minimumSpacingMutualHillRadii: 4
    });
    expect(result.seeds.length).toBeGreaterThan(1);
    expect(new Set(result.selectedCellIndices).size).toBe(result.seeds.length);
    expect(result.seededMassKg).toBeGreaterThan(0);
  });

  it("grows an embryo by accreting planetesimals and preserves the mass ledger", () => {
    const disk = makeDisk();
    const reservoir = makeReservoir(disk);
    const edges = disk.summary.radialGrid;
    const orbit = Math.sqrt(edges[64] * edges[65]);
    const result = accreteEmbryos(disk, reservoir, [{ id: "seed-1", semiMajorAxisM: orbit, massKg: 1e23 }],
      1e13, { maximumTimeStepSeconds: 1e11 });
    expect(result.embryos).toHaveLength(1);
    expect(result.embryos[0].massKg).toBeGreaterThan(1e23);
    expect(result.accretedMassKg).toBeGreaterThan(0);
    expect(Math.abs(result.massConservationErrorKg) / (result.initialPlanetesimalMassKg + result.initialEmbryoMassKg)).toBeLessThan(1e-12);
    expect(result.embryos[0].physicalRadiusM).toBeGreaterThan(0);
    expect(result.embryos[0].feedingZoneDepletionFraction).toBeGreaterThan(0);
  });

  it("shares a finite annulus between neighbouring embryos without double-counting", () => {
    const disk = makeDisk();
    const reservoir = makeReservoir(disk);
    const edges = disk.summary.radialGrid;
    const orbit = Math.sqrt(edges[64] * edges[65]);
    const result = accreteEmbryos(disk, reservoir, [
      { id: "inner", semiMajorAxisM: orbit - 0.002 * ASTRONOMICAL_UNIT, massKg: 1e20 },
      { id: "outer", semiMajorAxisM: orbit + 0.002 * ASTRONOMICAL_UNIT, massKg: 1e20 }
    ], 1e13, { maximumTimeStepSeconds: 1e11 });
    expect(result.embryos.length).toBeGreaterThan(1);
    expect(result.accretedMassKg).toBeGreaterThan(0);
    expect(result.remainingPlanetesimalMassKg).toBeGreaterThanOrEqual(0);
    expect(Math.abs(result.massConservationErrorKg) / (result.initialPlanetesimalMassKg + result.initialEmbryoMassKg)).toBeLessThan(1e-12);
  });

  it("merges embryos entering the unresolved mutual-Hill close-encounter zone", () => {
    const merged = resolveCloseEncounterMergers([
      { id: "a", semiMajorAxisM: ASTRONOMICAL_UNIT, massKg: 1e24, eccentricity: 0.02, inclinationRad: 0.01 },
      { id: "b", semiMajorAxisM: ASTRONOMICAL_UNIT * 1.001, massKg: 2e24, eccentricity: 0.03, inclinationRad: 0.015 }
    ], 1.98847e30);
    expect(merged.mergerCount).toBe(1);
    expect(merged.embryos).toHaveLength(1);
    expect(merged.embryos[0].massKg).toBe(3e24);
    expect(merged.embryos[0].id).toBe("a+b");
  });

  it("rejects invalid seeds and excessive integration work", () => {
    const disk = makeDisk();
    const reservoir = makeReservoir(disk);
    const orbit = Math.sqrt(disk.summary.radialGrid[64] * disk.summary.radialGrid[65]);
    expect(() => accreteEmbryos(disk, reservoir, [], 1e9)).toThrow(RangeError);
    expect(() => accreteEmbryos(disk, reservoir, [{ id: "bad", semiMajorAxisM: orbit, massKg: 0 }], 1e9)).toThrow(RangeError);
    expect(() => accreteEmbryos(disk, reservoir, [{ id: "seed", semiMajorAxisM: orbit, massKg: 1e20 }],
      1e12, { maximumTimeStepSeconds: 1, maximumSubsteps: 10 })).toThrow(RangeError);
  });
});
