import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const AU_M = 149_597_870_700;
const SOLAR_MASS_KG = 1.98847e30;

const migrationTrapCases = [
  { trapStrengthScale: 0, migrationEnabled: true, expectedUnstable: true },
  { trapStrengthScale: 0.5, migrationEnabled: true, expectedUnstable: false },
  { trapStrengthScale: 1, migrationEnabled: true, expectedUnstable: false },
  { trapStrengthScale: 1.5, migrationEnabled: true, expectedUnstable: false },
  { trapStrengthScale: 1, migrationEnabled: false, expectedUnstable: false }
] as const;

describe("PSFE migration-trap sensitivity", () => {
  for (const scenario of migrationTrapCases) {
    it(`calibrates trap strength ${scenario.trapStrengthScale} with migration ${scenario.migrationEnabled ? "enabled" : "disabled"}`, () => {
      try {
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
        const measurement = {
          trapStrengthScale: scenario.trapStrengthScale,
          migrationEnabled: scenario.migrationEnabled,
          planetCount: result.system.planets.length,
          score: result.benchmark.score,
          capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
          maximumInwardMigrationFactor: Math.max(...gas.bodies.map(body =>
            body.initialSemiMajorAxisM / Math.max(body.finalSemiMajorAxisM, 1)
          )),
          maximumOutwardMigrationFactor: Math.max(...gas.bodies.map(body =>
            body.finalSemiMajorAxisM / Math.max(body.initialSemiMajorAxisM, 1)
          )),
          planets: result.system.planets.map(planet => [
            Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
            Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3))
          ])
        };
        console.info("PSFE_10D19_MIGRATION_TRAP_CASE", JSON.stringify(measurement));
        expect(Number.isFinite(measurement.score)).toBe(true);
        expect(measurement.planetCount).toBeGreaterThan(0);
        expect(Math.abs(gas.gasMassConservationErrorKg) / gas.initialDiskGasMassKg)
          .toBeLessThan(1e-10);
        if (scenario.migrationEnabled) {
          expect(gas.capturedGasMassKg).toBeLessThanOrEqual(
            gas.globalDiskFlowBudgetKg * (1 + 1e-12)
          );
        }
        expect(scenario.expectedUnstable).toBe(false);
      } catch (error) {
        const isEncounterLimit = error instanceof RangeError &&
          error.message.includes("Encounter integration exceeded maximumSubsteps");
        if (!scenario.expectedUnstable || !isEncounterLimit) throw error;
        console.info("PSFE_10D19_MIGRATION_TRAP_UNSTABLE", JSON.stringify({
          trapStrengthScale: scenario.trapStrengthScale,
          migrationEnabled: scenario.migrationEnabled,
          error: error.message
        }));
      }
    }, 90_000);
  }
});
