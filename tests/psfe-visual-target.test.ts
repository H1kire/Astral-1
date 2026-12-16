import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";
import { ASTRONOMICAL_UNIT, DISK_G } from "../src/formation/disk-model";
import { formSatellitesFromCircumplanetaryDisk } from "../src/formation/satellite-formation";
import { formSatelliteFromImpactDebris } from "../src/formation/impact-satellite-formation";
import { resolveGravitationalEncounters } from "../src/formation/encounter-dynamics";

const SOLAR_MASS_KG = 1.98847e30;
const EARTH_MASS_KG = 5.9722e24;
const EARTH_RADIUS_M = 6_371_000;
const YEAR_SECONDS = 365.25 * 24 * 60 * 60;
const G = DISK_G;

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

function buildCircumplanetaryDisk(
  id: string,
  parentMassKg: number,
  parentRadiusM: number,
  parentSemiMajorAxisM: number,
  stellarMassKg: number,
  iceFraction: number
) {
  const satelliteDensityKgM3 = iceFraction > 0.15 ? 1_500 : 2_500;
  const parentDensity = parentMassKg / ((4 / 3) * Math.PI * parentRadiusM ** 3);
  const roche = 2.44 * parentRadiusM * Math.cbrt(parentDensity / satelliteDensityKgM3);
  const hill = parentSemiMajorAxisM * Math.cbrt(parentMassKg / (3 * stellarMassKg));
  const stableOuter = 0.4 * hill;
  const inner = Math.max(1.15 * parentRadiusM, 0.75 * roche);
  const outer = 0.38 * hill;
  if (!(outer > Math.max(inner, roche * 1.02))) return null;

  const cells = 96;
  const radialEdgesM = Array.from({ length: cells + 1 }, (_, index) =>
    inner * Math.pow(outer / inner, index / cells)
  );
  const peaks = [0.18, 0.42, 0.66, 0.88];
  const sigma = 0.035;
  const rawWeights = Array.from({ length: cells }, (_, index) => {
    const fraction = (index + 0.5) / cells;
    return peaks.reduce((sum, peak) =>
      sum + Math.exp(-0.5 * ((fraction - peak) / sigma) ** 2), 0);
  });
  const weightTotal = rawWeights.reduce((sum, value) => sum + value, 0);
  const initialSolidDiskMassKg = 3e-4 * parentMassKg;
  const solidSurfaceDensityKgM2 = rawWeights.map((weight, index) => {
    const annulusArea = Math.PI *
      (radialEdgesM[index + 1] ** 2 - radialEdgesM[index] ** 2);
    return initialSolidDiskMassKg * weight / weightTotal / annulusArea;
  });
  return formSatellitesFromCircumplanetaryDisk({
    id,
    parentMassKg,
    parentRadiusM,
    parentSemiMajorAxisM,
    stellarMassKg,
    satelliteBulkDensityKgM3: satelliteDensityKgM3,
    radialEdgesM,
    solidSurfaceDensityKgM2,
    diskLifetimeSeconds: 1e6 * YEAR_SECONDS,
    evolutionDurationSeconds: 1e6 * YEAR_SECONDS,
    satelliteAccretionEfficiency: 0.35,
    minimumSatelliteMassKg: 1e16,
    mutualHillSpacingFactor: 5
  });
}

function buildImpactScenario(
  id: string,
  parentMassKg: number,
  parentRadiusM: number,
  parentSemiMajorAxisM: number,
  stellarMassKg: number
) {
  const satelliteDensityKgM3 = 3_000;
  const parentDensity = parentMassKg / ((4 / 3) * Math.PI * parentRadiusM ** 3);
  const roche = 2.44 * parentRadiusM * Math.cbrt(parentDensity / satelliteDensityKgM3);
  const hill = parentSemiMajorAxisM * Math.cbrt(parentMassKg / (3 * stellarMassKg));
  const targetOrbitM = Math.max(4 * parentRadiusM, 1.2 * roche);
  if (targetOrbitM >= 0.35 * hill) return null;
  return formSatelliteFromImpactDebris({
    id,
    parentMassKg,
    parentRadiusM,
    parentSemiMajorAxisM,
    stellarMassKg,
    satelliteBulkDensityKgM3: satelliteDensityKgM3,
    debrisMassKg: 0.03 * parentMassKg,
    boundDebrisFraction: 0.7,
    specificAngularMomentumM2PerSecond: Math.sqrt(G * parentMassKg * targetOrbitM),
    specificOrbitalEnergyJPerKg: -G * parentMassKg / (2 * targetOrbitM),
    satelliteAccretionEfficiency: 0.65
  });
}

