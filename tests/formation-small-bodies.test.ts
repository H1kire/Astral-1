import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT } from "../src/formation/disk-model";
import { buildSmallBodyReservoirs } from "../src/formation/small-body-reservoir";

const AU = ASTRONOMICAL_UNIT;
const regions = [
  {
    id: "asteroid-belt", kind: "asteroid-belt" as const,
    innerRadiusM: 2 * AU, outerRadiusM: 4 * AU, retentionFraction: 0.7,
    bulkDensityKgM3: 2500, minimumBodyRadiusM: 100, maximumBodyRadiusM: 1e5,
    differentialSizeExponent: 3.5,
    composition: { silicates: 0.55, carbonaceous: 0.25, waterIce: 0.05, metals: 0.15 }
  },
  {
    id: "classical-kuiper", kind: "classical-kuiper-belt" as const,
    innerRadiusM: 30 * AU, outerRadiusM: 50 * AU, retentionFraction: 0.85,
    bulkDensityKgM3: 1200, minimumBodyRadiusM: 100, maximumBodyRadiusM: 2e5,
    differentialSizeExponent: 3.5,
    composition: { silicates: 0.2, carbonaceous: 0.2, waterIce: 0.5, metals: 0.1 }
  },
  {
    id: "scattered-disk", kind: "scattered-disk" as const,
    innerRadiusM: 50 * AU, outerRadiusM: 100 * AU, retentionFraction: 0.45,
    bulkDensityKgM3: 1000, minimumBodyRadiusM: 100, maximumBodyRadiusM: 2e5,
    differentialSizeExponent: 3.4,
    composition: { silicates: 0.15, carbonaceous: 0.2, waterIce: 0.55, metals: 0.1 }
  },
  {
    id: "distant-comets", kind: "detached-comet-reservoir" as const,
    innerRadiusM: 100 * AU, outerRadiusM: 200 * AU, retentionFraction: 0.2,
    bulkDensityKgM3: 700, minimumBodyRadiusM: 50, maximumBodyRadiusM: 1e5,
    differentialSizeExponent: 3.5,
    composition: { silicates: 0.1, carbonaceous: 0.2, waterIce: 0.65, metals: 0.05 }
  }
] as const;

const base = {
  id: "solar-small-bodies",
  radialEdgesM: [1, 2, 3, 4, 10, 30, 50, 100, 200].map(value => value * AU),
  residualSolidSurfaceDensityKgM2: [5, 5, 1, 1, 2, 3, 2, 1],
  regions
} as const;

describe("PSFE stage 8E small-body reservoirs", () => {
  it("partitions residual solids into asteroid, Kuiper, scattered and distant comet reservoirs", () => {
    const result = buildSmallBodyReservoirs(base);
    expect(result.reservoirs).toHaveLength(4);
    expect(result.reservoirs.map(region => region.kind)).toEqual([
      "asteroid-belt", "classical-kuiper-belt", "scattered-disk", "detached-comet-reservoir"
    ]);
    expect(result.retainedReservoirMassKg).toBeGreaterThan(0);
    expect(result.ejectedBodyCount).toBe(0);
  });

  it("conserves residual disk mass across retained, cleared and unassigned reservoirs", () => {
    const result = buildSmallBodyReservoirs(base);
    const accounted = result.retainedReservoirMassKg +
      result.dynamicallyClearedMassKg + result.unassignedDiskMassKg;
    expect(Math.abs(accounted - result.initialResidualDiskMassKg) /
      result.initialResidualDiskMassKg).toBeLessThan(1e-12);
    expect(Math.abs(result.massConservationErrorKg) /
      result.initialResidualDiskMassKg).toBeLessThan(1e-12);
  });

  it("builds deterministic power-law size bins with consistent expected counts and mass", () => {
    const first = buildSmallBodyReservoirs(base);
    const second = buildSmallBodyReservoirs(base);
    expect(first).toEqual(second);
    for (const region of first.reservoirs) {
      expect(region.expectedObjectCount).toBeGreaterThan(0);
      const binnedMass = region.sizeBins.reduce((sum, bin) => sum + bin.massKg, 0);
      expect(Math.abs(binnedMass - region.retainedMassKg) /
        region.retainedMassKg).toBeLessThan(1e-12);
      expect(region.sizeBins.every(bin => bin.expectedObjectCount > 0)).toBe(true);
    }
  });

  it("reports ejected bodies separately from the residual-disk mass ledger", () => {
    const result = buildSmallBodyReservoirs({
      ...base,
      ejectedBodies: [{ id: "ejected-1", massKg: 1e20 }, { id: "ejected-2", massKg: 2e20 }]
    });
    expect(result.ejectedBodyCount).toBe(2);
    expect(result.ejectedMassKg).toBe(3e20);
    expect(Math.abs(result.massConservationErrorKg) /
      result.initialResidualDiskMassKg).toBeLessThan(1e-12);
  });

  it("rejects overlapping regions, invalid composition and unbounded size bins", () => {
    expect(() => buildSmallBodyReservoirs({
      ...base,
      regions: [regions[0], { ...regions[1], innerRadiusM: 3 * AU }]
    })).toThrow(RangeError);
    expect(() => buildSmallBodyReservoirs({
      ...base,
      regions: [{ ...regions[0], composition: {
        silicates: 0.5, carbonaceous: 0.5, waterIce: 0.5, metals: 0
      } }]
    })).toThrow(RangeError);
    expect(() => buildSmallBodyReservoirs({
      ...base, regions: [{ ...regions[0], sizeBinCount: 100 }]
    })).toThrow(RangeError);
  });
});
