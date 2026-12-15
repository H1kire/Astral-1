import { afterEach, describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const SOLAR_MASS_KG = 1.98847e30;
const AU_M = 149_597_870_700;
const seedFloorKg = 4e23;
const ensembleSeeds = [
  "astral1-10d32-solar-analog-ensemble-01",
  "astral1-10d32-solar-analog-ensemble-02",
  "astral1-10d32-solar-analog-ensemble-03",
  "astral1-10d32-solar-analog-ensemble-04",
  "astral1-10d32-solar-analog-ensemble-05",
  "astral1-10d32-solar-analog-ensemble-06",
  "astral1-10d32-solar-analog-ensemble-07",
  "astral1-10d32-solar-analog-ensemble-08"
] as const;

afterEach(async () => {
  await new Promise<void>(resolve => setTimeout(resolve, 0));
});

describe("PSFE deterministic solar-analog seed ensemble", () => {
  const measurements: Record<string, unknown>[] = [];

  for (const seed of ensembleSeeds) {
    it(`measures solar analog candidate ${seed.slice(-2)}`, () => {
      let result: ReturnType<typeof runPlanetaryFormation>;
      try {
        result = runPlanetaryFormation({
          ...SOLAR_SYSTEM_FORMATION_PRESET,
          seed,
          modelVersion: "psfe-10d.32",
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
          minimumEmbryoSeedMassKg: seedFloorKg
        });
      } catch (error) {
        if (error instanceof RangeError &&
          /seed|embryo/i.test(error.message)) {
          const measurement = { seed, status: "no-embryo-seeds" };
          measurements.push(measurement);
          console.info("PSFE_10D32_SOLAR_ANALOG_CASE", JSON.stringify(measurement));
          expect(measurement.status).toBe("no-embryo-seeds");
          return;
        }
        throw error;
      }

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
        embryoAccretion: { mergerCount: number; mergedEmbryoIds: readonly string[] };
        gasCoupling: {
          capturedGasMassKg: number;
          globalDiskFlowBudgetKg: number;
          gasMassConservationErrorKg: number;
          initialDiskGasMassKg: number;
          bodies: readonly {
            id: string;
            coreMassKg: number;
            finalEnvelopeMassKg: number;
            capturedGasMassKg: number;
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

      const parameterPassCounts: Record<string, { passed: number; total: number }> = {};
      const parameterErrors = result.benchmark.metrics
        .filter(metric => ["planet-mass", "planet-radius", "semi-major-axis", "eccentricity", "inclination"]
          .includes(metric.parameter))
        .map(metric => {
          const group = parameterPassCounts[metric.parameter] ?? { passed: 0, total: 0 };
          group.total += 1;
          if (metric.passed) group.passed += 1;
          parameterPassCounts[metric.parameter] = group;
          return {
            referenceBody: metric.bodyId,
            actualBody: metric.actualBodyId ?? null,
            parameter: metric.parameter,
            referenceValue: metric.referenceValue,
            actualValue: metric.actualValue,
            normalizedError: Number.isFinite(metric.normalizedError)
              ? Number(metric.normalizedError?.toFixed(4))
              : null,
            passed: metric.passed
          };
        });

      const measurement = {
        seed,
        status: "formed",
        seedFloorEarth: seedFloorKg / EARTH_MASS_KG,
        unstableCells: stages.planetesimalFormation.streamingUnstableCellCount,
        seedCount: stages.embryoSeeding.seeds.length,
        seededSolidEarthMasses: stages.embryoSeeding.seededMassKg / EARTH_MASS_KG,
        seedDistribution: [...stages.embryoSeeding.seeds]
          .sort((a, b) => a.semiMajorAxisM - b.semiMajorAxisM)
          .map(body => ({
            massEarth: Number((body.massKg / EARTH_MASS_KG).toFixed(4)),
            axisAu: Number((body.semiMajorAxisM / AU_M).toFixed(4))
          })),
        finalPlanetCount: result.system.planets.length,
        majorPlanetCount: result.architecture.majorPlanetCount,
        terrestrialCount: result.architecture.terrestrialCount,
        giantCount: result.architecture.giantCount,
        earthLikeCandidateCount: result.architecture.earthLikeCandidates.length,
        earthLikeCandidates: result.architecture.earthLikeCandidates.map(candidate => ({
          massEarth: Number(candidate.massEarth.toFixed(4)),
          radiusEarth: Number(candidate.radiusEarth.toFixed(4)),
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
            coreEarth: Number((body.coreMassKg / EARTH_MASS_KG).toFixed(4)),
            envelopeEarth: Number((body.finalEnvelopeMassKg / EARTH_MASS_KG).toFixed(4)),
            capturedGasEarth: Number((body.capturedGasMassKg / EARTH_MASS_KG).toFixed(4)),
            finalAxisAu: Number((body.finalSemiMajorAxisM / AU_M).toFixed(4)),
            finalLocalGasFraction: Number(body.finalLocalGasFraction.toFixed(5))
          }))
        },
        mergers: {
          accretion: stages.embryoAccretion.mergerCount,
          nBody: stages.encounters
        },
        benchmark: {
          score: Number(result.benchmark.score.toFixed(3)),
          passed: result.benchmark.passed,
          exactEightPlanets: result.system.planets.length === 8,
          exactlyOneEarthLike: result.architecture.earthLikeCandidates.length === 1,
          missingPlanetIds: result.benchmark.missingPlanetIds,
          unexpectedPlanetCount: result.benchmark.unexpectedPlanetIds.length,
          parameterPassCounts,
          parameterErrors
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
      console.info("PSFE_10D32_SOLAR_ANALOG_CASE", JSON.stringify(measurement));

      expect(stages.embryoSeeding.seeds.length).toBeGreaterThan(0);
      expect(result.system.planets.length).toBeGreaterThan(0);
      expect(stages.embryoSeeding.selectedCellIndices).toHaveLength(stages.embryoSeeding.seeds.length);
      expect(new Set(stages.embryoSeeding.selectedCellIndices).size)
        .toBe(stages.embryoSeeding.selectedCellIndices.length);
      expect(measurement.gas.conservationRelativeError as number).toBeLessThan(1e-10);
      expect(stages.gasCoupling.capturedGasMassKg).toBeLessThanOrEqual(
        stages.gasCoupling.globalDiskFlowBudgetKg * (1 + 1e-12)
      );
      expect(Number.isFinite(result.benchmark.score)).toBe(true);
    }, 180_000);
  }

  it("records the complete deterministic solar-analog ensemble", () => {
    expect(measurements).toHaveLength(ensembleSeeds.length);
  });
});
