import { describe, expect, it } from "vitest";
import { formCircumplanetarySatelliteSystems } from "../src/formation/circumplanetary-disk-formation";
import type { DiskEvolutionSnapshot } from "../src/formation/disk-evolution";

const AU = 149_597_870_700;
const YEAR = 365.25 * 24 * 60 * 60;
const SOLAR_MASS = 1.98847e30;
const JUPITER_MASS = 1.89813e27;
const JUPITER_RADIUS = 6.9911e7;

function makeSnapshot(edges: number[], gasSigma: number, dustSigma: number): DiskEvolutionSnapshot {
  const cells = edges.length - 1;
  return {
    elapsedTimeSeconds: 1e6 * YEAR,
    gasMassKg: 1,
    planetAccretedGasKg: 0,
    planetesimalDustTransferredKg: 0,
    planetAccretedDustKg: 0,
    dustMassKg: 1,
    accretedGasKg: 0,
    accretedDustKg: 0,
    photoevaporatedGasKg: 0,
    photoevaporatedDustKg: 0,
    stellarAccretionRateKgPerSecond: 0,
    waterSnowLineRadiusM: 3 * AU,
    gasRadialFluxKgPerSecond: Array(cells).fill(0),
    gasSurfaceDensityKgM2: Array(cells).fill(gasSigma),
    dustSurfaceDensityKgM2: Array(cells).fill(dustSigma),
    temperatureK: Array(cells).fill(120),
    toomreQ: Array(cells).fill(10),
    pressureGradient: Array(cells).fill(-2),
    dustStokesNumber: Array(cells).fill(0.01),
    dustRadialVelocityMPerSecond: Array(cells).fill(0),
    gravitationallyUnstableCellCount: 0
  };
}

describe("circumplanetary satellite formation from live disk profiles", () => {
  it("derives CPD supply and satellite candidates from the residual disk, without synthetic peaks", () => {
    const edges = Array.from({ length: 81 }, (_, index) =>
      0.5 * AU + index / 80 * AU
    );
    const result = formCircumplanetarySatelliteSystems({
      stellarMassKg: SOLAR_MASS,
      radialEdgesM: edges,
      gasSnapshot: makeSnapshot(edges, 1_000, 10),
      diskLifetimeSeconds: 1e6 * YEAR,
      solidCaptureEfficiency: 0.5,
      planets: [{
        id: "jupiter",
        massKg: JUPITER_MASS,
        radiusM: JUPITER_RADIUS,
        semiMajorAxisM: AU,
        eccentricity: 0
      }]
    });
    expect(result.status).toBe("reduced-order-formation-not-long-term-survival");
    expect(result.planets).toHaveLength(1);
    expect(result.planets[0].feedingZoneSolidMassKg).toBeGreaterThan(0);
    expect(result.planets[0].capturedSolidMassKg).toBeGreaterThan(0);
    expect(result.planets[0].circularizedSolidMassKg)
      .toBeLessThanOrEqual(result.planets[0].capturedSolidMassKg);
    expect(result.satelliteCount).toBe(result.planets[0].satelliteCount);
    expect(result.planets[0].formation?.massConservationErrorKg ?? 0).toBeCloseTo(0, 5);
  });

  it("enables bounded capture from the incoming Stokes coupling without assuming unity", () => {
    const edges = Array.from({ length: 81 }, (_, index) =>
      0.5 * AU + index / 80 * AU
    );
    const result = formCircumplanetarySatelliteSystems({
      stellarMassKg: SOLAR_MASS,
      radialEdgesM: edges,
      gasSnapshot: makeSnapshot(edges, 1_000, 10),
      diskLifetimeSeconds: 1e6 * YEAR,
      planets: [{
        id: "super-earth",
        massKg: 1.42 * 5.9722e24,
        radiusM: 1.44 * 6_371_000,
        semiMajorAxisM: AU,
        eccentricity: 0
      }]
    });
    expect(result.planets[0].meanIncomingStokesNumber).toBeCloseTo(0.01, 12);
    expect(result.planets[0].aerodynamicCaptureFraction).toBeGreaterThan(0);
    expect(result.planets[0].aerodynamicCaptureFraction).toBeLessThan(1);
    expect(result.planets[0].capturedSolidMassKg).toBeGreaterThan(0);
  });

  it("shares overlapping feeding-zone annuli instead of double counting the same solids", () => {
    const edges = Array.from({ length: 81 }, (_, index) =>
      0.5 * AU + index / 80 * AU
    );
    const snapshot = makeSnapshot(edges, 1_000, 10);
    const result = formCircumplanetarySatelliteSystems({
      stellarMassKg: SOLAR_MASS,
      radialEdgesM: edges,
      gasSnapshot: snapshot,
      diskLifetimeSeconds: 1e6 * YEAR,
      planets: [0.99, 1.01].map((axis, index) => ({
        id: `giant-${index}`,
        massKg: JUPITER_MASS,
        radiusM: JUPITER_RADIUS,
        semiMajorAxisM: axis * AU,
        eccentricity: 0
      }))
    });
    const diskMass = snapshot.dustSurfaceDensityKgM2.reduce((sum, sigma, index) =>
      sum + sigma * Math.PI * (edges[index + 1] ** 2 - edges[index] ** 2), 0
    );
    expect(result.totalFeedingZoneSolidMassKg).toBeLessThanOrEqual(diskMass * (1 + 1e-12));
  });

  it("returns zero satellites when the residual solid reservoir is empty", () => {
    const edges = Array.from({ length: 81 }, (_, index) =>
      0.5 * AU + index / 80 * AU
    );
    const result = formCircumplanetarySatelliteSystems({
      stellarMassKg: SOLAR_MASS,
      radialEdgesM: edges,
      gasSnapshot: makeSnapshot(edges, 1_000, 0),
      diskLifetimeSeconds: 1e6 * YEAR,
      planets: [{
        id: "jupiter",
        massKg: JUPITER_MASS,
        radiusM: JUPITER_RADIUS,
        semiMajorAxisM: AU,
        eccentricity: 0
      }]
    });
    expect(result.satelliteCount).toBe(0);
    expect(result.planets[0].capturedSolidMassKg).toBe(0);
  });
});
