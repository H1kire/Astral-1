/**
 * PSFE — Stage 10C: composition, interior, atmosphere and thermal post-processing.
 * This module consumes formed solid embryos and a finite gas snapshot; it does
 * not create bodies or alter their orbital locations.
 */
import { ProtoplanetaryDisk } from "./disk-model";
import type { DiskEvolutionSnapshot } from "./disk-evolution";
import type { FormedEmbryo } from "./embryo-accretion";
import { allocateNebularGas, type GasReservoirAllocationSnapshot } from "./gas-reservoir-allocation";
import { modelPlanetaryInterior, type InteriorModelSnapshot } from "./interior-model";
import { evolvePlanetaryAtmosphere, type AtmosphereEvolutionSnapshot } from "./atmosphere-evolution";
import { MAXIMUM_ENVELOPE_TO_CORE_MASS_RATIO } from "./planetary-gas-coupling";
import { evolvePlanetaryThermalState, type PlanetaryThermalEvolutionSnapshot } from "./planetary-thermal-evolution";
import { classifyPlanet, type PlanetClassificationResult, type SolidCompositionFractions } from "./planet-classification";
import { createBodyMaterialInventory, type BodyMaterialInventory } from "./material-inventory";
import { buildCelestialBodyStructure, type CelestialBodyStructureSnapshot, type CelestialStructureLayerInput } from "./celestial-body-structure";

const YEAR_SECONDS = 365.25 * 24 * 60 * 60;
const EARTH_MASS_KG = 5.9722e24;
const STEFAN_BOLTZMANN = 5.670374419e-8;

export interface PlanetaryPostProcessingInput {
  disk: ProtoplanetaryDisk;
  gasSnapshot: DiskEvolutionSnapshot;
  embryos: readonly FormedEmbryo[];
  stellarMassKg: number;
  stellarLuminosityW: number;
  stellarAgeAtStartSeconds: number;
  endpointAgeSeconds: number;
  remainingDiskLifetimeSeconds: number;
  /** H/He envelopes already captured by Stage 10C-2 from the live disk. */
  preAccretedEnvelopeMassKgByBody?: ReadonlyMap<string, number>;
}

export interface PlanetaryPostProcessedBody {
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
  gasAvailableKg: number;
  nebularGasCapturedKg: number;
  gasAccretionRateLimitKgPerSecond: number;
  gapSupplyReductionFactor: number;
  solidComposition: SolidCompositionFractions;
  materialInventory: BodyMaterialInventory;
  structure: CelestialBodyStructureSnapshot;
  classification: PlanetClassificationResult;
  interior: InteriorModelSnapshot;
  atmosphere: AtmosphereEvolutionSnapshot;
  thermal: PlanetaryThermalEvolutionSnapshot;
  caveats: readonly string[];
}

