import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const AU_M = 149_597_870_700;
const SOLAR_MASS_KG = 1.98847e30;

describe("PSFE offline Solar calibration matrices", () => {
  it("calibrates disk mass and shared gas-flow fraction as a coupled matrix", () => {
    const variants: {
      diskMassSolar: number;
      globalFlowBudgetFraction: number;
      planetCount: number;
      score: number;
      capturedGasEarthMasses: number;
      sharedFlowBudgetEarthMasses: number;
      planets: readonly (readonly [number, number, number, number, number])[];
    }[] = [];
    const calibrationCases = [
      { diskMassSolar: 0.0175, globalFlowBudgetFraction: 0.25 },
      { diskMassSolar: 0.02, globalFlowBudgetFraction: 0.25 },
      { diskMassSolar: 0.0225, globalFlowBudgetFraction: 0.25 }
    ];
    for (const { diskMassSolar, globalFlowBudgetFraction } of calibrationCases) {
        const config = {
          ...SOLAR_SYSTEM_FORMATION_PRESET,
          seed: "astral1-10d6-gas-flow-matrix",
          disk: {
            ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
            diskMassKg: diskMassSolar * SOLAR_MASS_KG
          }
        };
        const result = runPlanetaryFormation(config, {
          maximumPebbleTransportStokesNumber: 0.01,
          gasSupplyMode: "shared-throughput",
          globalFlowBudgetFraction
        });
        const gas = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
          capturedGasMassKg: number;
          globalDiskFlowBudgetKg: number;
          bodies: readonly {
            id: string;
            coreMassKg: number;
            capturedGasMassKg: number;
            finalGapSupplyReductionFactor: number;
          }[];
        };
        const gasById = new Map(gas.bodies.map(body => [body.id, body]));
        variants.push({
          diskMassSolar,
          globalFlowBudgetFraction,
          planetCount: result.system.planets.length,
          score: result.benchmark.score,
          capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
          sharedFlowBudgetEarthMasses: gas.globalDiskFlowBudgetKg / EARTH_MASS_KG,
          planets: result.system.planets.map(planet => {
            const body = gasById.get(planet.id);
            return [
              Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
              Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3)),
              Number(((body?.coreMassKg ?? 0) / EARTH_MASS_KG).toFixed(3)),
              Number(((body?.capturedGasMassKg ?? 0) / EARTH_MASS_KG).toFixed(3)),
              Number((body?.finalGapSupplyReductionFactor ?? 0).toFixed(4))
            ];
          })
        });
    }
    console.info("PSFE_10D6_GAS_FLOW_MATRIX", JSON.stringify(variants));
    expect(variants).toHaveLength(3);
    expect(variants.every(item => Number.isFinite(item.score) &&
      item.planetCount > 0 &&
      item.capturedGasEarthMasses <= item.sharedFlowBudgetEarthMasses * (1 + 1e-12)
    )).toBe(true);
  }, 90_000);


  it("calibrates local-annulus gas capture across higher Solar disk masses", () => {
    const variants: {
      diskMassSolar: number;
      planetCount: number;
      score: number;
      capturedGasEarthMasses: number;
      referenceFlowEarthMasses: number;
      planets: readonly (readonly [number, number])[];
    }[] = [];
    for (const diskMassSolar of [0.02, 0.0225]) {
      const config = {
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: "astral1-10d8-local-annulus-mass-sweep",
        disk: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
          diskMassKg: diskMassSolar * SOLAR_MASS_KG
        }
      };
      const result = runPlanetaryFormation(config, {
        maximumPebbleTransportStokesNumber: 0.01,
        gasSupplyMode: "local-annulus"
      });
      const gas = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
        gasSupplyMode: "local-annulus" | "shared-throughput";
        capturedGasMassKg: number;
        globalDiskFlowBudgetKg: number;
        globalFlowLimitedStepCount: number;
        gasMassConservationErrorKg: number;
        initialDiskGasMassKg: number;
      };
      variants.push({
        diskMassSolar,
        planetCount: result.system.planets.length,
        score: result.benchmark.score,
        capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
        referenceFlowEarthMasses: gas.globalDiskFlowBudgetKg / EARTH_MASS_KG,
        planets: result.system.planets.map(planet => [
          Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
          Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3))
        ])
      });
      expect(gas.gasSupplyMode).toBe("local-annulus");
      expect(gas.globalFlowLimitedStepCount).toBe(0);
      expect(Math.abs(gas.gasMassConservationErrorKg) /
        gas.initialDiskGasMassKg).toBeLessThan(1e-10);
    }
    console.info("PSFE_10D8_LOCAL_ANNULUS_MATRIX", JSON.stringify(variants));
    expect(variants).toHaveLength(2);
    expect(variants.every(item => Number.isFinite(item.score) && item.planetCount > 0)).toBe(true);
  }, 90_000);

});