describe("PSFE 10D.46 integrated reference-seed physical dossier", () => {
  it("runs the retained seed once and reports formation, migration, stability and conditional satellite systems", () => {
    const result = runPlanetaryFormation({
      ...SOLAR_SYSTEM_FORMATION_PRESET,
      seed: "astral1-10d32-solar-analog-ensemble-03",
      modelVersion: "psfe-10d.34",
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

    // Select the single rocky body closest to Earth in mass/radius for the
    // conditional impact-moon diagnostic. This deliberately does not imply
    // an Earth-like climate or a resolved giant-impact history.
    const earthLikeMoonCandidate = post.bodies
      .filter(body =>
        body.finalMassKg >= 0.5 * EARTH_MASS_KG &&
        body.finalMassKg <= 2 * EARTH_MASS_KG &&
        body.physicalRadiusM >= 0.7 * EARTH_RADIUS_M &&
        body.physicalRadiusM <= 1.5 * EARTH_RADIUS_M
      )
      .sort((a, b) => {
        const score = (massKg: number, radiusM: number) =>
          Math.abs(Math.log(massKg / EARTH_MASS_KG)) +
          Math.abs(Math.log(radiusM / EARTH_RADIUS_M));
        return score(a.finalMassKg, a.physicalRadiusM) -
          score(b.finalMassKg, b.physicalRadiusM);
      })[0];

    const satelliteSystems = post.bodies.map(body => {
      const final = finalById.get(body.id);
      const axisM = final?.orbital.semiMajorAxisM ?? body.semiMajorAxisM;
      const classification = body.classification.classification.toLowerCase();
      const giantLike = classification.includes("giant") || classification.includes("neptune");
      const isEarthLikeMoonCandidate = body.id === earthLikeMoonCandidate?.id;
      const isSuperEarthMoonCandidate = classification.includes("super-earth");
      if (giantLike) {
        const snapshot = buildCircumplanetaryDisk(
          body.id, body.finalMassKg, body.physicalRadiusM, axisM,
          result.system.stellar.massKg, body.solidComposition.waterIce
        );
        return {
          parentId: body.id,
          parentClass: body.classification.classification,
          parentMassEarth: body.finalMassKg / EARTH_MASS_KG,
          formationChannel: "PARAMETERIZED_CIRCUMPLANETARY_SOLID_DISK",
          moonCount: snapshot?.satellites.length ?? 0,
          moons: (snapshot?.satellites ?? []).map(moon => ({
            id: moon.id,
            massKg: moon.massKg,
            massEarth: moon.massKg / EARTH_MASS_KG,
            physicalRadiusM: moon.physicalRadiusM,
            radiusKm: moon.physicalRadiusM / 1000,
            diameterKm: 2 * moon.physicalRadiusM / 1000,
            bulkDensityKgM3: moon.massKg / ((4 / 3) * Math.PI * moon.physicalRadiusM ** 3),
            semiMajorAxisM: moon.semiMajorAxisM,
            orbitalDistanceKm: moon.semiMajorAxisM / 1000,
            orbitalPeriodSeconds: moon.orbitalPeriodSeconds,
            orbitalPeriodDays: moon.orbitalPeriodSeconds / 86400,
            sourceAnnulusIndex: moon.sourceAnnulusIndex,
            eccentricity: moon.eccentricity,
            inclinationDeg: moon.inclinationRad * 180 / Math.PI,
            origin: moon.origin,
            atmosphereAndInterior: "NOT_MODELED_FOR_MOONS"
          })),
          hillRadiusKm: snapshot ? snapshot.hillRadiusM / 1000 : null,
          stableOuterRadiusKm: snapshot ? snapshot.stableOuterRadiusM / 1000 : null,
          rocheLimitKm: snapshot ? snapshot.fluidRocheLimitM / 1000 : null,
          initialDiskSolidMassKg: snapshot?.initialDiskSolidMassKg ?? null,
          ringReservoirMassKg: snapshot?.ringReservoirMassKg ?? null,
          massConservationErrorKg: snapshot?.massConservationErrorKg ?? null,
          caveats: snapshot?.caveats ?? ["No stable circumplanetary satellite region in this parameterized setup."]
        };
      }
      if (isEarthLikeMoonCandidate || isSuperEarthMoonCandidate || classification.includes("earth-like") || classification.includes("terrestrial")) {
        const snapshot = buildImpactScenario(
          body.id, body.finalMassKg, body.physicalRadiusM, axisM, result.system.stellar.massKg
        );
        return {
          parentId: body.id,
          parentClass: body.classification.classification,
          parentMassEarth: body.finalMassKg / EARTH_MASS_KG,
          impactScenarioRole: isEarthLikeMoonCandidate ? "EARTH_MASS_RADIUS_ANALOG" : isSuperEarthMoonCandidate ? "SUPER_EARTH" : "TERRESTRIAL",
          formationChannel: "CONDITIONAL_GIANT_IMPACT_DEBRIS_SCENARIO",
          moonCount: snapshot?.satellite ? 1 : 0,
          moons: snapshot?.satellite ? [{
            id: snapshot.satellite.id,
            massKg: snapshot.satellite.massKg,
            massEarth: snapshot.satellite.massKg / EARTH_MASS_KG,
            physicalRadiusM: snapshot.satellite.physicalRadiusM,
            radiusKm: snapshot.satellite.physicalRadiusM / 1000,
            diameterKm: 2 * snapshot.satellite.physicalRadiusM / 1000,
            bulkDensityKgM3: snapshot.satellite.massKg / ((4 / 3) * Math.PI * snapshot.satellite.physicalRadiusM ** 3),
            semiMajorAxisM: snapshot.satellite.semiMajorAxisM,
            orbitalDistanceKm: snapshot.satellite.semiMajorAxisM / 1000,
            orbitalPeriodSeconds: snapshot.satellite.orbitalPeriodSeconds,
            orbitalPeriodDays: snapshot.satellite.orbitalPeriodSeconds / 86400,
            specificOrbitalAngularMomentumM2PerSecond: snapshot.satellite.specificOrbitalAngularMomentumM2PerSecond,
            origin: snapshot.satellite.origin,
            atmosphereAndInterior: "NOT_MODELED_FOR_MOONS"
          }] : [],
          debrisMassKg: snapshot?.initialDebrisMassKg ?? null,
          boundDebrisMassKg: snapshot?.boundDebrisMassKg ?? null,
          ringMassKg: snapshot?.ringMassKg ?? null,
          massConservationErrorKg: snapshot?.massConservationErrorKg ?? null,
          caveats: snapshot?.caveats ?? ["The impact orbit would exceed the adopted stable satellite region."]
        };
      }
      return {
        parentId: body.id,
        parentClass: body.classification.classification,
        parentMassEarth: body.finalMassKg / EARTH_MASS_KG,
        formationChannel: "NOT_ASSIGNED_IN_THIS_DIAGNOSTIC",
        moonCount: 0,
        moons: [],
        caveats: ["No resolved impact history or captured-satellite history is available for this body; zero here means not simulated, not proof of no moons."]
      };
    });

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
      satellitePopulationInterpretation: "satelliteSystems above remain a synthetic sidecar; satelliteCapacityUpperBound is a system-wide optimistic supply-and-orbit packing ceiling, not a prediction of formed or surviving moons.",
      massBudget: {
        totalSolidMassKg: post.totalSolidMassKg,
        totalFinalMassKg: post.totalFinalMassKg,
        totalGasCapturedKg: post.totalGasCapturedKg,
        totalGasEscapedKg: post.totalGasEscapedKg,
        massConservationErrorKg: post.massConservationErrorKg,
        caveats: post.caveats
      },
      satelliteAndRingStatus: "PARAMETERIZED_SATELLITE_SIDECAR; NOT_YET_COUPLED_TO_THE_GLOBAL_MASS_AND_ANGULAR_MOMENTUM_LEDGER",
      systemDiagnostics: result.diagnostics,
      finalSystemDiagnostics: result.system.diagnostics,
      benchmark: result.benchmark,
      architecture: result.architecture
    };

    console.info("PSFE_10D46_REFERENCE_SEED_FULL_DOSSIER", JSON.stringify(dossier));

    expect(result.config.seed).toBe("astral1-10d32-solar-analog-ensemble-03");
    expect(result.system.planets).toHaveLength(8);
    expect(post.bodies).toHaveLength(8);
    expect(post.bodies.every(body =>
      Number.isFinite(body.finalMassKg) &&
      Number.isFinite(body.physicalRadiusM) &&
      Number.isFinite(body.atmosphere.equilibriumTemperatureK) &&
      Number.isFinite(body.interior.centralPressurePa)
    )).toBe(true);
    expect(post.massConservationErrorKg).toBeLessThan(1e12);
    expect(satelliteSystems).toHaveLength(8);
    expect(satelliteSystems.every(system => Number.isInteger(system.moonCount) && system.moonCount >= 0)).toBe(true);
    expect(satelliteSystems.filter(system =>
      system.formationChannel === "CONDITIONAL_GIANT_IMPACT_DEBRIS_SCENARIO"
    )).toHaveLength(2);
    expect(satelliteSystems.some(system =>
      system.impactScenarioRole === "SUPER_EARTH" && system.moonCount === 1
    )).toBe(true);
    expect(outerPairNBodyDiagnostic.integrationYears).toBeCloseTo(5_000, 6);
    expect(satelliteSystems.every(system =>
      system.massConservationErrorKg == null ||
      Math.abs(system.massConservationErrorKg) < 1e-8 * Math.max(1, system.initialDiskSolidMassKg ?? system.debrisMassKg ?? 1)
    )).toBe(true);
  }, 180_000);
});
