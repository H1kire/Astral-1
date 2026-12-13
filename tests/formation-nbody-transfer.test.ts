import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT } from "../src/formation/disk-model";
import { resolveGravitationalEncounters } from "../src/formation/encounter-dynamics";
import { finalizePlanetarySystem, PSFE_DEFAULT_ENDPOINT_AGE_SECONDS } from "../src/formation/system-finalization";
import { buildNBodyInitialState } from "../src/formation/nbody-transfer";

const STAR_MASS = 1.98847e30;
function finalSystem() {
  const dynamics = resolveGravitationalEncounters(STAR_MASS, [{
    id: "terra", massKg: 5.9722e24, semiMajorAxisM: ASTRONOMICAL_UNIT,
    eccentricity: 0.0167, inclinationRad: 0.01, meanAnomalyRad: 0.4,
    physicalRadiusM: 6.371e6
  }], 1e6, { maximumTimeStepSeconds: 1e5 });
  return finalizePlanetarySystem({
    id: "transfer-test",
    endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
    stellar: {
      id: "star", name: "G-type star", massKg: STAR_MASS,
      radiusM: 6.957e8, luminosityW: 3.828e26,
      ageSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      evolutionState: "main-sequence"
    },
    dynamics
  });
}

describe("PSFE stage 9B N-body transfer", () => {
  it("creates a compatible star-plus-planet state with barycentric centre at zero", () => {
    const result = buildNBodyInitialState(finalSystem());
    expect(result.state.ids).toEqual(["star", "terra"]);
    expect(result.state.masses).toHaveLength(2);
    expect(result.state.positions).toHaveLength(2);
    expect(result.state.velocities).toHaveLength(2);
    expect(result.barycentrePositionResidualM).toBeLessThan(1e-3);
    expect(result.barycentreVelocityResidualMPerSecond).toBeLessThan(1e-12);
    expect(result.totalMassKg).toBeCloseTo(result.state.masses.reduce((sum, mass) => sum + mass, 0), 12);
  });

  it("adds a bound moon relative to its planet and recentres the complete system", () => {
    const result = buildNBodyInitialState(finalSystem(), [{
      id: "luna", parentId: "terra", massKg: 7.342e22,
      physicalRadiusM: 1.7374e6, semiMajorAxisM: 384400e3,
      eccentricity: 0.0549, inclinationRad: 0.0898,
      ascendingNodeRad: 0, argumentOfPeriapsisRad: 0,
      meanAnomalyRad: 0.5
    }]);
    expect(result.state.ids).toEqual(["star", "terra", "luna"]);
    expect(result.satelliteCount).toBe(1);
    expect(result.totalMassKg).toBeCloseTo(STAR_MASS + 5.9722e24 + 7.342e22, 10);
    expect(result.barycentrePositionResidualM).toBeLessThan(1e-3);
    expect(result.barycentreVelocityResidualMPerSecond).toBeLessThan(1e-12);
  });

  it("is deterministic when satellite phase is derived from its stable ID", () => {
    const satellite = {
      id: "luna", parentId: "terra", massKg: 7.342e22,
      physicalRadiusM: 1.7374e6, semiMajorAxisM: 384400e3,
      eccentricity: 0.0549
    };
    expect(buildNBodyInitialState(finalSystem(), [satellite]))
      .toEqual(buildNBodyInitialState(finalSystem(), [satellite]));
  });

  it("rejects unknown parents, duplicate IDs and dynamically unstable satellite orbits", () => {
    const system = finalSystem();
    const base = {
      id: "moon", parentId: "terra", massKg: 1e20,
      physicalRadiusM: 1e5, semiMajorAxisM: 4e8, eccentricity: 0
    };
    expect(() => buildNBodyInitialState(system, [{ ...base, parentId: "missing" }])).toThrow(RangeError);
    expect(() => buildNBodyInitialState(system, [{ ...base, id: "terra" }])).toThrow(RangeError);
    expect(() => buildNBodyInitialState(system, [{ ...base, semiMajorAxisM: 1e10 }])).toThrow(RangeError);
  });
});
