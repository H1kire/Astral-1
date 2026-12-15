import { afterEach, describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const SOLAR_MASS_KG = 1.98847e30;
const AU_M = 149_597_870_700;

const thresholds = [4e23, 4.5e23, 5e23, 5.25e23, 5.5e23, 5.75e23, 6e23] as const;
const migrationModes = [
  { id: "migration-off", enableOrbitalMigration: false },
  { id: "migration-on", enableOrbitalMigration: true }
] as const;

afterEach(async () => {
  await new Promise<void>(resolve => setTimeout(resolve, 0));
});

describe("PSFE seed threshold × migration cross-calibration", () => {
  const measurements: Record<string, unknown>[] = [];

  for (const minimumSeedMassKg of thresholds) {
    for (const mode of migrationModes) {
      it(`measures ${minimumSeedMassKg} kg with ${mode.id}`, () => {
        const result = runPlanetaryFormation({
          ...SOLAR_SYSTEM_FORMATION_PRESET,
          seed: "astral1-10d32-solar-analog-ensemble-03",
          modelVersion: "psfe-10d.33",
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
          minimumEmbryoSeedMassKg: minimumSeedMassKg,
          enableOrbitalMigration: mode.enableOrbitalMigration
        });

        const stages = result.archive.payload.stageSnapshots as unknown as {
          embryoSeeding: {
            seeds: readonly { id: string; semiMajorAxisM: number; massKg: number }[];
            seededMassKg: number;
            selectedCellIndices: readonly number[];
          };
          embryoAccretion: { mergerCount: number; mergedEmbryoIds: readonly string[] };
          gasCoupling: {
            capturedGasMassKg: number;
            globalDiskFlowBudgetKg: number;
            gasMassConservationErrorKg: number;
            initialDiskGasMassKg: number;
            bodies: readonly {
              id: string;
              initialSemiMajorAxisM: number;
              finalSemiMajorAxisM: number;
              netMigrationM: number;
              coreMassKg: number;
              finalEnvelopeMassKg: number;
              finalMigrationRegime: string;
              finalMigrationTimescaleSeconds: number;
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
        for (const metric of result.benchmark.metrics) {
          if (!["planet-mass", "planet-radius", "semi-major-axis", "eccentricity", "inclination"]
            .includes(metric.parameter)) continue;
          const group = parameterPassCounts[metric.parameter] ?? { passed: 0, total: 0 };
          group.total += 1;
          if (metric.passed) group.passed += 1;
          parameterPassCounts[metric.parameter] = group;
        }

        const earthLikeCandidates = result.architecture.earthLikeCandidates.map(candidate => ({
          massEarth: Number(candidate.massEarth.toFixed(5)),
          radiusEarth: Number(candidate.radiusEarth.toFixed(5)),
          axisAu: Number(candidate.semiMajorAxisAu.toFixed(5)),
          temperatureK: Number(candidate.equilibriumTemperatureK.toFixed(2)),
          density: Number(candidate.bulkDensityKgM3.toFixed(1)),
          confidence: candidate.confidence
        }));

        const measurement = {
          minimumSeedMassKg,
          minimumSeedMassEarth: minimumSeedMassKg / EARTH_MASS_KG,
          migrationMode: mode.id,
          seedCount: stages.embryoSeeding.seeds.length,
          seedDistribution: [...stages.embryoSeeding.seeds]
            .sort((a, b) => a.semiMajorAxisM - b.semiMajorAxisM)
            .map(seed => ({
              massEarth: Number((seed.massKg / EARTH_MASS_KG).toFixed(5)),
              axisAu: Number((seed.semiMajorAxisM / AU_M).toFixed(5))
            })),
          seededSolidEarthMasses: stages.embryoSeeding.seededMassKg / EARTH_MASS_KG,
          finalPlanetCount: result.system.planets.length,
          majorPlanetCount: result.architecture.majorPlanetCount,
          terrestrialCount: result.architecture.terrestrialCount,
          giantCount: result.architecture.giantCount,
          earthLikeCandidateCount: earthLikeCandidates.length,
          earthLikeCandidates,
          gas: {
            capturedEarthMasses: stages.gasCoupling.capturedGasMassKg / EARTH_MASS_KG,
            flowBudgetEarthMasses: stages.gasCoupling.globalDiskFlowBudgetKg / EARTH_MASS_KG,
            conservationRelativeError: Math.abs(stages.gasCoupling.gasMassConservationErrorKg) /
              stages.gasCoupling.initialDiskGasMassKg,
            bodies: stages.gasCoupling.bodies.map(body => ({
              id: body.id,
              initialAxisAu: Number((body.initialSemiMajorAxisM / AU_M).toFixed(5)),
              finalAxisAu: Number((body.finalSemiMajorAxisM / AU_M).toFixed(5)),
              migrationAu: Number((body.netMigrationM / AU_M).toFixed(5)),
              coreEarth: Number((body.coreMassKg / EARTH_MASS_KG).toFixed(5)),
              envelopeEarth: Number((body.finalEnvelopeMassKg / EARTH_MASS_KG).toFixed(5)),
              migrationRegime: body.finalMigrationRegime,
              migrationTimescaleMyr: Number((body.finalMigrationTimescaleSeconds /
                (1e6 * 365.25 * 24 * 60 * 60)).toFixed(5)),
              localGasFraction: Number(body.finalLocalGasFraction.toFixed(5))
            }))
          },
          mergers: {
            embryoAccretion: stages.embryoAccretion.mergerCount,
            mergedEmbryoIds: stages.embryoAccretion.mergedEmbryoIds,
            nBody: stages.encounters
          },
          benchmark: {
            score: Number(result.benchmark.score.toFixed(4)),
            passed: result.benchmark.passed,
            exactEightPlanets: result.system.planets.length === 8,
            exactlyOneEarthLike: earthLikeCandidates.length === 1,
            missingPlanetIds: result.benchmark.missingPlanetIds,
            unexpectedPlanetCount: result.benchmark.unexpectedPlanetIds.length,
            parameterPassCounts
          },
          planets: result.system.planets.map(planet => ({
            massEarth: Number((planet.massKg / EARTH_MASS_KG).toFixed(5)),
            axisAu: Number((planet.orbital.semiMajorAxisM / AU_M).toFixed(5)),
            eccentricity: Number(planet.orbital.eccentricity.toFixed(7)),
            inclinationDeg: Number((planet.orbital.inclinationRad * 180 / Math.PI).toFixed(6)),
            radiusEarth: Number((planet.physicalRadiusM / 6_371_008.4).toFixed(5)),
            classification: result.architecture.visualBodies.find(body => body.id === planet.id)?.class ?? "unknown"
          }))
        };

        measurements.push(measurement);
        console.info("PSFE_10D33_MIGRATION_THRESHOLD_CASE", JSON.stringify(measurement));

        expect(stages.embryoSeeding.seeds.length).toBeGreaterThan(0);
        expect(result.system.planets.length).toBeGreaterThan(0);
        expect(stages.embryoSeeding.selectedCellIndices).toHaveLength(stages.embryoSeeding.seeds.length);
        expect(new Set(stages.embryoSeeding.selectedCellIndices).size)
          .toBe(stages.embryoSeeding.selectedCellIndices.length);
        expect(stages.gasCoupling.capturedGasMassKg).toBeLessThanOrEqual(
          stages.gasCoupling.globalDiskFlowBudgetKg * (1 + 1e-12)
        );
        expect(measurement.gas.conservationRelativeError as number).toBeLessThan(1e-10);
        expect(Number.isFinite(result.benchmark.score)).toBe(true);
        expect(result.system.planets.every(planet =>
          Number.isFinite(planet.massKg) && planet.massKg > 0 &&
          Number.isFinite(planet.orbital.semiMajorAxisM) &&
          Number.isFinite(planet.orbital.eccentricity) &&
          Number.isFinite(planet.orbital.inclinationRad)
        )).toBe(true);
      }, 180_000);
    }
  }

  it("records the complete migration × seed-threshold matrix", () => {
    expect(measurements).toHaveLength(thresholds.length * migrationModes.length);
  });
});
