import { describe, expect, it } from "vitest";
import { ASTRONOMICAL_UNIT } from "../src/formation/disk-model";
import { resolveGravitationalEncounters } from "../src/formation/encounter-dynamics";
import {
  finalizePlanetarySystem,
  PSFE_DEFAULT_ENDPOINT_AGE_SECONDS
} from "../src/formation/system-finalization";
import { evolveStarToEndpoint } from "../src/formation/stellar-evolution";
import { buildCelestialBodyStructure } from "../src/formation/celestial-body-structure";

const STAR_MASS = 1.98847e30;
const makeDynamics = () => resolveGravitationalEncounters(STAR_MASS, [
  {
    id: "terra",
    massKg: 5.9722e24,
    semiMajorAxisM: ASTRONOMICAL_UNIT,
    eccentricity: 0.0167,
    inclinationRad: 0.01,
    meanAnomalyRad: 0.4,
    physicalRadiusM: 6.371e6
  },
  {
    id: "mars",
    massKg: 6.4171e23,
    semiMajorAxisM: 1.52 * ASTRONOMICAL_UNIT,
    eccentricity: 0.09,
    inclinationRad: 0.03,
    meanAnomalyRad: 2.4,
    physicalRadiusM: 3.39e6
  }
], 1e6, { maximumTimeStepSeconds: 1e5 });

const star = (massKg = STAR_MASS) => ({
  id: "star" as const,
  name: "G-type star",
  massKg,
  radiusM: 6.957e8,
  luminosityW: 3.828e26,
  ageSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
  evolutionState: "main-sequence" as const
});

