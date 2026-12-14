import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const AU_M = 149_597_870_700;
const SOLAR_MASS_KG = 1.98847e30;

describe("PSFE stage 10C-3 — end-to-end disk-to-system gas coupling", () => {
  it("forms a deterministic Solar calibration system and closes the coupled gas ledger", () => {
    const config = {
      ...SOLAR_SYSTEM_FORMATION_PRESET,
      seed: "astral1-10c3-solar-calibration",
      disk: {
        ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
        // Найкраща перевірена маса диска з попереднього калібрування.
        diskMassKg: 0.015 * SOLAR_MASS_KG
      }
    };
    const result = runPlanetaryFormation(config);
    const gasCoupling = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
      stepCount: number;
      capturedGasMassKg: number;
      globalDiskFlowBudgetKg: number;
      globalFlowRejectedDemandKg: number;
      globalFlowLimitedStepCount: number;
      gasMassConservationErrorKg: number;
      bodies: readonly {
        id: string;
        coreMassKg: number;
        pebbleAccretedMassKg: number;
        capturedGasMassKg: number;
        finalEnvelopeMassKg: number;
        finalGapSupplyReductionFactor: number;
      }[];
    };
    const pebbleAccretion = result.archive.payload.stageSnapshots.pebbleAccretion as unknown as {
      stepCount: number;
      initialPebbleMassKg: number;
      remainingPebbleMassKg: number;
      totalAccretedPebbleMassKg: number;
      massConservationErrorKg: number;
      diskDustMassConservationErrorKg: number;
      bodies: readonly { id: string; initialMassKg: number; massKg: number; pebbleAccretedMassKg: number; pebbleIsolationMassKg: number }[];
    };
    const postProcessing = result.archive.payload.stageSnapshots.planetaryPostProcessing as unknown as {
      bodies: readonly {
        id: string;
        initialSolidMassKg: number;
        finalMassKg: number;
        gasEnvelopeMassFraction: number;
        nebularGasCapturedKg: number;
      }[];
      totalGasCapturedKg: number;
    };

    const formedPlanets = result.system.planets.map(planet => ({
      id: planet.id,
      massEarth: planet.massKg / EARTH_MASS_KG,
      radiusEarth: planet.physicalRadiusM / 6_371_008.4,
      semiMajorAxisAU: planet.orbital.semiMajorAxisM / AU_M
    }));

    // Один компактний рядок дозволяє зчитати реальний результат із CI без
    // великого багаторядкового дампу фізичних масивів.
    console.info("PSFE_10C3_SOLAR_CALIBRATION", JSON.stringify({
      diskMassSolar: config.disk.diskMassKg / SOLAR_MASS_KG,
      planetCount: result.system.planets.length,
      benchmarkScore: result.benchmark.score,
      benchmarkPassed: result.benchmark.passed,
      capturedGasEarthMasses: gasCoupling.capturedGasMassKg / EARTH_MASS_KG,
      globalGasFlowBudgetEarthMasses: gasCoupling.globalDiskFlowBudgetKg / EARTH_MASS_KG,
      rejectedDuplicateFlowDemandEarthMasses: gasCoupling.globalFlowRejectedDemandKg / EARTH_MASS_KG,
      globalFlowLimitedStepCount: gasCoupling.globalFlowLimitedStepCount,
      capturedPebbleEarthMasses: pebbleAccretion.totalAccretedPebbleMassKg / EARTH_MASS_KG,
      pebbleLedgerRelativeError: Math.abs(pebbleAccretion.massConservationErrorKg) /
        Math.max(pebbleAccretion.initialPebbleMassKg, 1),
      gasLedgerRelativeError: Math.abs(gasCoupling.gasMassConservationErrorKg) /
        Math.max(gasCoupling.capturedGasMassKg, 1),
      planets: formedPlanets,
      pebbleByBody: pebbleAccretion.bodies.map(body => ({
        id: body.id,
        initialCoreEarthMasses: body.initialMassKg / EARTH_MASS_KG,
        finalCoreEarthMasses: body.massKg / EARTH_MASS_KG,
        capturedPebbleEarthMasses: body.pebbleAccretedMassKg / EARTH_MASS_KG,
        pebbleIsolationEarthMasses: body.pebbleIsolationMassKg / EARTH_MASS_KG
      })),
      gasByBody: gasCoupling.bodies.map(body => ({
        id: body.id,
        coreEarthMasses: body.coreMassKg / EARTH_MASS_KG,
        pebbleAccretedEarthMasses: body.pebbleAccretedMassKg / EARTH_MASS_KG,
        capturedGasEarthMasses: body.capturedGasMassKg / EARTH_MASS_KG,
        finalEnvelopeEarthMasses: body.finalEnvelopeMassKg / EARTH_MASS_KG,
        gapSupplyFactor: body.finalGapSupplyReductionFactor
      }))
    }));

    expect(result.system.planets.length).toBeGreaterThan(0);
    expect(gasCoupling.stepCount).toBeGreaterThan(0);
    expect(pebbleAccretion.stepCount).toBeGreaterThan(0);
    expect(pebbleAccretion.totalAccretedPebbleMassKg).toBeGreaterThan(0);
    expect(Math.abs(pebbleAccretion.massConservationErrorKg) /
      pebbleAccretion.initialPebbleMassKg).toBeLessThan(1e-10);
    expect(Math.abs(pebbleAccretion.diskDustMassConservationErrorKg) /
      pebbleAccretion.initialPebbleMassKg).toBeLessThan(1e-10);
    expect(gasCoupling.capturedGasMassKg).toBeGreaterThan(0);
    expect(Math.abs(postProcessing.totalGasCapturedKg - gasCoupling.capturedGasMassKg) /
      gasCoupling.capturedGasMassKg).toBeLessThan(1e-12);
    expect(Math.abs(postProcessing.bodies.reduce((sum, body) =>
      sum + body.nebularGasCapturedKg, 0) - gasCoupling.capturedGasMassKg) /
      gasCoupling.capturedGasMassKg).toBeLessThan(1e-12);
    expect(Math.abs(gasCoupling.gasMassConservationErrorKg) /
      gasCoupling.capturedGasMassKg).toBeLessThan(1e-8);
    expect(result.archive.payload.seed).toBe(config.seed);
    expect(result.benchmark.evaluatedEpochAgeSeconds)
      .toBe(config.scenario.endpointAgeSeconds);
    expect(Number.isFinite(result.benchmark.score)).toBe(true);
  }, 120_000);
  it("keeps prescribed Solar pressure traps within moderate log-pressure amplitudes", () => {
    const amplitudes = SOLAR_SYSTEM_FORMATION_PRESET.disk.pressureBumps.map(bump => bump.amplitude);
    expect(amplitudes.length).toBe(9);
    expect(Math.max(...amplitudes)).toBeLessThanOrEqual(1.5);
    expect(amplitudes.every(value => value > 0 && Number.isFinite(value))).toBe(true);
  });

  it("bounds the Stokes profile used by the explicit coupled disk solver", () => {
    const invalid = runPlanetaryFormation;
    expect(() => invalid(SOLAR_SYSTEM_FORMATION_PRESET, {
      maximumPebbleTransportStokesNumber: 0
    })).toThrow(RangeError);
    expect(() => invalid(SOLAR_SYSTEM_FORMATION_PRESET, {
      globalFlowBudgetFraction: 0
    })).toThrow(RangeError);
  });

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
  }, 120_000);

  it("does not allow independent planetary sinks to multiply the same disk flow", () => {
    const config = {
      ...SOLAR_SYSTEM_FORMATION_PRESET,
      seed: "astral1-global-flow-budget-regression",
      disk: { ...SOLAR_SYSTEM_FORMATION_PRESET.disk, diskMassKg: 0.015 * SOLAR_MASS_KG }
    };
    const result = runPlanetaryFormation(config);
    const gas = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
      capturedGasMassKg: number;
      globalDiskFlowBudgetKg: number;
      globalFlowRejectedDemandKg: number;
      globalFlowLimitedStepCount: number;
    };
    expect(gas.globalFlowLimitedStepCount).toBeGreaterThan(0);
    expect(gas.globalFlowRejectedDemandKg).toBeGreaterThan(0);
    expect(gas.capturedGasMassKg).toBeLessThanOrEqual(
      gas.globalDiskFlowBudgetKg * (1 + 1e-12)
    );
  }, 120_000);


  it("calibrates viscous alpha against gas supply and final planetary masses", () => {
    const variants: {
      alphaViscosity: number;
      planetCount: number;
      score: number;
      capturedGasEarthMasses: number;
      sharedFlowBudgetEarthMasses: number;
      residualDiskGasEarthMasses: number;
      planets: readonly (readonly [number, number, number, number])[];
    }[] = [];
    for (const alphaViscosity of [1e-4, 3e-4, 1e-3]) {
      const config = {
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: "astral1-10d7-viscosity-sweep",
        disk: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
          diskMassKg: 0.02 * SOLAR_MASS_KG,
          alphaViscosity
        }
      };
      const result = runPlanetaryFormation(config, {
        maximumPebbleTransportStokesNumber: 0.01,
        globalFlowBudgetFraction: 1
      });
      const gas = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
        capturedGasMassKg: number;
        globalDiskFlowBudgetKg: number;
        initialDiskGasMassKg: number;
        finalDiskGasMassKg: number;
        bodies: readonly { id: string; coreMassKg: number; capturedGasMassKg: number }[];
      };
      const gasById = new Map(gas.bodies.map(body => [body.id, body]));
      variants.push({
        alphaViscosity,
        planetCount: result.system.planets.length,
        score: result.benchmark.score,
        capturedGasEarthMasses: gas.capturedGasMassKg / EARTH_MASS_KG,
        sharedFlowBudgetEarthMasses: gas.globalDiskFlowBudgetKg / EARTH_MASS_KG,
        residualDiskGasEarthMasses: gas.finalDiskGasMassKg / EARTH_MASS_KG,
        planets: result.system.planets.map(planet => {
          const body = gasById.get(planet.id);
          return [
            Number((planet.massKg / EARTH_MASS_KG).toFixed(3)),
            Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(3)),
            Number(((body?.coreMassKg ?? 0) / EARTH_MASS_KG).toFixed(3)),
            Number(((body?.capturedGasMassKg ?? 0) / EARTH_MASS_KG).toFixed(3))
          ];
        })
      });
    }
    console.info("PSFE_10D7_VISCOSITY_SWEEP", JSON.stringify(variants));
    expect(variants).toHaveLength(3);
    expect(variants.every(item => Number.isFinite(item.score) &&
      item.planetCount > 0 &&
      item.capturedGasEarthMasses <= item.sharedFlowBudgetEarthMasses * (1 + 1e-12)
    )).toBe(true);
  }, 120_000);
});
