import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const SOLAR_MASS_KG = 1.98847e30;

describe("PSFE migration without hand-placed Solar System traps", () => {
  it("forms a system from the smooth disk without pre-seeded planetary orbit traps", () => {
    expect(SOLAR_SYSTEM_FORMATION_PRESET.disk.pressureBumps).toEqual([]);
    const result = runPlanetaryFormation({
      ...SOLAR_SYSTEM_FORMATION_PRESET,
      seed: "astral1-10d18-no-preset-pressure-traps",
      disk: {
        ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
        diskMassKg: 0.02 * SOLAR_MASS_KG
      }
    }, {
      maximumPebbleTransportStokesNumber: 0.01,
      gasSupplyMode: "shared-throughput",
      globalFlowBudgetFraction: 1,
      runawayAccretionExponent: 0,
      maximumEncounterSubsteps: 100_000
    });
    const gas = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
      capturedGasMassKg: number;
      globalDiskFlowBudgetKg: number;
      gasMassConservationErrorKg: number;
      initialDiskGasMassKg: number;
      bodies: readonly {
        initialSemiMajorAxisM: number;
        finalSemiMajorAxisM: number;
      }[];
    };
    const measurement = {
      planetCount: result.system.planets.length,
      score: result.benchmark.score,
      capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
      maximumInwardMigrationFactor: Math.max(...gas.bodies.map(body =>
        body.initialSemiMajorAxisM / Math.max(body.finalSemiMajorAxisM, 1)
      )),
      planets: result.system.planets.map(planet => ({
        massEarth: Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
        axisAU: Number((planet.orbital.semiMajorAxisM / 149_597_870_700).toFixed(3))
      }))
    };
    console.info("PSFE_10D20_NO_PRESET_TRAPS", JSON.stringify(measurement));
    expect(measurement.planetCount).toBe(8);
    expect(Number.isFinite(measurement.score)).toBe(true);
    expect(Math.abs(gas.gasMassConservationErrorKg) / gas.initialDiskGasMassKg)
      .toBeLessThan(1e-10);
    expect(gas.capturedGasMassKg).toBeLessThanOrEqual(
      gas.globalDiskFlowBudgetKg * (1 + 1e-12)
    );
  }, 180_000);
});
