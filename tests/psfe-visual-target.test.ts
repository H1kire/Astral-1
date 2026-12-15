import { describe, expect, it } from "vitest";
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "../src/formation/formation-engine";

const SOLAR_MASS_KG = 1.98847e30;
const EARTH_MASS_KG = 5.9722e24;
const AU_M = 149_597_870_700;

describe("PSFE 10D.43 exact reference-seed planetary dossier", () => {
  it("re-runs the retained reference seed and emits the complete available physical dossier", () => {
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

    const post = result.archive.payload.stageSnapshots.planetaryPostProcessing as {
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
          iron: number;
          silicates: number;
          waterIce: number;
          carbonaceous: number;
        };
        classification: {
          classification: string;
          confidence: string;
          rationale: readonly string[];
          caveats: readonly string[];
          volatileSolidMassFraction: number;
        };
        interior: {
          centralPressurePa: number;
          centralTemperatureK: number;
          layers: readonly {
            kind: string;
            massKg: number;
            massFractionOfSolid: number;
            meanDensityKgM3: number;
          }[];
          caveats: readonly string[];
        };
        atmosphere: {
          atmosphericMassKg: number;
          gasEnvelopeMassKg: number;
          secondaryAtmosphereMassKg: number;
          speciesMassKg: {
            hydrogenHeliumKg: number;
            waterVapourKg: number;
            carbonDioxideKg: number;
            nitrogenKg: number;
          };
          equilibriumTemperatureK: number;
          surfacePressurePa: number;
          atmosphericScaleHeightM: number;
          gasCapturedKg: number;
          massEscapedKg: number;
          caveats: readonly string[];
        };
        thermal: {
          initialInteriorTemperatureK: number;
          finalInteriorTemperatureK: number;
          equilibriumTemperatureK: number;
          finalSurfaceHeatFluxWm2: number;
          caveats: readonly string[];
        };
        caveats: readonly string[];
      }>;
      totalSolidMassKg: number;
      totalFinalMassKg: number;
      totalGasCapturedKg: number;
      totalGasEscapedKg: number;
      massConservationErrorKg: number;
      caveats: readonly string[];
    };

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
        innerRadiusAu: result.config.disk.innerRadiusM / AU_M,
        outerRadiusAu: result.config.disk.outerRadiusM / AU_M,
        characteristicRadiusAu: result.config.disk.characteristicRadiusM / AU_M,
        alphaViscosity: result.config.disk.alphaViscosity,
        gasToDustRatio: result.config.disk.gasToDustRatio
      },
      planetCount: result.system.planets.length,
      planets: post.bodies.map((body, index) => ({
        index: index + 1,
        id: body.id,
        class: body.classification.classification,
        classificationConfidence: body.classification.confidence,
        classificationRationale: body.classification.rationale,
        massEarth: body.finalMassKg / EARTH_MASS_KG,
        solidMassEarth: body.solidMassKg / EARTH_MASS_KG,
        initialCoreMassEarth: body.initialSolidMassKg / EARTH_MASS_KG,
        radiusEarth: body.physicalRadiusM / 6_371_000,
        densityKgM3: body.bulkDensityKgM3,
        orbit: {
          semiMajorAxisAu: body.semiMajorAxisM / AU_M,
          eccentricity: body.eccentricity,
          inclinationDeg: body.inclinationRad * 180 / Math.PI
        },
        compositionOfSolidFraction: body.solidComposition,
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
        caveats: [
          ...body.classification.caveats,
          ...body.caveats
        ]
      })),
      massBudget: {
        totalSolidMassKg: post.totalSolidMassKg,
        totalFinalMassKg: post.totalFinalMassKg,
        totalGasCapturedKg: post.totalGasCapturedKg,
        totalGasEscapedKg: post.totalGasEscapedKg,
        massConservationErrorKg: post.massConservationErrorKg,
        caveats: post.caveats
      },
      satelliteAndRingStatus: "NOT_SIMULATED_IN_GLOBAL_ORCHESTRATION",
      systemDiagnostics: result.diagnostics
    };

    console.info("PSFE_10D43_REFERENCE_SEED_FULL_DOSSIER", JSON.stringify(dossier));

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
    expect(result.diagnostics.some(item => item.includes("Stage 8 satellite systems, rings"))).toBe(true);
  }, 180_000);
});
