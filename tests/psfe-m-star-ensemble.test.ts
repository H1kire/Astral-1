import { describe, expect, it } from "vitest";
import {
  createFormationDiskPreset,
  createFormationStarPreset,
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const SOLAR_MASS_KG = 1.98847e30;
const candidateSeeds = [
  "astral1-10d41-m-star-ensemble-01",
  "astral1-10d41-m-star-ensemble-02",
  "astral1-10d41-m-star-ensemble-03",
  "astral1-10d41-m-star-ensemble-04",
  "astral1-10d41-m-star-ensemble-05"
] as const;

describe("PSFE 10D.41 M-type red-dwarf reduced gas-throughput ensemble", () => {
  const outcomes: Record<string, unknown>[] = [];
  const star = createFormationStarPreset(0.3, 1, "psfe-m0p3-calibration");
  const disk = createFormationDiskPreset(star, {
    diskMassFraction: 0.06,
    innerRadiusAu: 0.05,
    outerRadiusAu: 70,
    characteristicRadiusAu: 24,
    alphaViscosity: 1e-4,
    gasToDustRatio: 100,
    dustStokesNumber: 0.003,
    photoevaporationRateSolarMassPerYear: 1e-10
  });

  expect(star.name.startsWith("M")).toBe(true);
  expect(Math.abs(star.massKg / SOLAR_MASS_KG - 0.3)).toBeLessThan(1e-12);
  expect(Math.abs(disk.diskMassKg / SOLAR_MASS_KG - 0.018)).toBeLessThan(1e-12);

  for (const seed of candidateSeeds) {
    it(`measures reduced-gas M-star architecture for seed ${seed.slice(-2)}`, () => {
      const result = runPlanetaryFormation({
        ...SOLAR_SYSTEM_FORMATION_PRESET,
        seed,
        modelVersion: "psfe-10d.41-m-star-reduced-gas-throughput",
        star,
        disk,
        scenario: {
          ...SOLAR_SYSTEM_FORMATION_PRESET.scenario,
          id: "m-dwarf-reduced-gas-throughput-to-main-sequence-endpoint"
        }
      }, {
        maximumPebbleTransportStokesNumber: 0.01,
        gasSupplyMode: "shared-throughput",
        // A stricter share of the same physical inward gas flux tests whether
        // overgrown mini-Neptunes can retain compact rocky visual candidates.
        globalFlowBudgetFraction: 0.10,
        runawayAccretionExponent: 0,
        maximumEncounterSubsteps: 100_000,
        minimumSeedSpacingMutualHillRadii: 8,
        minimumEmbryoSeedMassKg: 5e23,
        enableOrbitalMigration: true
      });

      const report = result.architecture;
      const physicalById = new Map(result.system.planets.map(body => [body.id, body]));
      const outcome = {
        seed,
        star: {
          spectralClass: star.name,
          massSolar: Number((star.massKg / SOLAR_MASS_KG).toFixed(3)),
          luminositySolar: Number((star.luminosityW / 3.828e26).toFixed(5))
        },
        disk: {
          massFraction: 0.06,
          diskMassSolar: Number((disk.diskMassKg / SOLAR_MASS_KG).toFixed(4)),
          gasToDustRatio: 100,
          innerRadiusAu: 0.05,
          characteristicRadiusAu: 24,
          outerRadiusAu: 70
        },
        globalFlowBudgetFraction: 0.10,
        planetCount: result.system.planets.length,
        majorPlanetCount: report.majorPlanetCount,
        earthLikeVisualCount: report.earthLikeVisualCandidates.length,
        earthLikeVisualCandidates: report.earthLikeVisualCandidates,
        giantCount: report.giantCount,
        giantPresetCounts: report.visualTarget.giantPresetCounts,
        visualTargetPassed: report.visualTarget.passed,
        visualSimilarityScore: report.solarAnalog?.visualSimilarityScore ?? null,
        planets: report.visualBodies.map(body => {
          const physical = physicalById.get(body.id);
          return {
            class: body.class,
            massEarth: Number(body.massEarth.toFixed(3)),
            radiusEarth: Number(body.radiusEarth.toFixed(3)),
            axisAu: Number(body.semiMajorAxisAu.toFixed(3)),
            bulkDensityKgM3: physical ? Number(physical.bulkDensityKgM3.toFixed(0)) : null,
            gasEnvelopeMassFraction: physical
              ? Number((physical.classification?.gasEnvelopeMassFraction ?? 0).toFixed(5))
              : null
          };
        })
      };
      outcomes.push(outcome);
      console.info("PSFE_10D41_M_STAR_REDUCED_GAS_ENSEMBLE", JSON.stringify(outcome));

      expect(result.system.planets.length).toBeGreaterThan(0);
      expect(report.solarAnalog).toBeDefined();
      expect(result.system.planets.every(body =>
        Number.isFinite(body.massKg) && body.massKg > 0 &&
        Number.isFinite(body.orbital.semiMajorAxisM) &&
        body.orbital.semiMajorAxisM > 0 &&
        Number.isFinite(body.physicalRadiusM) && body.physicalRadiusM > 0
      )).toBe(true);
      expect(report.visualTarget.passed).toBe(
        result.system.planets.length === 8 &&
        report.earthLikeVisualCandidates.length === 1 &&
        report.giantCount === 4 &&
        Object.values(report.visualTarget.giantPresetCounts).every(n => n > 0)
      );
    }, 180_000);
  }

  it("reports the number of M-star seeds meeting the visual target under reduced gas throughput", () => {
    const passed = outcomes.filter(outcome => outcome.visualTargetPassed === true).length;
    console.info("PSFE_10D41_M_STAR_REDUCED_GAS_ENSEMBLE_SUMMARY", JSON.stringify({
      spectralClass: star.name,
      testedSeeds: outcomes.length,
      visualTargetPasses: passed,
      requiredPassesForCalibration: "2-3 of 5",
      globalFlowBudgetFraction: 0.10,
      passRate: outcomes.length === 0 ? 0 : passed / outcomes.length
    }));
    expect(outcomes).toHaveLength(candidateSeeds.length);
  });
});
