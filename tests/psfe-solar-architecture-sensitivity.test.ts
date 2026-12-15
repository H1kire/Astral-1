import { afterEach, describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const EARTH_MASS_KG = 5.9722e24;
const SOLAR_MASS_KG = 1.98847e30;
const AU_M = 149_597_870_700;

const cases = [
  { id: "baseline-2RH", outerRadiusAu: 100, spacing: 2 },
  { id: "baseline-3RH", outerRadiusAu: 100, spacing: 3 },
  { id: "baseline-4RH", outerRadiusAu: 100, spacing: 4 },
  { id: "baseline-8RH", outerRadiusAu: 100, spacing: 8 },
  { id: "truncated-40AU-4RH", outerRadiusAu: 40, spacing: 4 },
  { id: "truncated-60AU-4RH", outerRadiusAu: 60, spacing: 4 }
] as const;

function median(values: readonly number[]): number | null {
  if (values.length === 0) return null;
  const ordered = [...values].sort((a, b) => a - b);
  const middle = Math.floor(ordered.length / 2);
  return ordered.length % 2 === 0
    ? (ordered[middle - 1] + ordered[middle]) / 2
    : ordered[middle];
}

// Yield between long synchronous formation runs so Vitest can service CI updates.
afterEach(async () => {
  await new Promise<void>(resolve => setTimeout(resolve, 0));
});

describe("PSFE solar architecture calibration diagnostics", () => {
  const measurements: Record<string, unknown>[] = [];

  for (const scenario of cases) {
    it(`measures ${scenario.id} (outer disk ${scenario.outerRadiusAu} AU, ${scenario.spacing} mutual Hill radii)`, () => {
      const config = {
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed: "astral1-10d30-solar-architecture-sweep",
        modelVersion: "psfe-10d.30",
        disk: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.disk,
          diskMassKg: 0.02 * SOLAR_MASS_KG,
          outerRadiusM: scenario.outerRadiusAu * AU_M
        }
      };
      const result = runPlanetaryFormation(config, {
        maximumPebbleTransportStokesNumber: 0.01,
        gasSupplyMode: "shared-throughput",
        globalFlowBudgetFraction: 1,
        runawayAccretionExponent: 0,
        maximumEncounterSubsteps: 100_000,
        minimumSeedSpacingMutualHillRadii: scenario.spacing
      });

      const stages = result.archive.payload.stageSnapshots as unknown as {
        embryoSeeding: {
          seeds: readonly { id: string; semiMajorAxisM: number; massKg: number }[];
          seededMassKg: number;
        };
        embryoAccretion: { mergerCount: number; mergedEmbryoIds: readonly string[] };
        encounters: {
          collisionCount: number;
          mergerCount: number;
          ejectionCount: number;
          closeEncounterCount: number;
          substepCount: number;
        };
      };
      const seeds = [...stages.embryoSeeding.seeds]
        .sort((a, b) => a.semiMajorAxisM - b.semiMajorAxisM);
      const hillSpacings: number[] = [];
      for (let index = 1; index < seeds.length; index += 1) {
        const inner = seeds[index - 1];
        const outer = seeds[index];
        const mutualHill = 0.5 * (inner.semiMajorAxisM + outer.semiMajorAxisM) *
          Math.cbrt((inner.massKg + outer.massKg) / (3 * SOLAR_MASS_KG));
        hillSpacings.push((outer.semiMajorAxisM - inner.semiMajorAxisM) / mutualHill);
      }

      const parameterErrors = result.benchmark.metrics
        .filter(metric => metric.parameter === "planet-mass" ||
          metric.parameter === "planet-radius" ||
          metric.parameter === "semi-major-axis" ||
          metric.parameter === "eccentricity" ||
          metric.parameter === "inclination")
        .map(metric => ({
          referenceBody: metric.bodyId,
          actualBody: metric.actualBodyId ?? null,
          parameter: metric.parameter,
          referenceValue: metric.referenceValue,
          actualValue: metric.actualValue,
          normalizedError: Number.isFinite(metric.normalizedError)
            ? Number(metric.normalizedError?.toFixed(4))
            : null,
          passed: metric.passed
        }));

      const measurement = {
        case: scenario.id,
        outerRadiusAu: scenario.outerRadiusAu,
        spacingMutualHillRadii: scenario.spacing,
        seedCount: seeds.length,
        seededSolidEarthMasses: stages.embryoSeeding.seededMassKg / EARTH_MASS_KG,
        seedPairwiseHillSpacing: {
          minimum: hillSpacings.length ? Math.min(...hillSpacings) : null,
          median: median(hillSpacings),
          maximum: hillSpacings.length ? Math.max(...hillSpacings) : null
        },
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
        accretionMergers: stages.embryoAccretion.mergerCount,
        nBody: stages.encounters,
        benchmark: {
          score: Number(result.benchmark.score.toFixed(3)),
          passed: result.benchmark.passed,
          missingPlanetIds: result.benchmark.missingPlanetIds,
          unexpectedPlanetIds: result.benchmark.unexpectedPlanetIds,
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
      console.info("PSFE_10D30_SOLAR_ARCHITECTURE_CASE", JSON.stringify(measurement));

      expect(seeds.length).toBeGreaterThan(0);
      expect(result.system.planets.length).toBeGreaterThan(0);
      expect(result.system.planets.every(planet =>
        Number.isFinite(planet.massKg) && planet.massKg > 0 &&
        Number.isFinite(planet.orbital.semiMajorAxisM) &&
        Number.isFinite(planet.orbital.eccentricity) &&
        Number.isFinite(planet.orbital.inclinationRad)
      )).toBe(true);
      expect(Number.isFinite(result.benchmark.score)).toBe(true);
    }, 180_000);
  }

  it("records the complete solar architecture sensitivity matrix", () => {
    expect(measurements).toHaveLength(cases.length);
  });
});