describe("PSFE stage 9A final system assembly", () => {
  it("assembles a barycentric star and bound planets at the 13 Gyr endpoint", () => {
    const dynamics = makeDynamics();
    const result = finalizePlanetarySystem({
      id: "formed-system",
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      stellar: star(),
      dynamics
    });
    expect(result.planets).toHaveLength(2);
    expect(result.starState.positionM).toEqual(dynamics.starState.positionM);
    expect(result.planets[0].orbital.semiMajorAxisM).toBeLessThan(
      result.planets[1].orbital.semiMajorAxisM
    );
    expect(result.planets[0].orbital.orbitalPeriodSeconds).toBeGreaterThan(0);
    expect(result.planets[0].orbital.inclinationRad).toBeCloseTo(0.01, 5);
    expect(result.planets.every(body => body.bulkDensityKgM3 > 0)).toBe(true);
  });

  it("preserves the universal body structure in the finalized physical system", () => {
    const dynamics = makeDynamics();
    const structure = buildCelestialBodyStructure({
      bodyId: "terra",
      bodyKind: "planet",
      geometry: "spherical",
      totalMassKg: 5.9722e24,
      layers: [{
        id: "bulk-solid",
        massKg: 5.9722e24,
        phase: "solid",
        bulkDensityKgM3: 5514,
        composition: [{ materialId: "silicates-and-iron", massFraction: 1 }]
      }]
    });
    const result = finalizePlanetarySystem({
      id: "structured-system",
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      stellar: star(),
      dynamics,
      bodyPhysics: [{ id: "terra", structure }]
    });
    const terra = result.planets.find(body => body.id === "terra");
    expect(terra?.structure).toEqual(structure);
    expect(result.planets.find(body => body.id === "mars")?.structure).toBeNull();
  });

  it("closes the mass ledger across star, bound planets, unbound and ejected bodies", () => {
    const dynamics = makeDynamics();
    const result = finalizePlanetarySystem({
      id: "mass-ledger",
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      stellar: star(),
      dynamics
    });
    expect(Math.abs(result.massLedger.relativeMassError)).toBeLessThan(1e-8);
    expect(Math.abs(result.massLedger.massConservationErrorKg) /
      dynamics.initialTotalMassKg).toBeLessThan(1e-8);
  });

  it("keeps small-body reservoirs as statistical metadata, not N-body particles", () => {
    const result = finalizePlanetarySystem({
      id: "reservoir-system",
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      stellar: star(),
      dynamics: makeDynamics(),
      smallBodyReservoirs: []
    });
    expect(result.smallBodyReservoirs).toEqual([]);
    expect(result.planets).toHaveLength(2);
  });

  it("rejects a stellar mass that disagrees with the encounter solution", () => {
    const dynamics = makeDynamics();
    expect(() => finalizePlanetarySystem({
      id: "bad-star",
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      stellar: star(STAR_MASS * 1.1),
      dynamics
    })).toThrow(RangeError);
  });

  it("expands planetary orbits adiabatically when a Sun-like star becomes a white dwarf", () => {
    const dynamics = resolveGravitationalEncounters(STAR_MASS, [{
      id: "terra", massKg: 5.9722e24, semiMajorAxisM: ASTRONOMICAL_UNIT,
      eccentricity: 0.0167, inclinationRad: 0.01, meanAnomalyRad: 0.4,
      physicalRadiusM: 6.371e6
    }], 1e6, { maximumTimeStepSeconds: 1e5 });
    const evolution = evolveStarToEndpoint({
      id: "star", initialMassKg: STAR_MASS, initialAgeSeconds: 0,
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS
    });
    const result = finalizePlanetarySystem({
      id: "white-dwarf-system",
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      stellar: {
        id: "star", name: "White dwarf", massKg: evolution.finalMassKg,
        radiusM: evolution.finalRadiusM, luminosityW: evolution.finalLuminosityW,
        ageSeconds: evolution.finalAgeSeconds, evolutionState: evolution.finalState
      },
      dynamics,
      stellarEvolution: evolution
    });
    expect(result.stellar.evolutionState).toBe("white-dwarf");
    expect(result.planets[0].orbital.semiMajorAxisM / ASTRONOMICAL_UNIT)
      .toBeGreaterThan(1.9);
    expect(result.massLedger.stellarMassLostKg).toBeGreaterThan(0);
    expect(Math.abs(result.massLedger.relativeMassError)).toBeLessThan(1e-8);
    expect(result.diagnostics.some(item => item.code === "stellar-mass-loss")).toBe(true);
  });

  it("can unbind planets after impulsive core-collapse mass loss", () => {
    const massiveStarMass = 15 * STAR_MASS;
    const dynamics = resolveGravitationalEncounters(massiveStarMass, [{
      id: "former-planet", massKg: 5.9722e24,
      semiMajorAxisM: ASTRONOMICAL_UNIT, eccentricity: 0,
      inclinationRad: 0, meanAnomalyRad: 0.4, physicalRadiusM: 6.371e6
    }], 1e5, { maximumTimeStepSeconds: 1e5 });
    const evolution = evolveStarToEndpoint({
      id: "star", initialMassKg: massiveStarMass, initialAgeSeconds: 0,
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS
    });
    const result = finalizePlanetarySystem({
      id: "neutron-star-system",
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      stellar: {
        id: "star", name: "Neutron star", massKg: evolution.finalMassKg,
        radiusM: evolution.finalRadiusM, luminosityW: evolution.finalLuminosityW,
        ageSeconds: evolution.finalAgeSeconds, evolutionState: evolution.finalState
      },
      dynamics,
      stellarEvolution: evolution
    });
    expect(result.stellar.evolutionState).toBe("neutron-star");
    expect(result.planets).toHaveLength(0);
    expect(result.remainingUnboundBodies).toHaveLength(1);
    expect(result.massLedger.stellarMassLostKg).toBeGreaterThan(0);
    expect(Math.abs(result.massLedger.relativeMassError)).toBeLessThan(1e-8);
  });

  it("rejects invalid endpoint and duplicate body metadata IDs", () => {
    const dynamics = makeDynamics();
    expect(() => finalizePlanetarySystem({
      id: "bad-age",
      endpointAgeSeconds: 0,
      stellar: star(),
      dynamics
    })).toThrow(RangeError);
    expect(() => finalizePlanetarySystem({
      id: "duplicate-metadata",
      endpointAgeSeconds: PSFE_DEFAULT_ENDPOINT_AGE_SECONDS,
      stellar: star(),
      dynamics,
      bodyPhysics: [{ id: "terra" }, { id: "terra" }]
    })).toThrow(RangeError);
  });
});
