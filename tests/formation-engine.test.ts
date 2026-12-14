import { describe, expect, it } from "vitest";
import { ProtoplanetaryDisk } from "../src/formation/disk-model";
import {
  deriveCondensationFrontPressureBumps,
  deriveTurbulentZonalFlowBumps,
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
      gasSupplyMode: "local-annulus" | "shared-throughput";
      gasMassConservationErrorKg: number;
      migrationSubstepCount: number;
      migrationHistory: readonly { elapsedTimeSeconds: number; semiMajorAxesM: readonly number[]; localGasFractions: readonly number[]; activeResonances: readonly { innerBodyId: string; outerBodyId: string; periodRatio: number }[] }[];
      migrationResonanceCaptures: readonly { innerBodyId: string; outerBodyId: string; resonance: string; capturedAtSeconds: number }[];
      activeMigrationResonances: readonly { innerBodyId: string; outerBodyId: string; periodRatio: number }[];
      bodies: readonly {
        id: string;
        coreMassKg: number;
        pebbleAccretedMassKg: number;
        capturedGasMassKg: number;
        finalEnvelopeMassKg: number;
        finalGapSupplyReductionFactor: number;
        initialSemiMajorAxisM: number;
        finalSemiMajorAxisM: number;
        netMigrationM: number;
        finalKelvinHelmholtzTimescaleSeconds: number;
        finalRunawayAccretionFactor: number;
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
    const diskDispersal = result.archive.payload.stageSnapshots.diskDispersal as unknown as {
      gasMassKg: number;
      photoevaporatedGasKg: number;
      dustMassKg: number;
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
      gasSupplyMode: gasCoupling.gasSupplyMode,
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
        gapSupplyFactor: body.finalGapSupplyReductionFactor,
        initialOrbitAU: body.initialSemiMajorAxisM / AU_M,
        finalOrbitAU: body.finalSemiMajorAxisM / AU_M,
        migrationAU: body.netMigrationM / AU_M
      }))
    }));

    expect(result.system.planets.length).toBeGreaterThan(0);
    expect(gasCoupling.stepCount).toBeGreaterThan(0);
    expect(gasCoupling.migrationSubstepCount).toBeGreaterThan(0);
    expect(gasCoupling.migrationHistory.length).toBe(gasCoupling.stepCount);
    expect(gasCoupling.migrationHistory.every(frame => Array.isArray(frame.activeResonances))).toBe(true);
    expect(Array.isArray(gasCoupling.migrationResonanceCaptures)).toBe(true);
    expect(Array.isArray(gasCoupling.activeMigrationResonances)).toBe(true);
    expect(gasCoupling.bodies.some(body => body.netMigrationM !== 0)).toBe(true);
    expect(gasCoupling.bodies.every(body =>
      Number.isFinite(body.finalKelvinHelmholtzTimescaleSeconds) &&
      body.finalKelvinHelmholtzTimescaleSeconds > 0 &&
      body.finalRunawayAccretionFactor > 0 &&
      body.finalRunawayAccretionFactor <= 1
    )).toBe(true);
    expect(diskDispersal.gasMassKg).toBe(0);
    expect(diskDispersal.photoevaporatedGasKg).toBeGreaterThan(0);
    expect(diskDispersal.dustMassKg).toBeGreaterThan(0);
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
  it("derives pressure structures from volatile condensation temperatures, not planetary orbits", () => {
    expect(SOLAR_SYSTEM_FORMATION_PRESET.disk.pressureBumps).toEqual([]);
    const disk = new ProtoplanetaryDisk({
      stellarMassKg: SOLAR_SYSTEM_FORMATION_PRESET.star.massKg,
      stellarLuminosityW: SOLAR_SYSTEM_FORMATION_PRESET.star.luminosityW,
      stellarRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.star.radiusM,
      diskMassKg: SOLAR_SYSTEM_FORMATION_PRESET.disk.diskMassKg,
      innerRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.innerRadiusM,
      outerRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.outerRadiusM,
      characteristicRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.characteristicRadiusM,
      metallicityDex: SOLAR_SYSTEM_FORMATION_PRESET.disk.metallicityDex,
      alphaViscosity: SOLAR_SYSTEM_FORMATION_PRESET.disk.alphaViscosity,
      gasToDustRatio: SOLAR_SYSTEM_FORMATION_PRESET.disk.gasToDustRatio
    });
    const bumps = deriveCondensationFrontPressureBumps(disk);
    expect(bumps.map(item => item.volatile)).toEqual([
      "water", "ammonia", "carbon-dioxide", "methane"
    ]);
    for (const bump of bumps) {
      expect(disk.temperatureAt(bump.radiusM)).toBeCloseTo(bump.condensationTemperatureK, 8);
      expect(bump.widthM).toBeGreaterThan(0);
      expect(bump.amplitude).toBeGreaterThan(0);
      expect(bump.amplitude).toBeLessThanOrEqual(0.9);
    }
    expect(bumps.every((bump, index) =>
      index === 0 || bump.radiusM > bumps[index - 1].radiusM
    )).toBe(true);
  });

  it("generates deterministic, seed-dependent zonal flows from disk turbulence", () => {
    const disk = new ProtoplanetaryDisk({
      stellarMassKg: SOLAR_SYSTEM_FORMATION_PRESET.star.massKg,
      stellarLuminosityW: SOLAR_SYSTEM_FORMATION_PRESET.star.luminosityW,
      stellarRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.star.radiusM,
      diskMassKg: SOLAR_SYSTEM_FORMATION_PRESET.disk.diskMassKg,
      innerRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.innerRadiusM,
      outerRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.outerRadiusM,
      characteristicRadiusM: SOLAR_SYSTEM_FORMATION_PRESET.disk.characteristicRadiusM,
      metallicityDex: SOLAR_SYSTEM_FORMATION_PRESET.disk.metallicityDex,
      alphaViscosity: SOLAR_SYSTEM_FORMATION_PRESET.disk.alphaViscosity,
      gasToDustRatio: SOLAR_SYSTEM_FORMATION_PRESET.disk.gasToDustRatio
    });
    const first = deriveTurbulentZonalFlowBumps(disk, "zonal-flow-regression");
    const repeated = deriveTurbulentZonalFlowBumps(disk, "zonal-flow-regression");
    const alternate = deriveTurbulentZonalFlowBumps(disk, "alternate-zonal-seed");
    expect(first).toHaveLength(9);
    expect(first).toEqual(repeated);
    expect(first.map(item => item.radiusM)).not.toEqual(alternate.map(item => item.radiusM));
    expect(first.every(item =>
      item.origin === "turbulent-zonal-flow" &&
      item.widthM > 0 &&
      item.amplitude > 0 &&
      item.radiusM > disk.input.innerRadiusM &&
      item.radiusM < disk.input.outerRadiusM
    )).toBe(true);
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

  it("does not allow independent planetary sinks to multiply the same disk flow", () => {
    const config = {
      ...SOLAR_SYSTEM_FORMATION_PRESET,
      seed: "astral1-global-flow-budget-regression",
      disk: { ...SOLAR_SYSTEM_FORMATION_PRESET.disk, diskMassKg: 0.015 * SOLAR_MASS_KG }
    };
    const result = runPlanetaryFormation(config, {
      gasSupplyMode: "shared-throughput",
      globalFlowBudgetFraction: 0.01
    });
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




});
