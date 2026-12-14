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
      status: "completed" | "unstable";
      planetCount: number | null;
      score: number | null;
      capturedGasEarthMasses: number | null;
      maximumInwardMigrationFactor: number | null;
      maximumOutwardMigrationFactor: number | null;
      planets: readonly (readonly [number, number])[];
      error?: string;
    }[] = [];
    for (const scenario of [
      { trapStrengthScale: 0, migrationEnabled: true },
      { trapStrengthScale: 0.5, migrationEnabled: true },
      { trapStrengthScale: 1, migrationEnabled: true },
      { trapStrengthScale: 1.5, migrationEnabled: true },
      { trapStrengthScale: 1, migrationEnabled: false }
    ]) {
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
        const factors = gas.bodies.map(body =>
          body.finalSemiMajorAxisM / Math.max(body.initialSemiMajorAxisM, 1)
        );
        variants.push({
          ...scenario,
          status: "completed",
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
      } catch (error) {
        if (!(error instanceof RangeError) ||
            !error.message.includes("Encounter integration exceeded maximumSubsteps")) {
          throw error;
        }
        variants.push({
          ...scenario,
          status: "unstable",
          planetCount: null,
          score: null,
          capturedGasEarthMasses: null,
          maximumInwardMigrationFactor: null,
          maximumOutwardMigrationFactor: null,
          planets: [],
          error: error.message
        });
      }
    }
    console.info("PSFE_10D17_MIGRATION_TRAP_SENSITIVITY", JSON.stringify(variants));
    expect(variants).toHaveLength(5);
    expect(variants.every(item => item.status === "completed" || item.status === "unstable")).toBe(true);
    expect(variants.find(item => item.trapStrengthScale === 1 && item.migrationEnabled)?.status).toBe("completed");
  }, 180_000);
});
