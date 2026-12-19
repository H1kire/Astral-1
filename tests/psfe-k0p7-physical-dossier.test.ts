import { describe, expect, it } from "vitest";
import {
  createFormationStarPreset,
  createFormationDiskPreset,
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";
import { ASTRONOMICAL_UNIT } from "../src/formation/disk-model";
import type { CircumplanetarySatelliteSystemResult } from "../src/formation/circumplanetary-disk-formation";
import { resolveGravitationalEncounters } from "../src/formation/encounter-dynamics";

const EARTH_MASS_KG = 5.9722e24;
const EARTH_RADIUS_M = 6_371_000;
const YEAR_SECONDS = 365.25 * 24 * 60 * 60;

function hashSeed(seed: string): number {
  let hash = 2166136261;
  for (let index = 0; index < seed.length; index += 1) {
    hash ^= seed.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return hash >>> 0;
}

function phaseFor(seed: string, id: string): number {
  return hashSeed(seed + "|" + id) / 0x1_0000_0000 * 2 * Math.PI;
}

describe("PSFE selected K0.7 orange-dwarf physical dossier", () => {
  it("reports planetary structures, orbital history and captured satellite material for the selected star", () => {
    const star = createFormationStarPreset(0.7, 1, "psfe-k0p7-calibration");
    const disk = createFormationDiskPreset(star, {
      diskMassFraction: 0.03,
      innerRadiusAu: 0.05,
      outerRadiusAu: 70,
      characteristicRadiusAu: 24,
      alphaViscosity: 1e-4,
      gasToDustRatio: 100,
      dustStokesNumber: 0.003,
      photoevaporationRateSolarMassPerYear: 1e-10
    });
    const result = runPlanetaryFormation({
      ...SOLAR_SYSTEM_FORMATION_PRESET,
      seed: "astral1-10d39-k-star-ensemble-02",
      modelVersion: "psfe-k0p7-selected-star-v1",
      star,
      disk,
      scenario: {
        ...SOLAR_SYSTEM_FORMATION_PRESET.scenario,
        id: "k0p7-orange-dwarf-system-formation"
      }
    }, {
      maximumPebbleTransportStokesNumber: 0.01,
      gasSupplyMode: "shared-throughput",
      globalFlowBudgetFraction: 0.25,
      runawayAccretionExponent: 0,
      maximumEncounterSubsteps: 100_000,
      minimumSeedSpacingMutualHillRadii: 8,
      minimumEmbryoSeedMassKg: 5e23,
      enableOrbitalMigration: true
    });

    const stages = result.archive.payload.stageSnapshots;
    const post = stages.planetaryPostProcessing as {
      bodies: Array<{
        id: string;
        initialSolidMassKg: number;
        solidMassKg: number;
        finalMassKg: number;
        gasEnvelopeMassFraction: number;
        semiMajorAxisM: number;
        eccentricity: number;
        inclinationRad: number;
        physicalRadiusM: number;
        bulkDensityKgM3: number;
        solidComposition: {
          iron: number; silicates: number; waterIce: number; carbonaceous: number;
        };
        classification: {
          classification: string; confidence: string; rationale: readonly string[];
          caveats: readonly string[]; volatileSolidMassFraction: number;
        };
        interior: {
          centralPressurePa: number; centralTemperatureK: number;
          layers: readonly { kind: string; massKg: number; massFractionOfSolid: number; meanDensityKgM3: number }[];
          caveats: readonly string[];
        };
        atmosphere: {
          atmosphericMassKg: number; gasEnvelopeMassKg: number; secondaryAtmosphereMassKg: number;
          speciesMassKg: { hydrogenHeliumKg: number; waterVapourKg: number; carbonDioxideKg: number; nitrogenKg: number };
          equilibriumTemperatureK: number; surfacePressurePa: number; atmosphericScaleHeightM: number;
          gasCapturedKg: number; massEscapedKg: number; caveats: readonly string[];
        };
        thermal: {
          initialInteriorTemperatureK: number; finalInteriorTemperatureK: number;
          equilibriumTemperatureK: number; finalSurfaceHeatFluxWm2: number; caveats: readonly string[];
        };
        structure: {
          bodyId: string; bodyKind: string; geometry: string;
          totalMassKg: number; accountedMassKg: number; massConservationErrorKg: number;
          volumeM3: number | null; equivalentRadiusM: number | null;
          layers: readonly {
            id: string; massKg: number; phase: string;
            innerRadiusM: number | null; outerRadiusM: number | null; volumeM3: number | null;
            composition: readonly { materialId: string; massFraction: number }[];
          }[];
          caveats: readonly string[];
        };
        caveats: readonly string[];
      }>;
      totalSolidMassKg: number; totalFinalMassKg: number; totalGasCapturedKg: number;
      totalGasEscapedKg: number; massConservationErrorKg: number; caveats: readonly string[];
    };
    const diskInitial = stages.diskInitial as { waterSnowLineRadiusM?: number | null };
    const gasCoupling = stages.gasCoupling as {
      bodies?: Array<{ id: string; initialSemiMajorAxisM: number; finalSemiMajorAxisM: number; netMigrationM: number }>;
    };
    const gasMigrationById = new Map((gasCoupling.bodies ?? []).map(body => [body.id, body]));
    const finalById = new Map(result.system.planets.map(body => [body.id, body]));
    const snowLineM = diskInitial.waterSnowLineRadiusM ?? null;

    const planets = post.bodies.map((body, index) => {
      const final = finalById.get(body.id);
      const gasMigration = gasMigrationById.get(body.id);
      const finalOrbit = final?.orbital ?? null;
      return {
        index: index + 1,
        id: body.id,
        class: body.classification.classification,
        classificationConfidence: body.classification.confidence,
        classificationRationale: body.classification.rationale,
        massEarth: body.finalMassKg / EARTH_MASS_KG,
        solidMassEarth: body.solidMassKg / EARTH_MASS_KG,
        initialCoreMassEarth: body.initialSolidMassKg / EARTH_MASS_KG,
        radiusEarth: body.physicalRadiusM / EARTH_RADIUS_M,
        densityKgM3: body.bulkDensityKgM3,
        orbitHistory: {
          embryoStartingAu: gasMigration ? gasMigration.initialSemiMajorAxisM / ASTRONOMICAL_UNIT : null,
          afterGasCouplingAu: body.semiMajorAxisM / ASTRONOMICAL_UNIT,
          finalOsculatingAu: finalOrbit ? finalOrbit.semiMajorAxisM / ASTRONOMICAL_UNIT : null,
          finalEccentricity: finalOrbit?.eccentricity ?? null,
          finalInclinationDeg: finalOrbit ? finalOrbit.inclinationRad * 180 / Math.PI : null,
          gasCouplingMigrationAu: gasMigration ? gasMigration.netMigrationM / ASTRONOMICAL_UNIT : null
        },
        formationEnvironment: {
          compositionSamplingRadiusAu: body.semiMajorAxisM / ASTRONOMICAL_UNIT,
          waterSnowLineAu: snowLineM === null ? null : snowLineM / ASTRONOMICAL_UNIT,
          sampledInsideWaterSnowLine: snowLineM === null ? null : body.semiMajorAxisM < snowLineM,
          solidComposition: body.solidComposition
        },
        gasEnvelopeMassFraction: body.gasEnvelopeMassFraction,
        volatileSolidMassFraction: body.classification.volatileSolidMassFraction,
        interior: {
          centralPressurePa: body.interior.centralPressurePa,
          centralTemperatureK: body.interior.centralTemperatureK,
          layers: body.interior.layers,
          caveats: body.interior.caveats
        },
        atmosphere: {
          atmosphericMassKg: body.atmosphere.atmosphericMassKg,
          gasEnvelopeMassKg: body.atmosphere.gasEnvelopeMassKg,
          secondaryAtmosphereMassKg: body.atmosphere.secondaryAtmosphereMassKg,
          speciesMassKg: body.atmosphere.speciesMassKg,
          equilibriumTemperatureK: body.atmosphere.equilibriumTemperatureK,
          surfacePressurePa: body.atmosphere.surfacePressurePa,
          atmosphericScaleHeightM: body.atmosphere.atmosphericScaleHeightM,
          gasCapturedKg: body.atmosphere.gasCapturedKg,
          massEscapedKg: body.atmosphere.massEscapedKg,
          caveats: body.atmosphere.caveats
        },
        thermal: body.thermal,
        structure: body.structure,
        caveats: [...body.classification.caveats, ...body.caveats]
      };
    });

    const sortedPlanets = result.system.planets
      .slice().sort((a, b) => a.orbital.semiMajorAxisM - b.orbital.semiMajorAxisM);
    const stabilityPairs = sortedPlanets
      .slice(0, -1).map((inner, index) => {
        const outer = sortedPlanets[index + 1];
        const mutualHillM = 0.5 * (inner.orbital.semiMajorAxisM + outer.orbital.semiMajorAxisM) *
          Math.cbrt((inner.massKg + outer.massKg) / (3 * result.system.stellar.massKg));
        return {
          innerId: inner.id,
          outerId: outer.id,
          mutualHillSeparation: (outer.orbital.semiMajorAxisM - inner.orbital.semiMajorAxisM) / mutualHillM,
          radialOrbitOverlap: inner.orbital.apoapsisM >= outer.orbital.periapsisM,
          longTermStability: "NOT_ESTABLISHED_BY_SHORT_ENCOUNTER_INTEGRATION"
        };
      });

    // The global run's short N-body window is insufficient for distant planets.
    // Re-integrate only the outer pair for 5,000 years as a focused stability
    // diagnostic; this does not overwrite the eight-planet global solution.
    const outerPair = sortedPlanets.slice(-2);
    const outerPairNBody = resolveGravitationalEncounters(
      result.system.stellar.massKg,
      outerPair.map(body => {
        const physical = post.bodies.find(candidate => candidate.id === body.id);
        if (!physical) throw new RangeError(`Missing physical data for outer-pair body ${body.id}.`);
        return {
          id: body.id,
          massKg: body.massKg,
          semiMajorAxisM: body.orbital.semiMajorAxisM,
          eccentricity: body.orbital.eccentricity,
          inclinationRad: body.orbital.inclinationRad,
          physicalRadiusM: physical.physicalRadiusM,
          meanAnomalyRad: phaseFor(result.config.seed, body.id),
          ascendingNodeRad: phaseFor(result.config.seed, body.id + "-node"),
          argumentOfPeriapsisRad: phaseFor(result.config.seed, body.id + "-periapsis")
        };
      }),
      5_000 * YEAR_SECONDS,
      { maximumTimeStepSeconds: 1e9, maximumSubsteps: 100_000 }
    );
    const outerPairNBodyDiagnostic = {
      scope: "ISOLATED_OUTER_PAIR_PLUS_STAR; INNER_PLANETS_OMITTED",
      integrationYears: outerPairNBody.elapsedTimeSeconds / YEAR_SECONDS,
      substepCount: outerPairNBody.substepCount,
      closeEncounterCount: outerPairNBody.closeEncounterCount,
      collisionCount: outerPairNBody.collisionCount,
      mergerCount: outerPairNBody.mergerCount,
      ejectionCount: outerPairNBody.ejectionCount,
      events: outerPairNBody.events.map(event => ({
        ...event,
        elapsedTimeYears: event.elapsedTimeSeconds / YEAR_SECONDS
      })),
      remainingBodies: outerPairNBody.remainingBodies.map(body => ({
        id: body.id,
        semiMajorAxisAu: body.semiMajorAxisM === null ? null : body.semiMajorAxisM / ASTRONOMICAL_UNIT,
        eccentricity: body.eccentricity,
        inclinationDeg: body.inclinationRad * 180 / Math.PI,
        status: body.status
      })),
      ejectedBodies: outerPairNBody.ejectedBodies.map(body => ({
        id: body.id,
        semiMajorAxisAu: body.semiMajorAxisM === null ? null : body.semiMajorAxisM / ASTRONOMICAL_UNIT,
        eccentricity: body.eccentricity
      })),
      angularMomentumErrorKgM2PerSecond: outerPairNBody.angularMomentumErrorKgM2PerSecond
    };

    // Satellite counts now come from the live circumstellar disk snapshot,
    // not a synthetic Gaussian CPD or a hypothetical giant-impact sidecar.
    const satelliteSystems = stages.circumplanetarySatelliteSystems as CircumplanetarySatelliteSystemResult;

    const dossier = {
      seed: result.config.seed,
      modelVersion: result.config.modelVersion,
      stellar: {
        name: result.system.stellar.name,
        massKg: result.system.stellar.massKg,
        luminosityW: result.system.stellar.luminosityW,
        ageSeconds: result.system.stellar.ageSeconds
      },
      disk: {
        initialMassKg: result.config.disk.diskMassKg,
        innerRadiusAu: result.config.disk.innerRadiusM / ASTRONOMICAL_UNIT,
        outerRadiusAu: result.config.disk.outerRadiusM / ASTRONOMICAL_UNIT,
        characteristicRadiusAu: result.config.disk.characteristicRadiusM / ASTRONOMICAL_UNIT,
        alphaViscosity: result.config.disk.alphaViscosity,
        gasToDustRatio: result.config.disk.gasToDustRatio,
        waterSnowLineAu: snowLineM === null ? null : snowLineM / ASTRONOMICAL_UNIT
      },
      planetCount: result.system.planets.length,
      planets,
      stabilityPairs,
      outerPairNBodyDiagnostic,
      satelliteSystems,
      satelliteCapacityUpperBound: stages.satelliteSystemCapacity,
      satellitePopulationInterpretation: "satelliteSystems are reduced-order formation outputs derived from the live residual gas/solid disk and Hill-shear angular-momentum deposition; they are not long-term survivors because moon-moon dynamics, tides and billion-year stability remain unmodeled.",
      massBudget: {
        totalSolidMassKg: post.totalSolidMassKg,
        totalFinalMassKg: post.totalFinalMassKg,
        totalGasCapturedKg: post.totalGasCapturedKg,
        totalGasEscapedKg: post.totalGasEscapedKg,
        massConservationErrorKg: post.massConservationErrorKg,
        caveats: post.caveats
      },
      satelliteFormationStatus: satelliteSystems.status,
      systemDiagnostics: result.diagnostics,
      finalSystemDiagnostics: result.system.diagnostics,
      architecture: result.architecture
    };

    console.info("PSFE_K0P7_SELECTED_STAR_FULL_DOSSIER", JSON.stringify(dossier));

    expect(result.config.seed).toBe("astral1-10d39-k-star-ensemble-02");
    expect(result.system.stellar.name.startsWith("K")).toBe(true);
    expect(result.system.planets.length).toBeGreaterThan(0);
    expect(post.bodies).toHaveLength(result.system.planets.length);
    expect(post.bodies.every(body =>
      Number.isFinite(body.finalMassKg) &&
      Number.isFinite(body.physicalRadiusM) &&
      Number.isFinite(body.atmosphere.equilibriumTemperatureK) &&
      Number.isFinite(body.interior.centralPressurePa)
    )).toBe(true);
    // Absolute residuals scale with the total mass and floating-point ULP;
    // validate the normalized ledger error instead of a fixed kg threshold.
    expect(Math.abs(post.massConservationErrorKg)).toBeLessThan(
      1e-12 * Math.max(1, post.totalFinalMassKg)
    );
    expect(planets).toHaveLength(result.system.planets.length);
    expect(planets.every(planet =>
      planet.structure.bodyId === planet.id &&
      planet.structure.layers.length > 0 &&
      Math.abs(planet.structure.massConservationErrorKg) <=
        1e-9 * planet.structure.totalMassKg &&
      Math.abs(planet.structure.accountedMassKg - planet.structure.totalMassKg) <=
        1e-9 * planet.structure.totalMassKg
    )).toBe(true);
    expect(planets.every(planet =>
      finalById.get(planet.id)?.structure?.bodyId === planet.structure.bodyId
    )).toBe(true);
    expect(satelliteSystems.planets).toHaveLength(result.system.planets.length);
    expect(satelliteSystems.planets.every(system =>
      Number.isInteger(system.satelliteCount) && system.satelliteCount >= 0
    )).toBe(true);
    expect(satelliteSystems.satelliteCount).toBe(
      satelliteSystems.planets.reduce((sum, system) => sum + system.satelliteCount, 0)
    );
    expect(satelliteSystems.status).toBe("reduced-order-formation-not-long-term-survival");
    expect(satelliteSystems.totalCapturedSolidMassKg).toBeGreaterThan(0);
    expect(outerPairNBodyDiagnostic.integrationYears).toBeCloseTo(5_000, 6);
    expect(satelliteSystems.planets.every(system =>
      system.formation === null ||
      Math.abs(system.formation.massConservationErrorKg) <
        1e-8 * Math.max(1, system.formation.initialDiskSolidMassKg)
    )).toBe(true);
  }, 180_000);
});
