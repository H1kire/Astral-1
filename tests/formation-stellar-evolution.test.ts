import { describe, expect, it } from "vitest";
import { evolveStarToEndpoint } from "../src/formation/stellar-evolution";

const SOLAR_MASS = 1.98847e30;
const GYR = 365.25 * 24 * 60 * 60 * 1e9;

describe("PSFE stage 9D stellar evolution", () => {
  it("evolves a solar-mass star to a white dwarf by a 13 Gyr endpoint", () => {
    const result = evolveStarToEndpoint({
      id: "sun-like", initialMassKg: SOLAR_MASS,
      initialAgeSeconds: 0, endpointAgeSeconds: 13 * GYR
    });
    expect(result.finalState).toBe("white-dwarf");
    expect(result.remnant).toBe("white-dwarf");
    expect(result.finalMassKg).toBeLessThan(result.initialMassKg);
    expect(result.adiabaticOrbitExpansionFactor).toBeGreaterThan(1);
    expect(result.finalRadiusM).toBeLessThan(result.initialRadiusM);
  });

  it("keeps a low-mass red dwarf on the main sequence at 13 Gyr", () => {
    const result = evolveStarToEndpoint({
      id: "red-dwarf", initialMassKg: 0.3 * SOLAR_MASS,
      initialAgeSeconds: 0, endpointAgeSeconds: 13 * GYR
    });
    expect(result.finalState).toBe("main-sequence");
    expect(result.finalMassKg).toBe(result.initialMassKg);
    expect(result.massLossRegime).toBe("none");
  });

  it("produces neutron-star and black-hole remnants for massive progenitors", () => {
    const neutronStar = evolveStarToEndpoint({
      id: "massive-a", initialMassKg: 15 * SOLAR_MASS,
      initialAgeSeconds: 0, endpointAgeSeconds: 13 * GYR
    });
    const blackHole = evolveStarToEndpoint({
      id: "massive-b", initialMassKg: 30 * SOLAR_MASS,
      initialAgeSeconds: 0, endpointAgeSeconds: 13 * GYR
    });
    expect(neutronStar.finalState).toBe("neutron-star");
    expect(neutronStar.massLossRegime).toBe("impulsive");
    expect(neutronStar.adiabaticOrbitExpansionFactor).toBeNull();
    expect(blackHole.finalState).toBe("black-hole");
    expect(blackHole.finalMassKg).toBeGreaterThan(0);
  });

  it("resolves an intermediate subgiant phase before the remnant stage", () => {
    const mass = SOLAR_MASS;
    const lifetime = 10 * GYR;
    const result = evolveStarToEndpoint({
      id: "subgiant",
      initialMassKg: mass,
      initialAgeSeconds: 0,
      endpointAgeSeconds: lifetime + 0.005 * lifetime
    });
    expect(result.finalState).toBe("subgiant");
    expect(result.finalRadiusM).toBeGreaterThan(result.initialRadiusM);
  });

  it("rejects unsupported stellar masses and invalid epochs", () => {
    expect(() => evolveStarToEndpoint({
      id: "too-small", initialMassKg: 0.05 * SOLAR_MASS,
      initialAgeSeconds: 0, endpointAgeSeconds: 13 * GYR
    })).toThrow(RangeError);
    expect(() => evolveStarToEndpoint({
      id: "invalid", initialMassKg: SOLAR_MASS,
      initialAgeSeconds: 2 * GYR, endpointAgeSeconds: 1 * GYR
    })).toThrow(RangeError);
  });
});
