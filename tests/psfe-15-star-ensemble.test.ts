import { describe, expect, it } from "vitest";
import {
  createFormationDiskPreset,
  createFormationStarPreset,
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const SOLAR_MASS_KG = 1.98847e30;

type StarGroup = "G" | "K" | "M";
interface Candidate {
  group: StarGroup;
  seed: string;
  starMassSolar: number;
  diskMassFraction: number;
  gasFlowFraction: number;
}
const candidates: readonly Candidate[] = [
  ...[1, 2, 3, 4, 5].map(index => ({
    group: "G" as const,
    seed: `astral1-10d32-solar-analog-ensemble-${String(index).padStart(2, "0")}`,
    starMassSolar: 1, diskMassFraction: 0.02, gasFlowFraction: 0.25
  })),
  ...[1, 2, 3, 4, 5].map(index => ({
    group: "K" as const,
    seed: `astral1-10d39-k-star-ensemble-${String(index).padStart(2, "0")}`,
    starMassSolar: 0.7, diskMassFraction: 0.03, gasFlowFraction: 0.25
  })),
  ...[1, 2, 3, 4, 5].map(index => ({
    group: "M" as const,
    seed: `astral1-10d41-m-star-ensemble-${String(index).padStart(2, "0")}`,
    starMassSolar: 0.3, diskMassFraction: 0.06, gasFlowFraction: 0.10
  }))
];

function runCandidate(candidate: Candidate) {
  // Keep the known-good G-star baseline disk geometry and physics unchanged.
  const star = candidate.group === "G"
    ? SOLAR_SYSTEM_FORMATION_PRESET.star
    : createFormationStarPreset(candidate.starMassSolar, 1, `psfe-${candidate.group.toLowerCase()}-ensemble`);
  const disk = candidate.group === "G"
    ? { ...SOLAR_SYSTEM_FORMATION_PRESET.disk, diskMassKg: 0.02 * SOLAR_MASS_KG }
    : createFormationDiskPreset(star, {
        diskMassFraction: candidate.diskMassFraction,
        innerRadiusAu: 0.05, outerRadiusAu: 70, characteristicRadiusAu: 24,
        alphaViscosity: 1e-4, gasToDustRatio: 100, dustStokesNumber: 0.003,
        photoevaporationRateSolarMassPerYear: 1e-10
      });
  const result = runPlanetaryFormation({
    ...SOLAR_SYSTEM_FORMATION_PRESET,
    seed: candidate.seed,
    modelVersion: "psfe-10d.42-three-star-15-seed-ensemble",
    star, disk,
    scenario: {
      ...SOLAR_SYSTEM_FORMATION_PRESET.scenario,
      id: `${candidate.group.toLowerCase()}-dwarf-formation-to-main-sequence-endpoint`
    }
  }, {
    maximumPebbleTransportStokesNumber: 0.01,
    gasSupplyMode: "shared-throughput",
    globalFlowBudgetFraction: candidate.gasFlowFraction,
    runawayAccretionExponent: 0,
    maximumEncounterSubsteps: 100_000,
    minimumSeedSpacingMutualHillRadii: 8,
    minimumEmbryoSeedMassKg: 5e23,
    enableOrbitalMigration: true
  });
  const report = result.architecture;
  const planets = report.visualBodies.map(body => ({
    id: body.id, preset: body.class,
    massEarth: Number(body.massEarth.toFixed(4)),
    radiusEarth: Number(body.radiusEarth.toFixed(4)),
    semiMajorAxisAu: Number(body.semiMajorAxisAu.toFixed(5)),
    eccentricity: Number(body.eccentricity.toFixed(6)),
    inclinationDeg: Number((body.inclinationRad * 180 / Math.PI).toFixed(5))
  }));
  const planetCount = result.system.planets.length;
  const earthLikeCount = report.earthLikeVisualCandidates.length;
  const giantCount = report.giantCount;
  const presetCounts = report.visualTarget.giantPresetCounts;
  const diversityCount = Object.values(presetCounts).filter(count => count > 0).length;
  const checks = {
    countPass: planetCount >= 7 && planetCount <= 9,
    earthPass: earthLikeCount === 1,
    giantPass: giantCount >= 3 && giantCount <= 4,
    diversityPass: diversityCount >= 2
  };
  const passed = Object.values(checks).every(Boolean);
  const selectionScore =
    (checks.countPass ? 25 : Math.max(0, 25 - Math.abs(planetCount - 8) * 10)) +
    (checks.earthPass ? 30 : Math.max(0, 30 - Math.abs(earthLikeCount - 1) * 20)) +
    (checks.giantPass ? 25 : Math.max(0, 25 - Math.min(Math.abs(giantCount - 3), Math.abs(giantCount - 4)) * 12)) +
    Math.min(20, diversityCount * 7) +
    Math.round((report.solarAnalog?.visualSimilarityScore ?? 0) * 0.05);
  return {
    group: candidate.group, seed: candidate.seed,
    star: { spectralClass: star.name, massSolar: Number((star.massKg / SOLAR_MASS_KG).toFixed(3)),
      luminositySolar: Number((star.luminosityW / 3.828e26).toFixed(6)) },
    disk: { massFraction: candidate.diskMassFraction,
      diskMassSolar: Number((disk.diskMassKg / SOLAR_MASS_KG).toFixed(5)),
      gasFlowBudgetFraction: candidate.gasFlowFraction },
    planetCount, earthLikeCount, giantCount, giantPresetCounts: presetCounts,
    giantPresetDiversity: diversityCount, checks, passed, selectionScore,
    visualSimilarityScore: report.solarAnalog?.visualSimilarityScore ?? null,
    planets
  };
}

type Outcome = ReturnType<typeof runCandidate>;
const outcomes: Outcome[] = [];

describe("PSFE 10D.42 unified G/K/M stellar ensemble — 15 deterministic simulations", () => {
  for (const candidate of candidates) {
    it(`${candidate.group}-star seed ${candidate.seed.slice(-2)}`, () => {
      const outcome = runCandidate(candidate);
      outcomes.push(outcome);
      console.info("PSFE_10D42_15_STAR_ENSEMBLE_CASE", JSON.stringify(outcome));
      expect(outcome.planetCount).toBeGreaterThan(0);
      expect(outcome.planets).toHaveLength(outcome.planetCount);
      expect(outcome.planets.every(planet =>
        Number.isFinite(planet.massEarth) && planet.massEarth > 0 &&
        Number.isFinite(planet.radiusEarth) && planet.radiusEarth > 0 &&
        Number.isFinite(planet.semiMajorAxisAu) && planet.semiMajorAxisAu > 0 &&
        Number.isFinite(planet.eccentricity) && Number.isFinite(planet.inclinationDeg)
      )).toBe(true);
    }, 180_000);
  }
  it("prints one comparable 15-seed report and ranks the strongest candidates", () => {
    const groups = (["G", "K", "M"] as const).map(group => {
      const members = outcomes.filter(outcome => outcome.group === group);
      return {
        group, simulations: members.length,
        targetPasses: members.filter(outcome => outcome.passed).length,
        bestCandidates: [...members].sort((a, b) => b.selectionScore - a.selectionScore).slice(0, 3)
          .map(outcome => ({ seed: outcome.seed, score: outcome.selectionScore,
            passed: outcome.passed, planets: outcome.planetCount,
            earthLike: outcome.earthLikeCount, giants: outcome.giantCount,
            giantPresets: outcome.giantPresetCounts }))
      };
    });
    const ranked = [...outcomes].sort((a, b) => b.selectionScore - a.selectionScore)
      .map((outcome, index) => ({
        rank: index + 1, group: outcome.group, seed: outcome.seed,
        selectionScore: outcome.selectionScore, passed: outcome.passed,
        planetCount: outcome.planetCount, earthLikeCount: outcome.earthLikeCount,
        giantCount: outcome.giantCount, giantPresetCounts: outcome.giantPresetCounts
      }));
    console.info("PSFE_10D42_15_STAR_ENSEMBLE_SUMMARY", JSON.stringify({
      simulations: outcomes.length, requiredSimulations: 15,
      target: { planets: "7-9", earthLikeVisualWorlds: 1, giantPlanets: "3-4",
        distinctGiantPresets: "at least 2 of gas giant / ice giant / mini-Neptune",
        ensembleStability: "2-3 passing seeds out of 5 is a useful calibration signal" },
      groups, rankedCandidates: ranked,
      referenceSeed: "astral1-10d32-solar-analog-ensemble-03",
      referenceSeedRetained: outcomes.some(outcome =>
        outcome.seed === "astral1-10d32-solar-analog-ensemble-03")
    }));
    expect(outcomes).toHaveLength(15);
    expect(groups.every(group => group.simulations === 5)).toBe(true);
    expect(outcomes.some(outcome =>
      outcome.seed === "astral1-10d32-solar-analog-ensemble-03")).toBe(true);
  }, 10_000);
});
