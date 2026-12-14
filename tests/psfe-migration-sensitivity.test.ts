import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const AU_M = 149_597_870_700;
const SOLAR_MASS_KG = 1.98847e30;

describe("PSFE migration-trap sensitivity", () => {
  it("isolates pressure-bump trap strength at the validated envelope baseline", () => {
    const variants: {
      trapStrengthScale: number;
      migrationEnabled: boolean;
      planetCount: number;
      score: number;
      capturedGasEarthMasses: number;
      maximumInwardMigrationFactor: number;
      maximumOutwardMigrationFactor: number;
      planets: readonly (readonly [number, number])[];
    }[] = [];
    for (const scenario of [
      { trapStrengthScale: 0, migrationEnabled: true },
      { trapStrengthScale: 0.5, migrationEnabled: true },
      { trapStrengthScale: 1, migrationEnabled: true },
      { trapStrengthScale: 1.5, migrationEnabled: true },
      { trapStrengthScale: 1, migrationEnabled: false }
    ]) {
      const result = runPlanetaryFormation({
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: "astral1-10d17-migration-trap-sensitivity",
        disk: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
          diskMassKg: 0.02 * SOLAR_MASS_KG
        }
      }, {
        maximumPebbleTransportStokesNumber: 0.01,
        gasSupplyMode: "shared-throughput",
        globalFlowBudgetFraction: 1,
        runawayAccretionExponent: 0,
        enableOrbitalMigration: scenario.migrationEnabled,
        migrationTrapStrengthScale: scenario.trapStrengthScale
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
      const factors = gas.bodies.map(body =>
        body.finalSemiMajorAxisM / Math.max(body.initialSemiMajorAxisM, 1)
      );
      variants.push({
        ...scenario,
        planetCount: result.system.planets.length,
        score: result.benchmark.score,
        capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
        maximumInwardMigrationFactor: Math.max(...gas.bodies.map(body =>
          body.initialSemiMajorAxisM / Math.max(body.finalSemiMajorAxisM, 1)
        )),
        maximumOutwardMigrationFactor: Math.max(...factors),
        planets: result.system.planets.map(planet => [
          Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
          Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3))
        ])
      });
      expect(Math.abs(gas.gasMassConservationErrorKg) / gas.initialDiskGasMassKg)
        .toBeLessThan(1e-10);
      if (scenario.migrationEnabled) {
        expect(gas.capturedGasMassKg).toBeLessThanOrEqual(gas.globalDiskFlowBudgetKg * (1 + 1e-12));
      }
    }
    console.info("PSFE_10D17_MIGRATION_TRAP_SENSITIVITY", JSON.stringify(variants));
    expect(variants).toHaveLength(5);
    expect(variants.every(item => Number.isFinite(item.score) && item.planetCount > 0)).toBe(true);
  }, 180_000);
});
