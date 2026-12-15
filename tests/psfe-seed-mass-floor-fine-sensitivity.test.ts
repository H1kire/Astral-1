import { afterEach, describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const SOLAR_MASS_KG = 1.98847e30;
const AU_M = 149_597_870_700;
const YEAR_SECONDS = 365.25 * 24 * 60 * 60;

// The earlier coarse sweep bracketed the eight-body region between 3e23 and 1e24 kg.
const seedMassFloors = [4e23, 5e23, 6e23, 7e23, 8e23] as const;

afterEach(async () => {
  await new Promise<void>(resolve => setTimeout(resolve, 0));
});

describe("PSFE fine embryo seed-mass floor calibration", () => {
  const measurements: Record<string, unknown>[] = [];

  for (const minimumEmbryoSeedMassKg of seedMassFloors) {
    it(`measures seed floor ${minimumEmbryoSeedMassKg} kg`, () => {
      const result = runPlanetaryFormation({
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: "astral1-10d23-seed-mass-floor-sensitivity",
        modelVersion: "psfe-10d.31",
        disk: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
          diskMassKg: 0.02 * SOLAR_MASS_KG
        }
      }, {
        maximumPebbleTransportStokesNumber: 0.01,
        gasSupplyMode: "shared-throughput",
        globalFlowBudgetFraction: 0.25,
        runawayAccretionExponent: 0,
        maximumEncounterSubsteps: 100_000,
        minimumSeedSpacingMutualHillRadii: 8,
        minimumEmbryoSeedMassKg
      });

      const stages = result.archive.payload.stageSnapshots as unknown as {
        embryoSeeding: {
          seeds: readonly { id: string; semiMajorAxisM: number; massKg: number }[];
          seededMassKg: number;
          selectedCellIndices: readonly number[];
        };
        planetesimalFormation: {
          formedMassKg: number;
          streamingUnstableCellCount: number;
        };
        embryoAccretion: {
          mergerCount: number;
          mergedEmbryoIds: readonly string[];
        };
        gasCoupling: {
          capturedGasMassKg: number;
          globalDiskFlowBudgetKg: number;
          gasMassConservationErrorKg: number;
          initialDiskGasMassKg: number;
          bodies: readonly {
            id: string;
            initialCoreMassKg: number;
            coreMassKg: number;
            pebbleAccretedMassKg: number;
            pebbleIsolationMassKg: number;
            finalEnvelopeMassKg: number;
            capturedGasMassKg: number;
            finalKelvinHelmholtzTimescaleSeconds: number;
            finalRunawayAccretionFactor: number;
            finalSemiMajorAxisM: number;
            finalLocalGasFraction: number;
          }[];
        };
        encounters: {
          collisionCount: number;
          mergerCount: number;
          ejectionCount: number;
          closeEncounterCount: number;
          substepCount: number;
        };
      };
      const metricGroups: Record<string, { passed: number; total: number }> = {};
      for (const metric of result.benchmark.metrics) {
        if (!["planet-mass", "planet-radius", "semi-major-axis", "eccentricity", "inclination"]
          .includes(metric.parameter)) continue;
        const group = metricGroups[metric.parameter] ?? { passed: 0, total: 0 };
        group.total += 1;
        if (metric.passed) group.passed += 1;
        metricGroups[metric.parameter] = group;
      }

      const measurement = {
        minimumSeedMassKg: minimumEmbryoSeedMassKg,
        minimumSeedMassEarth: minimumEmbryoSeedMassKg / EARTH_MASS_KG,
        unstableCells: stages.planetesimalFormation.streamingUnstableCellCount,
        seedCount: stages.embryoSeeding.seeds.length,
        seededSolidEarthMasses: stages.embryoSeeding.seededMassKg / EARTH_MASS_KG,
        availablePlanetesimalEarthMasses: stages.planetesimalFormation.formedMassKg / EARTH_MASS_KG,
        finalPlanetCount: result.system.planets.length,
        majorPlanetCount: result.architecture.majorPlanetCount,
        terrestrialCount: result.architecture.terrestrialCount,
        giantCount: result.architecture.giantCount,
        earthLikeCandidateCount: result.architecture.earthLikeCandidates.length,
        earthLikeCandidates: result.architecture.earthLikeCandidates.map(candidate => ({
          massEarth: Number(candidate.massEarth.toFixed(4)),
          axisAu: Number(candidate.semiMajorAxisAu.toFixed(4)),
          temperatureK: Number(candidate.equilibriumTemperatureK.toFixed(2)),
          confidence: candidate.confidence
        })),
        gas: {
          capturedGasEarthMasses: stages.gasCoupling.capturedGasMassKg / EARTH_MASS_KG,
          globalFlowBudgetEarthMasses: stages.gasCoupling.globalDiskFlowBudgetKg / EARTH_MASS_KG,
          conservationRelativeError: Math.abs(stages.gasCoupling.gasMassConservationErrorKg) /
            stages.gasCoupling.initialDiskGasMassKg,
          bodies: stages.gasCoupling.bodies.map(body => ({
            id: body.id,
            coreEarth: Number((body.coreMassKg / EARTH_MASS_KG).toFixed(4)),
            pebbleEarth: Number((body.pebbleAccretedMassKg / EARTH_MASS_KG).toFixed(4)),
            envelopeEarth: Number((body.finalEnvelopeMassKg / EARTH_MASS_KG).toFixed(4)),
            capturedGasEarth: Number((body.capturedGasMassKg / EARTH_MASS_KG).toFixed(4)),
            finalMassEarth: Number(((body.coreMassKg + body.finalEnvelopeMassKg) / EARTH_MASS_KG).toFixed(4)),
            finalAxisAu: Number((body.finalSemiMajorAxisM / AU_M).toFixed(4)),
            finalLocalGasFraction: Number(body.finalLocalGasFraction.toFixed(5)),
            finalKhMyr: Number((body.finalKelvinHelmholtzTimescaleSeconds / (1e6 * YEAR_SECONDS)).toFixed(5)),
            runawayFactor: Number(body.finalRunawayAccretionFactor.toFixed(5))
          }))
        },
        mergers: {
          accretion: stages.embryoAccretion.mergerCount,
          accretionMergedIds: stages.embryoAccretion.mergedEmbryoIds,
          nBody: stages.encounters
        },
        benchmark: {
          score: Number(result.benchmark.score.toFixed(3)),
          passed: result.benchmark.passed,
          missingPlanetIds: result.benchmark.missingPlanetIds,
          unexpectedPlanetCount: result.benchmark.unexpectedPlanetIds.length,
          parameterPassCounts: metricGroups
        },
        planets: result.system.planets.map(planet => ({
          massEarth: Number((planet.massKg / EARTH_MASS_KG).toFixed(4)),
          axisAu: Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(4)),
          eccentricity: Number(planet.orbital.eccentricity.toFixed(6)),
          inclinationDeg: Number((planet.orbital.inclinationRad * 180 / Math.PI).toFixed(5)),
          radiusEarth: Number((planet.physicalRadiusM / 6_371_008.4).toFixed(4)),
          classification: result.architecture.visualBodies.find(body => body.id === planet.id)?.class ?? "unknown"
        }))
      };

      measurements.push(measurement);
      console.info("PSFE_10D31_SEED_MASS_FINE_CASE", JSON.stringify(measurement));

      expect(stages.embryoSeeding.seeds.length).toBeGreaterThan(0);
      expect(result.system.planets.length).toBeGreaterThan(0);
      expect(stages.embryoSeeding.selectedCellIndices).toHaveLength(stages.embryoSeeding.seeds.length);
      expect(new Set(stages.embryoSeeding.selectedCellIndices).size)
        .toBe(stages.embryoSeeding.selectedCellIndices.length);
      expect(stages.embryoSeeding.seededMassKg)
        .toBeLessThanOrEqual(stages.planetesimalFormation.formedMassKg * (1 + 1e-12));
      expect(measurement.gas.conservationRelativeError as number).toBeLessThan(1e-10);
      expect(stages.gasCoupling.capturedGasMassKg).toBeLessThanOrEqual(
        stages.gasCoupling.globalDiskFlowBudgetKg * (1 + 1e-12)
      );
      expect(Number.isFinite(result.benchmark.score)).toBe(true);
    }, 120_000);
  }

  it("records the complete fine seed-mass calibration sweep", () => {
    expect(measurements).toHaveLength(seedMassFloors.length);
  });
});
