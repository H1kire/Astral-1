import { describe, expect, it } from "vitest";
import { orbitalPosition, orbitalVelocity } from "../src/physics";
import { resolveGravitationalEncounters } from "../src/formation/encounter-dynamics";
import { finalizePlanetarySystem, PSFE_DEFAULT_ENDPOINT_AGE_SECONDS } from "../src/formation/system-finalization";
import { exportFormationSystemForAstral } from "../src/formation/system-export";

const STAR_MASS = 1.98847e30;
const AU = 149_597_870_700;
const STAR = {
  id: "star" as const, name: "Test G star", massKg: STAR_MASS,
  radiusM: 6.957e8, luminosityW: 3.828e26,
  ageSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
  evolutionState: "main-sequence" as const
};

function createSystem() {
  const dynamics = resolveGravitationalEncounters(STAR_MASS, [
    {
      id: "inner-rocky", massKg: 5.9722e24, semiMajorAxisM: 0.8 * AU,
      eccentricity: 0.13, inclinationRad: 0.21, meanAnomalyRad: 1.17,
      ascendingNodeRad: 0.72, argumentOfPeriapsisRad: 1.31,
      physicalRadiusM: 6.371e6
    },
    {
      id: "outer-giant", massKg: 1.89813e27, semiMajorAxisM: 5.2 * AU,
      eccentricity: 0.04, inclinationRad: 0.08, meanAnomalyRad: 4.2,
      ascendingNodeRad: 2.1, argumentOfPeriapsisRad: 0.4,
      physicalRadiusM: 6.9911e7
    },
    {
      id: "circular-coplanar", massKg: 1e23, semiMajorAxisM: 2.1 * AU,
      eccentricity: 0, inclinationRad: 0, meanAnomalyRad: 5.1,
      ascendingNodeRad: 0, argumentOfPeriapsisRad: 0,
      physicalRadiusM: 2e6
    }
  ], 1, { maximumSubsteps: 1, maximumTimeStepSeconds: 1 });
  return finalizePlanetarySystem({
    id: "export-roundtrip",
    endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
    stellar: STAR,
    dynamics
  });
}

describe("PSFE to Astral-1 system export", () => {
  it("preserves physical properties and emits the renderer's orbital-body contract", () => {
    const system = createSystem();
    const exported = exportFormationSystemForAstral(system);
    expect(exported.centralBody.massKg).toBe(system.stellar.massKg);
    expect(exported.planets).toHaveLength(system.planets.length);
    expect(exported.planets.map(body => body.aM)).toEqual(
      [...system.planets].sort((a,b) => a.orbital.semiMajorAxisM-b.orbital.semiMajorAxisM)
        .map(body => body.orbital.semiMajorAxisM)
    );
    expect(exported.planets.every(body => body.parentId === "sun")).toBe(true);
    expect(exported.presentation.every(body => body.displayRadiusScale > 0)).toBe(true);
  });

  it("round-trips position and velocity at the final epoch for inclined and circular orbits", () => {
    const system = createSystem();
    const exported = exportFormationSystemForAstral(system);
    for (const body of exported.planets) {
      const actual = system.planets.find(item => item.id === body.id)!;
      const position = orbitalPosition(body, 0, system.stellar.massKg);
      const velocity = orbitalVelocity(body, 0, system.stellar.massKg);
      const expectedPosition = {
        x: actual.barycentricPositionM.x - system.starState.positionM.x,
        y: actual.barycentricPositionM.y - system.starState.positionM.y,
        z: actual.barycentricPositionM.z - system.starState.positionM.z
      };
      const expectedVelocity = {
        x: actual.barycentricVelocityMPerSecond.x - system.starState.velocityMPerSecond.x,
        y: actual.barycentricVelocityMPerSecond.y - system.starState.velocityMPerSecond.y,
        z: actual.barycentricVelocityMPerSecond.z - system.starState.velocityMPerSecond.z
      };
      const positionError = Math.hypot(
        position.x-expectedPosition.x, position.y-expectedPosition.y, position.z-expectedPosition.z
      ) / Math.max(1, Math.hypot(expectedPosition.x,expectedPosition.y,expectedPosition.z));
      const velocityError = Math.hypot(
        velocity.x-expectedVelocity.x, velocity.y-expectedVelocity.y, velocity.z-expectedVelocity.z
      ) / Math.max(1, Math.hypot(expectedVelocity.x,expectedVelocity.y,expectedVelocity.z));
      expect(positionError).toBeLessThan(1e-8);
      expect(velocityError).toBeLessThan(1e-8);
    }
  });

  it("does not mutate the source physical system", () => {
    const system = createSystem();
    const before = system.planets.map(body => ({
      id: body.id, mass: body.massKg, axis: body.orbital.semiMajorAxisM, radius: body.physicalRadiusM
    }));
    exportFormationSystemForAstral(system);
    expect(system.planets.map(body => ({
      id: body.id, mass: body.massKg, axis: body.orbital.semiMajorAxisM, radius: body.physicalRadiusM
    }))).toEqual(before);
  });
});
