import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

describe("PSFE stage 10B — end-to-end disk-to-system run", () => {
  it("compares disk mass and radial pressure-trap calibration without injecting planets", () => {
    const variants = [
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
          const au = bump.radiusM / 149_597_870_700;
          const amplitude = au === 2.5 ? 0.5 :
            au === 5.2 ? 1.8 :
            au === 9.5 ? 1.4 :
            au === 19.2 || au === 30.1 ? 1.2 : bump.amplitude;
          return { ...bump, amplitude };
        })
      }
    ];
    for (const variant of variants) {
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
        bodies: readonly { id: string; initialSolidMassKg: number; finalMassKg: number;
          gasEnvelopeMassFraction: number; semiMajorAxisM: number; nebularGasCapturedKg: number;
          atmosphere: { gasCapturedKg: number };
          gapSupplyReductionFactor: number }[];
      };
      console.info("PSFE_DISK_TRAP_SWEEP", JSON.stringify({
        label: variant.label,
        diskMassSolar: variant.diskMassSolar,
        planetCount: result.system.planets.length,
        benchmarkScore: result.benchmark.score,
        benchmarkPassed: result.benchmark.passed,
        gasCoupling: {
          stepCount: gasCoupling.stepCount,
          capturedGasMassKg: gasCoupling.capturedGasMassKg,
          gasMassConservationErrorKg: gasCoupling.gasMassConservationErrorKg
        },
        bodies: post.bodies.map(body => ({
          id: body.id,
          semiMajorAxisAU: body.semiMajorAxisM / 149_597_870_700,
          solidCoreEarthMasses: body.initialSolidMassKg / 5.9722e24,
          finalEarthMasses: body.finalMassKg / 5.9722e24,
          envelopeFraction: body.gasEnvelopeMassFraction,
          capturedGasEarthMasses: body.nebularGasCapturedKg / 5.9722e24,
          gapSupplyReductionFactor: body.gapSupplyReductionFactor
        }))
      }));
      expect(result.system.planets.length).toBeGreaterThan(0);
      expect(Number.isFinite(result.benchmark.score)).toBe(true);
    }
  }, 180_000);

  it("forms a non-empty planetary system from the Solar System disk preset", () => {
    const result = runPlanetaryFormation(SOLAR_SYSTEM_FORMATION_PRESET);
    const snapshots = result.archive.payload.stageSnapshots as unknown as {
      dustGrowth: { particleStokesNumber: readonly number[]; pressureGradient: readonly number[]; dustSurfaceDensityKgM2: readonly number[]; gasSurfaceDensityKgM2: readonly number[] };
      planetesimalFormation: { planetesimalSurfaceDensityKgM2: readonly number[] };
    };
    const gasCoupling = result.archive.payload.stageSnapshots.gasCoupling as unknown as {
      stepCount: number; capturedGasMassKg: number; gasMassConservationErrorKg: number;
      bodies: readonly { id: string; capturedGasMassKg: number; finalEnvelopeMassKg: number }[];
    };
    const postProcessing = result.archive.payload.stageSnapshots.planetaryPostProcessing as unknown as {
      bodies: readonly { id: string; initialSolidMassKg: number; finalMassKg: number;
        gasEnvelopeMassFraction: number; gasAvailableKg: number; nebularGasCapturedKg: number;
        atmosphere: { gasCapturedKg: number } }[];
      gasAllocation: { initialGasMassKg: number; allocatedGasMassKg: number; unallocatedGasMassKg: number };
      totalGasCapturedKg: number;
    };
    console.info("PSFE_SOLAR_TRIAL", JSON.stringify({
      planetCount: result.system.planets.length,
      planets: result.system.planets.map(planet => ({ id: planet.id, massKg: planet.massKg, radiusM: planet.physicalRadiusM, semiMajorAxisM: planet.orbital.semiMajorAxisM, eccentricity: planet.orbital.eccentricity, inclinationRad: planet.orbital.inclinationRad })),
      diskInitialDustKg: result.archive.payload.stageSnapshots.diskInitial.dustMassKg,
      diskEndGasKg: result.archive.payload.stageSnapshots.diskDispersal.gasMassKg,
      formedPlanetesimalMassKg: result.archive.payload.stageSnapshots.planetesimalFormation.formedMassKg,
      streamingCells: result.archive.payload.stageSnapshots.planetesimalFormation.streamingUnstableCellCount,
      seedCellIndices: result.archive.payload.stageSnapshots.embryoSeeding.selectedCellIndices,
      planetesimalCells: snapshots.planetesimalFormation.planetesimalSurfaceDensityKgM2
        .map((density, index) => ({ index, density, stokes: snapshots.dustGrowth.particleStokesNumber[index],
          pressureGradient: snapshots.dustGrowth.pressureGradient[index] }))
        .filter(cell => cell.density > 0),
      innerDiskStokes: snapshots.dustGrowth.particleStokesNumber.slice(0, 50),
      gapDiskDust: snapshots.dustGrowth.dustSurfaceDensityKgM2.slice(35, 65),
      gapDiskGas: snapshots.dustGrowth.gasSurfaceDensityKgM2.slice(35, 65),
      gapDiskStokes: snapshots.dustGrowth.particleStokesNumber.slice(35, 65),
      gapDiskPressureGradient: snapshots.dustGrowth.pressureGradient.slice(35, 65),
      snowLineM: result.archive.payload.stageSnapshots.diskEvolution.waterSnowLineRadiusM,
      innerDiskPressureGradient: snapshots.dustGrowth.pressureGradient.slice(0, 50),
      innerDiskPlanetesimals: snapshots.planetesimalFormation.planetesimalSurfaceDensityKgM2.slice(0, 50),
      seededMassKg: result.archive.payload.stageSnapshots.embryoSeeding.seededMassKg,
      gasBudget: postProcessing.gasAllocation,
      gasCapturedTotalKg: postProcessing.totalGasCapturedKg,
      coupledGasCapturedKg: gasCoupling.capturedGasMassKg,
      gasCouplingSteps: gasCoupling.stepCount,
      gasLedgerErrorKg: gasCoupling.gasMassConservationErrorKg,
      gasByBody: postProcessing.bodies.map(body => ({
        id: body.id,
        solidCoreEarthMasses: body.initialSolidMassKg / 5.9722e24,
        finalEarthMasses: body.finalMassKg / 5.9722e24,
        envelopeFraction: body.gasEnvelopeMassFraction,
        allocatedGasEarthMasses: body.gasAvailableKg / 5.9722e24,
        capturedGasEarthMasses: body.nebularGasCapturedKg / 5.9722e24
      })),
      accretedMassKg: result.archive.payload.stageSnapshots.embryoAccretion.accretedMassKg,
      remainingPlanetesimalMassKg: result.archive.payload.stageSnapshots.embryoAccretion.remainingPlanetesimalMassKg,
      benchmarkScore: result.benchmark.score,
      benchmarkPassed: result.benchmark.passed,
      missing: result.benchmark.missingPlanetIds,
      unexpected: result.benchmark.unexpectedPlanetIds,
      metricFailures: result.benchmark.metrics.filter(metric => !metric.passed).map(metric => ({ bodyId: metric.bodyId, parameter: metric.parameter, score: metric.score }))
    }));
    expect(result.system.planets.length).toBeGreaterThan(0);
    expect(gasCoupling.stepCount).toBeGreaterThan(0);
    expect(gasCoupling.capturedGasMassKg).toBeGreaterThan(0);
    expect(postProcessing.totalGasCapturedKg).toBeCloseTo(gasCoupling.capturedGasMassKg, 10);
    expect(postProcessing.bodies.reduce((sum, body) => sum + body.nebularGasCapturedKg, 0))
      .toBeCloseTo(gasCoupling.capturedGasMassKg, 10);
    expect(Math.abs(gasCoupling.gasMassConservationErrorKg) / gasCoupling.capturedGasMassKg)
      .toBeLessThan(1e-8);
    expect(result.archive.payload.seed).toBe(SOLAR_SYSTEM_FORMATION_PRESET.seed);
    expect(result.archive.payload.stageSnapshots.planetesimalFormation).toBeDefined();
    expect(result.benchmark.evaluatedEpochAgeSeconds)
      .toBe(SOLAR_SYSTEM_FORMATION_PRESET.scenario.endpointAgeSeconds);
    // The calibration score is reported honestly; this test does not force a pass.
    expect(Number.isFinite(result.benchmark.score)).toBe(true);
  }, 120_000);
});