export interface PlanetaryPostProcessingSnapshot {
  gasAllocation: GasReservoirAllocationSnapshot;
  bodies: readonly PlanetaryPostProcessedBody[];
  totalSolidMassKg: number;
  totalFinalMassKg: number;
  totalGasCapturedKg: number;
  totalGasEscapedKg: number;
  unallocatedNebularGasKg: number;
  massConservationErrorKg: number;
  caveats: readonly string[];
}

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${name} must be finite and positive.`);
  }
}

function equilibriumTemperatureK(luminosityW: number, semiMajorAxisM: number): number {
  return Math.pow(
    luminosityW * 0.7 /
      (16 * Math.PI * STEFAN_BOLTZMANN * semiMajorAxisM * semiMajorAxisM),
    0.25
  );
}

function diskGasSupplyAt(
  input: PlanetaryPostProcessingInput,
  body: FormedEmbryo,
  gasAvailableKg: number,
  diskGasLifetimeSeconds: number
): { rateLimitKgPerSecond: number; gapSupplyReductionFactor: number } {
  const edges = input.disk.summary.radialGrid;
  let cell = edges.length - 2;
  for (let index = 0; index < edges.length - 1; index += 1) {
    if (body.semiMajorAxisM >= edges[index] && body.semiMajorAxisM < edges[index + 1]) {
      cell = index;
      break;
    }
  }
  const radiusM = body.semiMajorAxisM;
  const temperatureK = input.gasSnapshot.temperatureK[cell];
  const gasSurfaceDensityKgM2 = input.gasSnapshot.gasSurfaceDensityKgM2[cell];
  const soundSpeedMPerSecond = Math.sqrt(
    1.380649e-23 * temperatureK / (2.34 * 1.67262192369e-27)
  );
  const omegaPerSecond = Math.sqrt(6.6743e-11 * input.stellarMassKg / radiusM ** 3);
  const scaleHeightM = soundSpeedMPerSecond / omegaPerSecond;
  const aspectRatio = scaleHeightM / radiusM;
  const viscosityM2PerSecond = input.disk.input.alphaViscosity *
    soundSpeedMPerSecond * scaleHeightM;
  const unperturbedViscousSupplyKgPerSecond =
    3 * Math.PI * viscosityM2PerSecond * gasSurfaceDensityKgM2;
  const massRatio = body.massKg / input.stellarMassKg;
  const gapParameter = massRatio ** 2 /
    (input.disk.input.alphaViscosity * Math.max(aspectRatio, 1e-6) ** 5);
  const gapSupplyReductionFactor = 1 / (1 + 0.04 * gapParameter);
  const localViscousSupplyKgPerSecond =
    unperturbedViscousSupplyKgPerSecond * gapSupplyReductionFactor;
  const finiteReservoirRateKgPerSecond = diskGasLifetimeSeconds > 0
    ? gasAvailableKg / diskGasLifetimeSeconds
    : 0;
  return Object.freeze({
    rateLimitKgPerSecond: Math.min(localViscousSupplyKgPerSecond, finiteReservoirRateKgPerSecond),
    gapSupplyReductionFactor
  });
}

function compositionAt(disk: ProtoplanetaryDisk, radiusM: number): SolidCompositionFractions {
  const solids = disk.stateAt(radiusM).composition.solids;
  const total = solids.iron + solids.silicates + solids.waterIce + solids.carbonaceous;
  return Object.freeze({
    iron: solids.iron / total,
    silicates: solids.silicates / total,
    waterIce: solids.waterIce / total,
    carbonaceous: solids.carbonaceous / total
  });
}

/**
 * First-order bulk-radius closure for an H/He-rich body.
 * The interior solver supplies the solid radius; envelope-rich radii use a
 * smooth mass-dependent density closure until a dedicated envelope EOS exists.
 */
function estimateBulkDensityKgM3(
  massKg: number,
  envelopeFraction: number,
  solidDensityKgM3: number
): number {
  if (envelopeFraction < 0.01) return solidDensityKgM3;
  const massEarth = massKg / EARTH_MASS_KG;
  if (massEarth >= 50 && envelopeFraction >= 0.1) {
    const density = 700 + 626 * Math.max(0, Math.min(1, (massEarth - 95) / (318 - 95)));
    return density;
  }
  if (massEarth >= 10 && envelopeFraction >= 0.05) return 1500;
  if (massEarth >= 2 && envelopeFraction >= 0.01) return 2200;
  return 2600;
}

/**
 * Converts resolved Stage 7A/7B outputs into the shared universal structure.
 * The gas envelope has no resolved EOS/radial profile yet, so any body with
 * atmosphere is marked unresolved geometrically rather than assigned fake shells.
 */
function buildPlanetStructure(
  bodyId: string,
  interior: InteriorModelSnapshot,
  atmosphere: AtmosphereEvolutionSnapshot,
  solidComposition: SolidCompositionFractions
): CelestialBodyStructureSnapshot {
  const layers: CelestialStructureLayerInput[] = interior.layers.map(layer => {
    const samples = interior.radialProfile.filter(sample => sample.layer === layer.kind);
    const meanTemperatureK = samples.length > 0
      ? samples.reduce((sum, sample) => sum + sample.temperatureK, 0) / samples.length
      : undefined;
    const meanPressurePa = samples.length > 0
      ? samples.reduce((sum, sample) => sum + sample.pressurePa, 0) / samples.length
      : undefined;
    let composition: { materialId: string; massFraction: number }[];
    if (layer.kind === "iron-core") {
      composition = [{ materialId: "iron", massFraction: 1 }];
    } else if (layer.kind === "silicate-mantle") {
      composition = [{ materialId: "silicates", massFraction: 1 }];
    } else {
      const volatileMassFraction = solidComposition.waterIce + solidComposition.carbonaceous;
      composition = [
        { materialId: "water-ice", massFraction: solidComposition.waterIce / volatileMassFraction },
        { materialId: "carbonaceous", massFraction: solidComposition.carbonaceous / volatileMassFraction }
      ];
    }
    return {
      id: layer.kind,
      massKg: layer.massKg,
      phase: layer.kind === "volatile-rich-layer" ? "mixed" as const : "solid" as const,
      bulkDensityKgM3: layer.meanDensityKgM3,
      ...(meanTemperatureK === undefined ? {} : { temperatureK: meanTemperatureK }),
      ...(meanPressurePa === undefined ? {} : { pressurePa: meanPressurePa }),
      composition
    };
  });
  const atmosphericMassKg = atmosphere.atmosphericMassKg;
  if (atmosphericMassKg > 0) {
    const species = atmosphere.speciesMassKg;
    layers.push({
      id: "atmosphere",
      massKg: atmosphericMassKg,
      phase: "gas",
      temperatureK: atmosphere.equilibriumTemperatureK,
      composition: [
        { materialId: "hydrogen-helium", massFraction: species.hydrogenHeliumKg / atmosphericMassKg },
        { materialId: "water-vapour", massFraction: species.waterVapourKg / atmosphericMassKg },
        { materialId: "carbon-dioxide", massFraction: species.carbonDioxideKg / atmosphericMassKg },
        { materialId: "nitrogen", massFraction: species.nitrogenKg / atmosphericMassKg }
      ]
    });
  }
  return buildCelestialBodyStructure({
    bodyId,
    bodyKind: "planet",
    geometry: atmosphericMassKg > 0 ? "unresolved" : "spherical",
    totalMassKg: atmosphere.finalPlanetMassKg,
    layers
  });
}

/**
 * Runs Stages 5 and 7 for each solid embryo using a shared finite gas budget.
 * Газові оболонки додаються до динамічної маси до міграції та N-body інтеграції.
 */
export function postProcessFormedEmbryos(
  input: PlanetaryPostProcessingInput
): PlanetaryPostProcessingSnapshot {
  positive(input.stellarMassKg, "stellarMassKg");
  positive(input.stellarLuminosityW, "stellarLuminosityW");
  positive(input.endpointAgeSeconds, "endpointAgeSeconds");
  positive(input.remainingDiskLifetimeSeconds, "remainingDiskLifetimeSeconds");
  if (input.endpointAgeSeconds <= input.stellarAgeAtStartSeconds) {
    throw new RangeError("endpointAgeSeconds must be later than stellarAgeAtStartSeconds.");
  }
  if (input.gasSnapshot.gasSurfaceDensityKgM2.length !== 128) {
    throw new RangeError("Gas snapshot must match the 128-cell disk grid.");
  }
  const evolutionDurationSeconds = input.endpointAgeSeconds - input.stellarAgeAtStartSeconds;
  const diskGasLifetimeSeconds = Math.min(
    input.remainingDiskLifetimeSeconds, evolutionDurationSeconds
  );
  const gasAllocation = allocateNebularGas({
    stellarMassKg: input.stellarMassKg,
    radialEdgesM: input.disk.summary.radialGrid,
    gasSurfaceDensityKgM2: input.gasSnapshot.gasSurfaceDensityKgM2,
    bodies: input.preAccretedEnvelopeMassKgByBody
      ? []
      : input.embryos.map(body => ({
        id: body.id,
        massKg: body.massKg,
        semiMajorAxisM: body.semiMajorAxisM
      }))
  });
  const gasByBody = new Map(gasAllocation.allocations.map(item =>
    [item.bodyId, item.availableGasMassKg]
  ));

  const bodies = input.embryos.map(body => {
    const solidComposition = compositionAt(input.disk, body.semiMajorAxisM);
    const equilibriumTemperature = equilibriumTemperatureK(
      input.stellarLuminosityW, body.semiMajorAxisM
    );
    const coreInterior = modelPlanetaryInterior({
      id: body.id,
      totalMassKg: body.massKg,
      gasEnvelopeMassFraction: 0,
      solidComposition,
      surfaceTemperatureK: equilibriumTemperature
    });
    const gasAvailableKg = input.preAccretedEnvelopeMassKgByBody ? 0 : (gasByBody.get(body.id) ?? 0);
    const preAccretedEnvelopeKg = input.preAccretedEnvelopeMassKgByBody?.get(body.id) ?? 0;
    const gasSupply = diskGasSupplyAt(input, body, gasAvailableKg, diskGasLifetimeSeconds);
    const volatileReservoirKg = body.massKg *
      (solidComposition.waterIce + solidComposition.carbonaceous);
    const atmosphere = evolvePlanetaryAtmosphere({
      id: body.id,
      solidMassKg: body.massKg,
      solidRadiusM: coreInterior.physicalRadiusM,
      semiMajorAxisM: body.semiMajorAxisM,
      stellarLuminosityW: input.stellarLuminosityW,
      stellarAgeAtStartSeconds: input.stellarAgeAtStartSeconds,
      evolutionDurationSeconds,
      initialAtmosphereMassKg: preAccretedEnvelopeKg,
      initialAtmosphereComposition: {
        hydrogenHelium: 1,
        waterVapour: 0,
        carbonDioxide: 0,
        nitrogen: 0
      },
      diskGasAvailableKg: gasAvailableKg,
      diskGasLifetimeSeconds,
      gasAccretionRateLimitKgPerSecond: gasSupply.rateLimitKgPerSecond,
      maximumEnvelopeToCoreMassRatio: MAXIMUM_ENVELOPE_TO_CORE_MASS_RATIO,
      solidVolatileReservoirKg: volatileReservoirKg,
      outgassingFraction: 0.02,
      outgassedVolatileComposition: {
        waterVapour: 0.7,
        carbonDioxide: 0.2,
        nitrogen: 0.1
      },
      xuvSaturatedLuminosityW: input.stellarLuminosityW * 1e-3,
      integrationSteps: 1024
    });
    const finalMassKg = atmosphere.finalPlanetMassKg;
    const materialReservoirs = [
      ...(atmosphere.solidMassKg > 0 ? [{
        id: "solid-interior",
        kind: "solid-interior" as const,
        massKg: atmosphere.solidMassKg,
        components: [
          { id: "iron", massKg: atmosphere.solidMassKg * solidComposition.iron, phase: "solid" as const },
          { id: "silicates", massKg: atmosphere.solidMassKg * solidComposition.silicates, phase: "solid" as const },
          { id: "water-ice", massKg: atmosphere.solidMassKg * solidComposition.waterIce, phase: "mixed" as const },
          { id: "carbonaceous", massKg: atmosphere.solidMassKg * solidComposition.carbonaceous, phase: "solid" as const }
        ]
      }] : []),
      ...(atmosphere.atmosphericMassKg > 0 ? [{
        id: "atmosphere",
        kind: "atmosphere" as const,
        massKg: atmosphere.atmosphericMassKg,
        components: [
          { id: "hydrogen-helium", massKg: atmosphere.speciesMassKg.hydrogenHeliumKg, phase: "gas" as const },
          { id: "water-vapour", massKg: atmosphere.speciesMassKg.waterVapourKg, phase: "gas" as const },
          { id: "carbon-dioxide", massKg: atmosphere.speciesMassKg.carbonDioxideKg, phase: "gas" as const },
          { id: "nitrogen", massKg: atmosphere.speciesMassKg.nitrogenKg, phase: "gas" as const }
        ]
      }] : [])
    ];
    const materialInventory = createBodyMaterialInventory({
      bodyId: body.id,
      totalMassKg: finalMassKg,
      reservoirs: materialReservoirs
    });
    const envelopeFraction = atmosphere.atmosphericMassKg / finalMassKg;
    const interior = modelPlanetaryInterior({
      id: body.id,
      totalMassKg: finalMassKg,
      gasEnvelopeMassFraction: envelopeFraction,
      solidComposition,
      surfaceTemperatureK: atmosphere.equilibriumTemperatureK
    });
    const structure = buildPlanetStructure(body.id, interior, atmosphere, solidComposition);
    const bulkDensityKgM3 = estimateBulkDensityKgM3(
      finalMassKg, envelopeFraction, interior.bulkDensityKgM3
    );
    const physicalRadiusM = Math.cbrt(
      3 * finalMassKg / (4 * Math.PI * bulkDensityKgM3)
    );
    const classification = classifyPlanet({
      id: body.id,
      massKg: finalMassKg,
      physicalRadiusM,
      semiMajorAxisM: body.semiMajorAxisM,
      equilibriumTemperatureK: atmosphere.equilibriumTemperatureK,
      gasEnvelopeMassFraction: envelopeFraction,
      solidComposition
    });
    const thermal = evolvePlanetaryThermalState({
      id: body.id,
      solidMassKg: atmosphere.solidMassKg,
      physicalRadiusM: interior.physicalRadiusM,
      initialInteriorTemperatureK: Math.max(1500, atmosphere.equilibriumTemperatureK + 100),
      equilibriumTemperatureK: atmosphere.equilibriumTemperatureK,
      initialRadiogenicPowerW: interior.solidMassKg * 1e-11,
      radiogenicHalfLifeSeconds: 2e9 * YEAR_SECONDS,
      thermalRelaxationTimeSeconds: 1e9 * YEAR_SECONDS,
      evolutionDurationSeconds
    });
    return Object.freeze({
      id: body.id,
      initialSolidMassKg: body.massKg,
      solidMassKg: atmosphere.solidMassKg,
      finalMassKg,
      gasEnvelopeMassFraction: envelopeFraction,
      semiMajorAxisM: body.semiMajorAxisM,
      eccentricity: body.eccentricity,
      inclinationRad: body.inclinationRad,
      physicalRadiusM,
      bulkDensityKgM3,
      gasAvailableKg,
      nebularGasCapturedKg: preAccretedEnvelopeKg + atmosphere.gasCapturedKg,
      gasAccretionRateLimitKgPerSecond: gasSupply.rateLimitKgPerSecond,
      gapSupplyReductionFactor: gasSupply.gapSupplyReductionFactor,
      solidComposition,
      materialInventory,
      structure,
      classification,
      interior,
      atmosphere,
      thermal,
      caveats: Object.freeze([
        "The solid composition is sampled from the disk condensation zones at the embryo's formation radius.",
        "Atmospheric capture uses the Stage 7B Kelvin–Helmholtz parameterization and an explicitly allocated finite gas reservoir.",
        "The envelope bulk radius uses a first-order mass-dependent density closure; a dedicated H/He hydrostatic equation-of-state solver is still required.",
        "The universal structure ledger is mass-closed; atmospheric bodies retain unresolved geometry until a gas-envelope equation of state is available."
      ])
    });
  });

  const totalSolidMassKg = bodies.reduce((sum, body) => sum + body.solidMassKg, 0);
  const totalFinalMassKg = bodies.reduce((sum, body) => sum + body.finalMassKg, 0);
  const totalGasCapturedKg = bodies.reduce((sum, body) => sum + body.nebularGasCapturedKg, 0);
  const totalGasEscapedKg = bodies.reduce((sum, body) => sum + body.atmosphere.massEscapedKg, 0);
  const massConservationErrorKg = bodies.reduce((sum, body) =>
    sum + body.atmosphere.massConservationErrorKg, 0);
  return Object.freeze({
    gasAllocation,
    bodies: Object.freeze(bodies),
    totalSolidMassKg,
    totalFinalMassKg,
    totalGasCapturedKg,
    totalGasEscapedKg,
    unallocatedNebularGasKg: gasAllocation.unallocatedGasMassKg,
    massConservationErrorKg,
    caveats: Object.freeze([
      "This post-processing couples the existing interior, atmosphere, thermal and classification modules; it is not a time-resolved simultaneous gas-hydrodynamic and N-body solver.",
      "Gas is allocated once across overlapping feeding zones, preventing duplicated nebular supply.",
      "Each body\u2019s capture is additionally capped by local 3πνΣ viscous supply, reduced with a Kanagawa-style gap parameter and capped by its finite allocated reservoir over the remaining disk lifetime. This local closure does not yet solve global gas-flow competition between planets.",
      "The H/He envelope radius is a first-order bulk-density closure, not a resolved hydrostatic envelope structure.",
      "Atmospheric evolution uses the prescribed XUV saturation/decay law and energy-limited escape approximation."
    ])
  });
}
