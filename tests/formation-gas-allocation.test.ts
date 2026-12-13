import { describe, expect, it } from "vitest";
import { allocateNebularGas } from "../src/formation/gas-reservoir-allocation";

describe("PSFE stage 10C — conservative nebular gas allocation", () => {
  it("allocates gas to feeding zones without duplicating overlapping annuli", () => {
    const result = allocateNebularGas({
      stellarMassKg: 1e30,
      radialEdgesM: [1, 2, 3, 4],
      gasSurfaceDensityKgM2: [100, 200, 300],
      bodies: [
        { id: "inner", massKg: 1e27, semiMajorAxisM: 2.1 },
        { id: "outer", massKg: 1e27, semiMajorAxisM: 2.7 }
      ],
      feedingZoneHillRadii: 10
    });

    expect(result.allocations).toHaveLength(2);
    expect(result.allocations.every(item => item.availableGasMassKg > 0)).toBe(true);
    expect(result.allocatedGasMassKg).toBeLessThanOrEqual(result.initialGasMassKg);
    expect(result.unallocatedGasMassKg).toBeGreaterThanOrEqual(0);
    expect(Math.abs(result.massConservationErrorKg))
      .toBeLessThan(1e-12 * result.initialGasMassKg);
    expect(Math.abs(
      result.allocations.reduce((sum, item) => sum + item.availableGasMassKg, 0) -
      result.allocatedGasMassKg
    )).toBeLessThan(1e-12 * result.initialGasMassKg);
  });

  it("is deterministic and rejects duplicate body IDs or invalid annuli", () => {
    const input = {
      stellarMassKg: 1e30,
      radialEdgesM: [1, 2, 3],
      gasSurfaceDensityKgM2: [10, 20],
      bodies: [{ id: "body", massKg: 1e24, semiMajorAxisM: 2 }]
    };
    expect(allocateNebularGas(input)).toEqual(allocateNebularGas(input));
    expect(() => allocateNebularGas({
      ...input,
      bodies: [...input.bodies, { ...input.bodies[0] }]
    })).toThrow(RangeError);
    expect(() => allocateNebularGas({
      ...input,
      radialEdgesM: [1, 3, 2]
    })).toThrow(RangeError);
  });
});
