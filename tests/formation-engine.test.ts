import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const AU_M = 149_597_870_700;

const CALIBRATION_VARIANTS = [
  {
    label: "disk-0.01-baseline",
    diskMassSolar: 0.01,
    pressureBumps: SOLAR_SYSTEM_FORMATION_PRESET.disk.pressureBumps
  },
  {
    label: "disk-0.015-baseline",
    diskMassSolar: 0.015,
    pressureBumps: SOLAR_SYSTEM_FORMATION_PRESET.disk.pressureBumps
  },
  {
    label: "disk-0.015-outer-traps",
    diskMassSolar: 0.015,
    pressureBumps: SOLAR_SYSTEM_FORMATION_PRESET.disk.pressureBumps.map(bump => {
      const au = bump.radiusM / AU_M;
      const amplitude = au === 2.5 ? 0.5 :
        au === 5.2 ? 1.8 :
        au === 9.5 ? 1.4 :
        au === 19.2 || au === 30.1 ? 1.2 : bump.amplitude;
      return { ...bump, amplitude };
    })
  }
] as const;

describe("PSFE stage 10C-3 — end-to-end disk-to-system gas coupling", () => {
  it.each(CALIBRATION_VARIANTS)(
    "calibrates $label without injecting planets",
    variant => {
      const config = {
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: `astral1-${variant.label}`,
        disk: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
          diskMassKg: variant.diskMassSolar * 1.98847e30,
          pressureBumps: variant.pressureBumps
        }
      };
      const result = runPlanetaryFormation(config);
      const gasCoupling = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
        stepCount: number;
        capturedGasMassKg: number;
        gasMassConservationErrorKg: number;
      };
      const post = result.archive.payload.stageSnapshots.planetaryPostProcessing as unknown as {
        bodies: readonly {
          id: string;
          initialSolidMassKg: number;
          finalMassKg: number;
          gasEnvelopeMassFraction: number;
          semiMajorAxisM: number;
          nebularGasCapturedKg: number;
          gapSupplyReductionFactor: number;
        }[];
      };

      console.info("PSFE_DISK_TRAP_SWEEP", JSON.stringify({
        label: variant.label,
        diskMassSolar: variant.diskMassSolar,
        planetCount: result.system.planets.length,
        benchmarkScore: result.benchmark.score,
        benchmarkPassed: result.benchmark.passed,
        gasCoupling: {
          stepCount: gasCoupling.stepCount,
          capturedGasEarthMasses: gasCoupling.capturedGasMassKg / EARTH_MASS_KG,
          relativeGasLedgerError: Math.abs(gasCoupling.gasMassConservationErrorKg) /
            Math.max(gasCoupling.capturedGasMassKg, 1)
        },
        bodies: post.bodies.map(body => ({
          id: body.id,
          semiMajorAxisAU: body.semiMajorAxisM / AU_M,
          solidCoreEarthMasses: body.initialSolidMassKg / EARTH_MASS_KG,
          finalEarthMasses: body.finalMassKg / EARTH_MASS_KG,
          capturedGasEarthMasses: body.nebularGasCapturedKg / EARTH_MASS_KG,
          envelopeFraction: body.gasEnvelopeMassFraction,
          gapSupplyReductionFactor: body.gapSupplyReductionFactor
        }))
      }));
      expect(result.system.planets.length).toBeGreaterThan(0);
      expect(gasCoupling.stepCount).toBeGreaterThan(0);
      expect(gasCoupling.capturedGasMassKg).toBeGreaterThan(0);
      expect(Number.isFinite(result.benchmark.score)).toBe(true);
    },
    120_000
  );

  it("forms a non-empty system and closes the coupled gas ledger", () => {
    const result = runPlanetaryFormation(SOLAR_SYSTEM_FORMATION_PRESET);
    const gasCoupling = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
      stepCount: number;
      capturedGasMassKg: number;
      gasMassConservationErrorKg: number;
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

    console.info("PSFE_SOLAR_TRIAL", JSON.stringify({
      planetCount: result.system.planets.length,
      benchmarkScore: result.benchmark.score,
      benchmarkPassed: result.benchmark.passed,
      planets: result.system.planets.map(planet => ({
        id: planet.id,
        massEarth: planet.massKg / EARTH_MASS_KG,
        semiMajorAxisAU: planet.orbital.semiMajorAxisM / AU_M,
        eccentricity: planet.orbital.eccentricity
      })),
      gasCoupling: {
        stepCount: gasCoupling.stepCount,
        capturedGasEarthMasses: gasCoupling.capturedGasMassKg / EARTH_MASS_KG,
        relativeGasLedgerError: Math.abs(gasCoupling.gasMassConservationErrorKg) /
          Math.max(gasCoupling.capturedGasMassKg, 1)
      },
      bodies: postProcessing.bodies.map(body => ({
        id: body.id,
        solidCoreEarthMasses: body.initialSolidMassKg / EARTH_MASS_KG,
        finalEarthMasses: body.finalMassKg / EARTH_MASS_KG,
        capturedGasEarthMasses: body.nebularGasCapturedKg / EARTH_MASS_KG,
        envelopeFraction: body.gasEnvelopeMassFraction
      }))
    }));

    expect(result.system.planets.length).toBeGreaterThan(0);
    expect(gasCoupling.stepCount).toBeGreaterThan(0);
    expect(gasCoupling.capturedGasMassKg).toBeGreaterThan(0);
    expect(Math.abs(postProcessing.totalGasCapturedKg - gasCoupling.capturedGasMassKg) /
      gasCoupling.capturedGasMassKg).toBeLessThan(1e-12);
    expect(Math.abs(postProcessing.bodies.reduce((sum, body) =>
      sum + body.nebularGasCapturedKg, 0) - gasCoupling.capturedGasMassKg) /
      gasCoupling.capturedGasMassKg).toBeLessThan(1e-12);
    expect(Math.abs(gasCoupling.gasMassConservationErrorKg) /
      gasCoupling.capturedGasMassKg).toBeLessThan(1e-8);
    expect(result.archive.payload.seed).toBe(SOLAR_SYSTEM_FORMATION_PRESET.seed);
    expect(result.benchmark.evaluatedEpochAgeSeconds)
      .toBe(SOLAR_SYSTEM_FORMATION_PRESET.scenario.endpointAgeSeconds);
    expect(Number.isFinite(result.benchmark.score)).toBe(true);
  }, 120_000);
});
