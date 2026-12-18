/**
 * PSFE — Stage 10B: deterministic end-to-end formation orchestrator.
 * Усі розрахунки виконуються поза рендерером; одиниці SI.
 */
import { ProtoplanetaryDisk, ASTRONOMICAL_UNIT, DISK_G } from "./disk-model";
import { PolarProtoplanetaryHydro } from "./polar-hydrodynamics";
import {
  advanceHydrodynamicsWithPython,
  PSFE_PYTHON_DEFAULT_ENDPOINT,
  type PythonHydroResult
} from "./python-hydrodynamics-client";
import {
  ProtoplanetaryDiskEvolution,
  type PressureBump
} from "./disk-evolution";
import { evolveDustGrowth } from "./dust-growth";
import { formPlanetesimals } from "./planetesimal-formation";
import { seedEmbryosFromPlanetesimals } from "./embryo-seeding";
import { accreteEmbryos } from "./embryo-accretion";
import { evolveOrbitalMigration } from "./migration-engine";
import { resolveGravitationalEncounters } from "./encounter-dynamics";
import { evolveStarToEndpoint } from "./stellar-evolution";
import { finalizePlanetarySystem, type FinalizedPlanetarySystem } from "./system-finalization";
import { createFormationArchive, type FormationArchive } from "./formation-archive";
import { postProcessFormedEmbryos } from "./planetary-postprocessing";
import { evolveDiskPlanetGasCoupling, MAXIMUM_ENVELOPE_TO_CORE_MASS_RATIO } from "./planetary-gas-coupling";
import { evaluateFormationArchitecture, type FormationArchitectureReport } from "./system-architecture";
import { estimateSatelliteSystemCapacity } from "./satellite-system-capacity";
import { formCircumplanetarySatelliteSystems } from "./circumplanetary-disk-formation";
import {
  runPlanetaryInteractionPipeline,
  type PlanetaryInteractionInputs,
  type PlanetaryInteractionPipelineResult
} from "./planetary-interaction-pipeline";

const YEAR_SECONDS = 365.25 * 24 * 60 * 60;
const SOLAR_MASS_KG = 1.98847e30;
const SOLAR_RADIUS_M = 695_700_000;
const SOLAR_LUMINOSITY_W = 3.828e26;

export interface FormationStarPreset {
  id: string;
  name: string;
  massKg: number;
  radiusM: number;
  luminosityW: number;
  metallicitySolar: number;
}
export interface FormationDiskPreset {
  id: string;
  diskMassKg: number;
  innerRadiusM: number;
  outerRadiusM: number;
  characteristicRadiusM: number;
  metallicityDex: number;
  alphaViscosity: number;
  gasToDustRatio: number;
  dustStokesNumber?: number;
  photoevaporationRateKgPerSecond: number;
  pressureBumps: readonly { radiusM: number; widthM: number; amplitude: number }[];
}
export interface FormationScenarioPreset {
  id: string;
  diskLifetimeSeconds: number;
  solidGrowthDurationSeconds: number;
  embryoAccretionDurationSeconds: number;
  endpointAgeSeconds: number;
  encounterIntegrationSeconds: number;
  maximumEmbryos: number;
}
export interface FormationEngineConfig {
  seed: string;
  modelVersion: string;
  star: FormationStarPreset;
  disk: FormationDiskPreset;
  scenario: FormationScenarioPreset;
}
export interface FormationDiskPresetFactoryOptions {
  /** Initial disk-to-star mass ratio; explicitly supplied rather than guessed. */
  diskMassFraction: number;
  innerRadiusAu: number;
  outerRadiusAu: number;
  characteristicRadiusAu: number;
  alphaViscosity?: number;
  gasToDustRatio?: number;
  dustStokesNumber?: number;
  /** Photoevaporation rate expressed in solar masses per year. */
  photoevaporationRateSolarMassPerYear?: number;
  pressureBumps?: readonly { radiusM: number; widthM: number; amplitude: number }[];
}

/**
 * Creates internally consistent main-sequence stellar properties using the
 * same mass/metallicity relations as the stellar endpoint model.
 * This supports a broad 0.08–150 solar-mass input range; it is a population
 * approximation, not a replacement for tabulated stellar tracks.
 */
/** Stage 10D-27: shared stellar relations keep disk forcing and endpoint evolution consistent. */
export function createFormationStarPreset(
  massSolar: number,
  metallicitySolar = 1,
  id = "generated-star"
): FormationStarPreset {
  if (!id.trim()) throw new RangeError("Star preset ID must not be empty.");
  if (!Number.isFinite(massSolar) || massSolar < 0.08 || massSolar > 150) {
    throw new RangeError("massSolar must be in the stellar model range [0.08, 150].");
  }
  const initial = evolveStarToEndpoint({
    id,
    initialMassKg: massSolar * SOLAR_MASS_KG,
    initialAgeSeconds: 0,
    endpointAgeSeconds: 1,
    metallicitySolar
  });
  const temperature = initial.initialEffectiveTemperatureK;
  const spectralClass = temperature >= 30_000 ? "O"
    : temperature >= 10_000 ? "B"
      : temperature >= 7_500 ? "A"
        : temperature >= 6_000 ? "F"
          : temperature >= 5_200 ? "G"
            : temperature >= 3_700 ? "K" : "M";
  return Object.freeze({
    id,
    name: `${spectralClass}-type main-sequence star`,
    massKg: massSolar * SOLAR_MASS_KG,
    radiusM: initial.initialRadiusM,
    luminosityW: initial.initialLuminosityW,
    metallicitySolar
  });
}

/**
 * Builds a disk preset whose mass and metallicity are tied to the selected star.
 * Radial geometry and disk mass fraction are explicit scenario inputs.
 */
export function createFormationDiskPreset(
  star: FormationStarPreset,
  options: FormationDiskPresetFactoryOptions
): FormationDiskPreset {
  if (!Number.isFinite(star.massKg) || star.massKg <= 0 ||
      !Number.isFinite(star.metallicitySolar) || star.metallicitySolar <= 0) {
    throw new RangeError("Star mass and metallicity must be finite and positive.");
  }
  if (!Number.isFinite(options.diskMassFraction) ||
      options.diskMassFraction < 0.001 || options.diskMassFraction > 0.2) {
    throw new RangeError("diskMassFraction must be between 0.001 and 0.2.");
  }
  const innerRadiusM = options.innerRadiusAu * ASTRONOMICAL_UNIT;
  const outerRadiusM = options.outerRadiusAu * ASTRONOMICAL_UNIT;
  const characteristicRadiusM = options.characteristicRadiusAu * ASTRONOMICAL_UNIT;
  if (![innerRadiusM, outerRadiusM, characteristicRadiusM].every(Number.isFinite) ||
      innerRadiusM <= 0 || outerRadiusM <= innerRadiusM ||
      characteristicRadiusM < innerRadiusM || characteristicRadiusM > outerRadiusM) {
    throw new RangeError("Disk AU radii must satisfy 0 < inner <= characteristic <= outer.");
  }
  const alphaViscosity = options.alphaViscosity ?? 1e-4;
  const gasToDustRatio = options.gasToDustRatio ?? 100;
  const photoevaporationRateSolarMassPerYear =
    options.photoevaporationRateSolarMassPerYear ?? 1e-10;
  if (!Number.isFinite(alphaViscosity) || alphaViscosity <= 0 || alphaViscosity > 1 ||
      !Number.isFinite(gasToDustRatio) || gasToDustRatio <= 0 ||
      !Number.isFinite(photoevaporationRateSolarMassPerYear) ||
      photoevaporationRateSolarMassPerYear < 0) {
    throw new RangeError("Disk viscosity, gas-to-dust ratio and photoevaporation rate are invalid.");
  }
  if (options.dustStokesNumber !== undefined &&
      (!Number.isFinite(options.dustStokesNumber) ||
       options.dustStokesNumber <= 0 || options.dustStokesNumber > 1)) {
    throw new RangeError("dustStokesNumber must be in (0, 1].");
  }
  const pressureBumps = options.pressureBumps ?? [];
  pressureBumps.forEach((bump, index) => {
    if (!Number.isFinite(bump.radiusM) || bump.radiusM < innerRadiusM ||
        bump.radiusM > outerRadiusM || !Number.isFinite(bump.widthM) ||
        bump.widthM <= 0 || !Number.isFinite(bump.amplitude) ||
        bump.amplitude < 0 || bump.amplitude > 1) {
      throw new RangeError(`pressureBumps[${index}] is outside the disk or has invalid shape.`);
    }
  });
  return Object.freeze({
    id: `${star.id}-protoplanetary-disk`,
    diskMassKg: star.massKg * options.diskMassFraction,
    innerRadiusM,
    outerRadiusM,
    characteristicRadiusM,
    metallicityDex: Math.log10(star.metallicitySolar),
    alphaViscosity,
    gasToDustRatio,
    ...(options.dustStokesNumber === undefined ? {} : { dustStokesNumber: options.dustStokesNumber }),
    photoevaporationRateKgPerSecond:
      photoevaporationRateSolarMassPerYear * SOLAR_MASS_KG / YEAR_SECONDS,
    pressureBumps: Object.freeze([...pressureBumps])
  });
}

/** Stage 10D.28: expose embryo-population policy for controlled sensitivity benchmarks. */
export interface FormationEngineOptions {
  maximumDiskSubsteps?: number;
  maximumMigrationSubsteps?: number;
  maximumEncounterSubsteps?: number;
  maximumPebbleTransportStokesNumber?: number;
  globalFlowBudgetFraction?: number;
  gasSupplyMode?: "local-annulus" | "shared-throughput";
  runawayAccretionExponent?: number;
  enableOrbitalMigration?: boolean;
  migrationTrapStrengthScale?: number;
  minimumSeedSpacingMutualHillRadii?: number;
  minimumEmbryoSeedMassKg?: number;
  /** Select radial SI peaks or every unstable annulus for population sensitivity studies. */
  embryoCandidateMode?: "local-maxima" | "all-unstable-cells";
  /** Explicit event records from collision/encounter solvers; no events are fabricated by default. */
  planetaryInteractions?: PlanetaryInteractionInputs;
  hydrodynamics?: { azimuthalCells?: number; innerEdgeOrbits?: number; cfl?: number };
}
export interface FormationEngineHistory extends Record<string, unknown> {
  diskInitial: Readonly<Record<string, unknown>>;
  hydrodynamics: Readonly<Record<string, unknown>>;
  diskEvolution: Readonly<Record<string, unknown>>;
  diskDispersal: Readonly<Record<string, unknown>>;
  dustGrowth: Readonly<Record<string, unknown>>;
  planetesimalFormation: Readonly<Record<string, unknown>>;
  embryoSeeding: Readonly<Record<string, unknown>>;
  embryoAccretion: Readonly<Record<string, unknown>>;
  pebbleAccretion: Readonly<Record<string, unknown>>;
  migration: Readonly<Record<string, unknown>>;
  encounters: Readonly<Record<string, unknown>>;
  stellarEvolution: Readonly<Record<string, unknown>>;
  planetaryPostProcessing: Readonly<Record<string, unknown>>;
  gasCoupling: Readonly<Record<string, unknown>>;
  /** Optimistic system-wide satellite capacity; not a formed-moon prediction. */
  satelliteSystemCapacity: ReturnType<typeof estimateSatelliteSystemCapacity>;
  /** Reduced-order satellites formed from the live circumstellar disk reservoir. */
  circumplanetarySatelliteSystems: ReturnType<typeof formCircumplanetarySatelliteSystems>;
  /** Results from explicit collision, capture and circumplanetary-disk event inputs. */
  planetaryInteractions: PlanetaryInteractionPipelineResult;
}
export interface FormationEngineResult {
  config: FormationEngineConfig;
  system: FinalizedPlanetarySystem;
  archive: FormationArchive<FormationEngineHistory>;
  diagnostics: readonly string[];
  architecture: FormationArchitectureReport;
}

/** Початкові умови для контрольного сценарію Сонячної системи, а не готові планети. */
export const SOLAR_SYSTEM_FORMATION_PRESET: FormationEngineConfig = Object.freeze({
  seed: "astral1-solar-calibration-v1",
  modelVersion: "psfe-10d.27",
  star: Object.freeze({
    id: "solar-g2v",
    name: "Sun-like G2V",
    massKg: SOLAR_MASS_KG,
    radiusM: SOLAR_RADIUS_M,
    luminosityW: SOLAR_LUMINOSITY_W,
    metallicitySolar: 1
  }),
  disk: Object.freeze({
    id: "solar-nebula-reference",
    diskMassKg: 0.05 * SOLAR_MASS_KG,
    innerRadiusM: 0.1 * ASTRONOMICAL_UNIT,
    outerRadiusM: 100 * ASTRONOMICAL_UNIT,
    characteristicRadiusM: 35 * ASTRONOMICAL_UNIT,
    metallicityDex: 0,
    alphaViscosity: 1e-4,
    gasToDustRatio: 100,
    dustStokesNumber: 0.003,
    photoevaporationRateKgPerSecond: 1e-10 * SOLAR_MASS_KG / YEAR_SECONDS,
    // No Solar-System-aligned traps are pre-seeded; any trap must come from disk physics or explicit scenario input.
    pressureBumps: Object.freeze([])
  }),
  scenario: Object.freeze({
    id: "solar-system-formation-4p567gyr",
    diskLifetimeSeconds: 2e6 * YEAR_SECONDS,
    solidGrowthDurationSeconds: 5e5 * YEAR_SECONDS,
    embryoAccretionDurationSeconds: 2.5e6 * YEAR_SECONDS,
    endpointAgeSeconds: 4.567e9 * YEAR_SECONDS,
    // Прямий N-body етап обмежений; це не інтеграція на весь вік системи.
    encounterIntegrationSeconds: 1e8,
    maximumEmbryos: 48
  })
});

function hashSeed(seed: string): number {
  let hash = 2166136261;
  for (let index = 0; index < seed.length; index += 1) {
    hash ^= seed.charCodeAt(index);
    hash = Math.imul(hash, 16777619);
  }
  return hash >>> 0;
}
function phaseFor(seed: string, id: string): number {
  const hash = hashSeed(seed + "|" + id);
  return hash / 0x1_0000_0000 * 2 * Math.PI;
}

export interface CondensationFrontPressureBump extends PressureBump {
  volatile: "water" | "ammonia" | "carbon-dioxide" | "methane" | "carbon-monoxide";
  condensationTemperatureK: number;
}

/**
 * Derive dust-trapping pressure structures from volatile condensation fronts.
 * Radii follow the disk's own thermal profile; no planetary semimajor axes are
 * embedded in the Solar preset.
 */
export function deriveCondensationFrontPressureBumps(
  disk: ProtoplanetaryDisk
): readonly CondensationFrontPressureBump[] {
  const fronts = [
    { volatile: "water", temperatureK: 170, relativeAmplitude: 1 },
    { volatile: "ammonia", temperatureK: 90, relativeAmplitude: 0.9 },
    { volatile: "carbon-dioxide", temperatureK: 70, relativeAmplitude: 0.85 },
    { volatile: "methane", temperatureK: 30, relativeAmplitude: 0.75 },
    { volatile: "carbon-monoxide", temperatureK: 20, relativeAmplitude: 0.7 }
  ] as const;
  const inner = disk.input.innerRadiusM;
  const outer = disk.input.outerRadiusM;
  const innerTemperature = disk.temperatureAt(inner);
  const outerTemperature = disk.temperatureAt(outer);
  const logCellRatio = Math.log(outer / inner) / 128;
  const minimumResolvedWidthFactor = 2 * (Math.exp(logCellRatio) - 1);
  const turbulenceAmplitude = Math.min(
    0.9,
    0.25 + 0.1 * Math.log10(1 / disk.input.alphaViscosity)
  );
  const bumps: CondensationFrontPressureBump[] = [];

  for (const front of fronts) {
    if (front.temperatureK >= innerTemperature || front.temperatureK <= outerTemperature) continue;
    let low = inner;
    let high = outer;
    for (let iteration = 0; iteration < 64; iteration += 1) {
      const middle = Math.sqrt(low * high);
      if (disk.temperatureAt(middle) > front.temperatureK) low = middle;
      else high = middle;
    }
    const radiusM = Math.sqrt(low * high);
    const state = disk.stateAt(radiusM);
    const widthM = Math.max(
      2.5 * state.gasScaleHeightM,
      minimumResolvedWidthFactor * radiusM
    );
    bumps.push(Object.freeze({
      volatile: front.volatile,
      condensationTemperatureK: front.temperatureK,
      radiusM,
      widthM,
      amplitude: turbulenceAmplitude * front.relativeAmplitude
    }));
  }
  return Object.freeze(bumps.sort((a, b) => a.radiusM - b.radiusM));
}
export interface ZonalFlowPressureBump extends PressureBump {
  origin: "turbulent-zonal-flow";
  ordinal: number;
}

/**
 * Reduced-order zonal-flow model: deterministic, log-spaced turbulent
 * pressure structures with seed-dependent radial jitter. Their locations
 * depend only on the disk extent, viscosity, scale height and formation seed.
 */
export function deriveTurbulentZonalFlowBumps(
  disk: ProtoplanetaryDisk,
  seed: string
): readonly ZonalFlowPressureBump[] {
  if (!seed.trim()) throw new RangeError("Zonal-flow seed must not be empty.");
  const inner = disk.input.innerRadiusM;
  const outer = disk.input.outerRadiusM;
  const logSpan = Math.log(outer / inner);
  const count = Math.max(6, Math.min(9, Math.round(logSpan * 1.5)));
  let state = hashSeed(seed + "|zonal-flow");
  const random = (): number => {
    state ^= state << 13;
    state ^= state >>> 17;
    state ^= state << 5;
    return (state >>> 0) / 0x1_0000_0000;
  };
  const logCellRatio = logSpan / 128;
  const minimumResolvedWidthFactor = 2 * (Math.exp(logCellRatio) - 1);
  const amplitudeBase = Math.min(
    0.95,
    0.35 + 0.1 * Math.log10(1 / disk.input.alphaViscosity)
  );
  const bumps: ZonalFlowPressureBump[] = [];
  for (let ordinal = 0; ordinal < count; ordinal += 1) {
    const jitter = (random() - 0.5) * 0.3;
    const fraction = Math.min(0.97, Math.max(0.03,
      (ordinal + 0.5 + jitter) / count
    ));
    const radiusM = inner * Math.exp(fraction * logSpan);
    const stateAtRadius = disk.stateAt(radiusM);
    const widthM = Math.max(
      1.5 * stateAtRadius.gasScaleHeightM,
      minimumResolvedWidthFactor * radiusM
    );
    bumps.push(Object.freeze({
      origin: "turbulent-zonal-flow",
      ordinal,
      radiusM,
      widthM,
      amplitude: amplitudeBase * (0.8 + 0.4 * random())
    }));
  }
  return Object.freeze(bumps.sort((a, b) => a.radiusM - b.radiusM));
}

function validateConfig(config: FormationEngineConfig): void {
  if (!config.seed.trim() || !config.modelVersion.trim()) {
    throw new RangeError("Formation seed and model version must not be empty.");
  }
  if (!config.star.id.trim() || !config.disk.id.trim() || !config.scenario.id.trim()) {
    throw new RangeError("Preset IDs must not be empty.");
  }
  for (const [name, value] of [
    ["stellar mass", config.star.massKg],
    ["stellar radius", config.star.radiusM],
    ["stellar luminosity", config.star.luminosityW],
    ["disk mass", config.disk.diskMassKg],
    ...(config.disk.dustStokesNumber === undefined ? [] : [["dust Stokes number", config.disk.dustStokesNumber] as const]),
    ["disk lifetime", config.scenario.diskLifetimeSeconds],
    ["solid growth duration", config.scenario.solidGrowthDurationSeconds],
    ["embryo accretion duration", config.scenario.embryoAccretionDurationSeconds],
    ["endpoint age", config.scenario.endpointAgeSeconds],
    ["encounter integration duration", config.scenario.encounterIntegrationSeconds]
  ] as const) {
    if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be finite and positive.`);
  }
  if (!Number.isInteger(config.scenario.maximumEmbryos) ||
      config.scenario.maximumEmbryos < 1 || config.scenario.maximumEmbryos > 128) {
    throw new RangeError("maximumEmbryos must be an integer from 1 to 128.");
  }
  if (config.disk.innerRadiusM <= config.star.radiusM ||
      config.disk.outerRadiusM <= config.disk.innerRadiusM ||
      config.disk.characteristicRadiusM < config.disk.innerRadiusM ||
      config.disk.characteristicRadiusM > config.disk.outerRadiusM) {
    throw new RangeError("Disk radial boundaries are inconsistent.");
  }
}

/**
 * Пов'язує фізичні етапи 1–6 та 9 в один headless запуск.
 * The generated system is described by its physical state and architecture;
 * no Solar-System similarity benchmark is applied.
 */
function runPlanetaryFormationInternal(
  config: FormationEngineConfig,
  options: FormationEngineOptions = {},
  pythonHydroResult?: PythonHydroResult
): FormationEngineResult {
  validateConfig(config);
  const maximumPebbleTransportStokesNumber = options.maximumPebbleTransportStokesNumber ?? 0.01;
  if (!Number.isFinite(maximumPebbleTransportStokesNumber) ||
      maximumPebbleTransportStokesNumber <= 0 || maximumPebbleTransportStokesNumber > 1) {
    throw new RangeError("maximumPebbleTransportStokesNumber must be in (0, 1].");
  }
  const globalFlowBudgetFraction = options.globalFlowBudgetFraction ?? 1;
  const migrationTrapStrengthScale = options.migrationTrapStrengthScale ?? 1;
  const minimumEmbryoSeedMassKg = options.minimumEmbryoSeedMassKg ?? 1e23;
  if (!Number.isFinite(minimumEmbryoSeedMassKg) || minimumEmbryoSeedMassKg <= 0) {
    throw new RangeError("minimumEmbryoSeedMassKg must be finite and positive.");
  }
  const minimumSeedSpacingMutualHillRadii =
    options.minimumSeedSpacingMutualHillRadii ?? 8;
  if (!Number.isFinite(minimumSeedSpacingMutualHillRadii) ||
      minimumSeedSpacingMutualHillRadii < 2 ||
      minimumSeedSpacingMutualHillRadii > 32) {
    throw new RangeError("minimumSeedSpacingMutualHillRadii must be in [2, 32].");
  }
  if (!Number.isFinite(migrationTrapStrengthScale) || migrationTrapStrengthScale < 0 || migrationTrapStrengthScale > 2) {
    throw new RangeError("migrationTrapStrengthScale must be in [0, 2].");
  }
  const gasSupplyMode = options.gasSupplyMode ?? "local-annulus";
  if (gasSupplyMode !== "local-annulus" && gasSupplyMode !== "shared-throughput") {
    throw new RangeError("gasSupplyMode must be local-annulus or shared-throughput.");
  }
  if (!Number.isFinite(globalFlowBudgetFraction) || globalFlowBudgetFraction <= 0 || globalFlowBudgetFraction > 1) {
    throw new RangeError("globalFlowBudgetFraction must be in (0, 1].");
  }
  const star = config.star;
  const scenario = config.scenario;
  const disk = new ProtoplanetaryDisk({
    stellarMassKg: star.massKg,
    stellarLuminosityW: star.luminosityW,
    stellarRadiusM: star.radiusM,
    diskMassKg: config.disk.diskMassKg,
    innerRadiusM: config.disk.innerRadiusM,
    outerRadiusM: config.disk.outerRadiusM,
    characteristicRadiusM: config.disk.characteristicRadiusM,
    metallicityDex: config.disk.metallicityDex,
    alphaViscosity: config.disk.alphaViscosity,
    gasToDustRatio: config.disk.gasToDustRatio,
    ...(config.disk.dustStokesNumber === undefined ? {} : { dustStokesNumber: config.disk.dustStokesNumber })
  });
  const condensationFrontBumps = deriveCondensationFrontPressureBumps(disk);
  const zonalFlowBumps = deriveTurbulentZonalFlowBumps(disk, config.seed);
  const physicalPressureBumps: readonly PressureBump[] = Object.freeze([
    ...condensationFrontBumps,
    ...zonalFlowBumps,
    ...config.disk.pressureBumps
  ]);
  // Resolve the initial gas disk in (r, phi), then hand its annular means
  // to the long-timescale radial stages. No artificial Myr time acceleration.
  const hydroAzimuthalCells = options.hydrodynamics?.azimuthalCells ?? 8;
  const hydroInnerEdgeOrbits = options.hydrodynamics?.innerEdgeOrbits ?? 1;
  const hydroCfl = options.hydrodynamics?.cfl ?? 0.25;
  if (!Number.isInteger(hydroAzimuthalCells) || hydroAzimuthalCells < 8 || hydroAzimuthalCells > 64 ||
      !Number.isFinite(hydroInnerEdgeOrbits) || hydroInnerEdgeOrbits <= 0 || hydroInnerEdgeOrbits > 5 ||
      !Number.isFinite(hydroCfl) || hydroCfl <= 0 || hydroCfl > 0.35) {
    throw new RangeError("Invalid 2-D hydrodynamics resolution, orbit interval or CFL setting.");
  }
  const hydroEdges = disk.summary.radialGrid;
  const hydroRadii = hydroEdges.slice(0, -1).map((r, i) => Math.sqrt(r * hydroEdges[i + 1]));
  const hydroInitial = hydroRadii.map(radiusM => disk.stateAt(radiusM));
  const innerOmega = Math.sqrt(DISK_G * star.massKg / (config.disk.innerRadiusM ** 3));
  const hydroDurationSeconds = hydroInnerEdgeOrbits * 2 * Math.PI / innerOmega;
  let hydroDiagnostics: Readonly<Record<string, unknown>>;
  let hydroRadialGasProfile: readonly number[];
  let hydroRadialDustProfile: readonly number[];
  if (pythonHydroResult) {
    hydroDiagnostics = Object.freeze({ ...pythonHydroResult.diagnostics });
    hydroRadialGasProfile = pythonHydroResult.radialGasSurfaceDensityKgM2;
    hydroRadialDustProfile = pythonHydroResult.radialDustSurfaceDensityKgM2;
  } else {
    const hydro = new PolarProtoplanetaryHydro({
      radialCells: 128, azimuthalCells: hydroAzimuthalCells,
      innerRadiusM: config.disk.innerRadiusM, outerRadiusM: config.disk.outerRadiusM,
      stellarMassKg: star.massKg, cfl: hydroCfl,
      maximumTimeStepSeconds: hydroDurationSeconds,
      alphaViscosity: disk.input.alphaViscosity,
      coolingTimeOrbits: 1,
      irradiationTemperatureProfileK: hydroInitial.map(state => state.irradiationTemperatureK),
      dustStokesNumber: config.disk.dustStokesNumber ?? disk.input.dustStokesNumber,
      gasToDustRatio: config.disk.gasToDustRatio
    }, {
      surfaceDensityKgM2: disk.surfaceDensityAt(hydroRadii[0]).gasKgM2,
      temperatureK: hydroInitial[0].temperatureK,
      meanMolecularWeight: disk.input.meanMolecularWeight,
      surfaceDensityProfileKgM2: hydroRadii.map(radiusM => disk.surfaceDensityAt(radiusM).gasKgM2),
      temperatureProfileK: hydroInitial.map(state => state.temperatureK),
      azimuthalVelocityProfileMPerSecond: hydroInitial.map(state => state.gasOrbitalVelocityMPerSecond),
      dustSurfaceDensityProfileKgM2: hydroRadii.map(radiusM => disk.surfaceDensityAt(radiusM).dustKgM2),
      dustAzimuthalVelocityProfileMPerSecond: hydroInitial.map(state => state.gasOrbitalVelocityMPerSecond)
    });
    hydroDiagnostics = Object.freeze({ ...hydro.advance(hydroDurationSeconds) });
    hydroRadialGasProfile = hydro.radialAverageSurfaceDensityKgM2();
    hydroRadialDustProfile = hydro.radialAverageDustSurfaceDensityKgM2();
  }
  const diskEvolution = new ProtoplanetaryDiskEvolution(disk, {
    photoevaporationRateKgPerSecond: config.disk.photoevaporationRateKgPerSecond,
    pressureBumps: physicalPressureBumps, stabilityFactor: 0.35,
    maximumSubsteps: options.maximumDiskSubsteps ?? 200_000,
    initialGasSurfaceDensityKgM2: hydroRadialGasProfile,
    initialDustSurfaceDensityKgM2: hydroRadialDustProfile
  });
  // Спочатку рання еволюція диска, потім ріст твердих частинок та планетезималей.
  const diskState = diskEvolution.advance(scenario.solidGrowthDurationSeconds);
  const growth = evolveDustGrowth(disk, diskState, scenario.solidGrowthDurationSeconds);
  // Для transport/coupling використовуємо обмежений представницький Stokes,
  // щоб один гігантський агрегат не змушував явний 1D solver робити мільйони кроків.
  const coupledGrowth = {
    ...growth,
    particleStokesNumber: growth.particleStokesNumber.map(value =>
      Math.min(value, maximumPebbleTransportStokesNumber)
    )
  };
  diskEvolution.setDustStokesNumberProfile(coupledGrowth.particleStokesNumber);
  const planetesimals = formPlanetesimals(disk, growth, scenario.solidGrowthDurationSeconds, {
    // Менший поріг Stokes перевіряє формування твердих тіл у внутрішній частині диска.
    minimumStokesNumber: 5e-5,
    midplaneMetallicityThreshold: 0.015,
    minimumPressureGradient: -5,
    // Потік пеблів має залишатися доступним для росту зародків після першої хвилі SI.
    conversionTimescaleSeconds: 1e6 * YEAR_SECONDS
  });
  // Переносимо утворені планетезималі з живого пилового резервуара диска,
  // щоб одна й та сама тверда маса не залишалася одночасно пилом і планетезималями.
  const radialEdges = disk.summary.radialGrid;
  const planetesimalDustTransfer = diskEvolution.transferDustToPlanetesimalsAtCells(
    planetesimals.planetesimalSurfaceDensityKgM2.flatMap((surfaceDensity, index) => {
      const requestedMassKg = surfaceDensity *
        Math.PI * (radialEdges[index + 1] ** 2 - radialEdges[index] ** 2);
      return requestedMassKg > 0 ? [{
        id: `planetesimal-cell-${index}`,
        cellIndex: index,
        requestedMassKg
      }] : [];
    })
  );
  if (Math.abs(planetesimalDustTransfer.totalAccretedMassKg - planetesimals.formedMassKg) /
      Math.max(planetesimals.formedMassKg, 1) > 1e-10) {
    throw new RangeError("Live dust-to-planetesimal transfer does not match the Stage 3 solid-mass ledger.");
  }
  const remainingDiskLifetime = Math.max(0, scenario.diskLifetimeSeconds - scenario.solidGrowthDurationSeconds);
  const seeding = seedEmbryosFromPlanetesimals(disk, planetesimals, {
    // Streaming-unstable annuli can spawn multiple embryos; mutual-Hill spacing
    // prevents adjacent cells from being interpreted as arbitrarily dense seeds.
    candidateMode: options.embryoCandidateMode ?? "all-unstable-cells",
    targetSeedMassKg: 1e25,
    minimumSeedMassKg: minimumEmbryoSeedMassKg,
    maximumCellMassFraction: 0.2,
    minimumPeakContrast: 1.02,
    minimumSpacingMutualHillRadii: minimumSeedSpacingMutualHillRadii,
    maximumEmbryos: scenario.maximumEmbryos
  });
  if (seeding.seeds.length === 0) {
    throw new RangeError(
      "PSFE produced no embryo seeds from this disk. The run is retained as a failed calibration; adjust disk physics rather than injecting planets."
    );
  }
  const accretion = accreteEmbryos(
    disk,
    seeding.remainingPlanetesimals,
    seeding.seeds,
    scenario.embryoAccretionDurationSeconds
  );
  // Pebble accretion consumes the remaining live dust while the gas disk is
  // still present; its solid-mass sink is recorded by DiskEvolution.
  // Pebble accretion and envelope capture now share one disk clock and one
  // live gas/dust snapshot per interval; cores grow before gas demand is evaluated.
  const gasCoupling = remainingDiskLifetime > 0
    ? evolveDiskPlanetGasCoupling(
      disk,
      diskEvolution,
      accretion.embryos.map(body => ({
        id: body.id,
        semiMajorAxisM: body.semiMajorAxisM,
        coreMassKg: body.massKg,
        eccentricity: body.eccentricity,
        inclinationRad: body.inclinationRad,
        kelvinHelmholtzTimescaleSeconds: Math.max(
          1e4 * YEAR_SECONDS,
          1e7 * YEAR_SECONDS * Math.pow(body.massKg / (5 * 5.9722e24), -3)
        ),
        maximumEnvelopeToCoreMassRatio: MAXIMUM_ENVELOPE_TO_CORE_MASS_RATIO
      })),
      {
        durationSeconds: remainingDiskLifetime,
        couplingStepSeconds: 25_000 * YEAR_SECONDS,
        maximumCouplingSteps: 256,
        pebbleGrowthSnapshot: coupledGrowth,
        globalFlowBudgetFraction,
        gasSupplyMode,
        runawayAccretionExponent: options.runawayAccretionExponent ?? 0,
        pebbleFeedingZoneHillRadii: 2.5,
        minimumPebbleStokesNumber: 1e-5,
        enableOrbitalMigration: options.enableOrbitalMigration ?? true,
        migrationTraps: migrationTrapStrengthScale === 0 ? [] : physicalPressureBumps.map(bump => ({
          radiusM: bump.radiusM,
          widthM: bump.widthM,
          strength: migrationTrapStrengthScale * Math.min(8, Math.max(4, bump.amplitude * 3))
        }))
      }
    )
    : null;
  const solidEmbryos = gasCoupling
    ? accretion.embryos.map(body => {
      const coupled = gasCoupling.bodies.find(item => item.id === body.id);
      if (!coupled) throw new RangeError(`Missing coupled core state for ${body.id}.`);
      const radiusScale = Math.cbrt(coupled.coreMassKg / body.massKg);
      return {
        ...body,
        massKg: coupled.coreMassKg,
        semiMajorAxisM: coupled.finalSemiMajorAxisM,
        physicalRadiusM: body.physicalRadiusM * radiusScale,
        pebbleAccretedMassKg: coupled.pebbleAccretedMassKg
      };
    })
    : accretion.embryos;
  const pebbleAccretion = gasCoupling ? {
    stepCount: gasCoupling.stepCount,
    initialPebbleMassKg: gasCoupling.initialDiskDustMassKg,
    remainingPebbleMassKg: gasCoupling.finalDiskDustMassKg,
    totalAccretedPebbleMassKg: gasCoupling.capturedPebbleMassKg,
    massConservationErrorKg: gasCoupling.dustMassConservationErrorKg,
    diskDustMassConservationErrorKg: gasCoupling.dustMassConservationErrorKg,
    bodies: gasCoupling.bodies.map(body => ({
      id: body.id,
      initialMassKg: body.initialCoreMassKg,
      massKg: body.coreMassKg,
      pebbleAccretedMassKg: body.pebbleAccretedMassKg,
      pebbleIsolationMassKg: body.pebbleIsolationMassKg
    }))
  } : null;
  const diskDispersal = diskEvolution.disperseGas();
  const preAccretedEnvelopeMassKgByBody = new Map(
    (gasCoupling?.bodies ?? []).map(body => [body.id, body.finalEnvelopeMassKg])
  );
  const planetaryPostProcessing = postProcessFormedEmbryos({
    disk,
    gasSnapshot: diskDispersal,
    preAccretedEnvelopeMassKgByBody,
    embryos: solidEmbryos,
    stellarMassKg: star.massKg,
    stellarLuminosityW: star.luminosityW,
    stellarAgeAtStartSeconds: scenario.solidGrowthDurationSeconds,
    endpointAgeSeconds: scenario.endpointAgeSeconds,
    remainingDiskLifetimeSeconds: remainingDiskLifetime
  });
  // Stage 10D.49: form circumplanetary disks from the live disk snapshot.
  // The gas-coupling snapshot is pre-dispersal and already excludes material
  // accreted by planets and planetesimals; this prevents double counting.
  const circumplanetarySatelliteSystems = formCircumplanetarySatelliteSystems({
    stellarMassKg: star.massKg,
    radialEdgesM: disk.summary.radialGrid,
    gasSnapshot: gasCoupling?.finalDiskSnapshot ?? diskState,
    planets: planetaryPostProcessing.bodies.map(body => ({
      id: body.id,
      massKg: body.finalMassKg,
      radiusM: body.physicalRadiusM,
      semiMajorAxisM: body.semiMajorAxisM,
      eccentricity: body.eccentricity
    })),
    diskLifetimeSeconds: Math.max(
      1,
      gasCoupling?.elapsedTimeSeconds ?? scenario.solidGrowthDurationSeconds
    )
  });
  const postProcessedById = new Map(planetaryPostProcessing.bodies.map(body => [body.id, body]));
  const migrationSource = solidEmbryos.map(body => {
    const physical = postProcessedById.get(body.id);
    if (!physical) throw new RangeError(`Missing planetary post-processing result for ${body.id}.`);
    return {
      id: body.id,
      massKg: physical.finalMassKg,
      semiMajorAxisM: body.semiMajorAxisM,
      eccentricity: body.eccentricity,
      inclinationRad: body.inclinationRad
    };
  });
  const migration = evolveOrbitalMigration(disk, migrationSource, scenario.diskLifetimeSeconds, {
    // The gas disk is explicitly cleared at its configured lifetime above.
    // Do not apply a synthetic post-dispersal gas torque.
    initialGasFraction: 0,
    migrationTraps: config.disk.pressureBumps.map(bump => ({
      radiusM: bump.radiusM,
      widthM: bump.widthM,
      strength: Math.min(8, Math.max(4, bump.amplitude * 3))
    })),
    maximumSubsteps: options.maximumMigrationSubsteps ?? 20_000
  });
  const encounters = resolveGravitationalEncounters(
    star.massKg,
    migration.bodies.map(body => {
      const physical = postProcessedById.get(body.id);
      if (!physical) throw new RangeError(`Missing planetary physical state for ${body.id}.`);
      return {
        id: body.id,
        massKg: body.massKg,
        semiMajorAxisM: body.semiMajorAxisM,
        eccentricity: body.eccentricity,
        inclinationRad: body.inclinationRad,
        physicalRadiusM: physical.physicalRadiusM,
        meanAnomalyRad: phaseFor(config.seed, body.id),
        ascendingNodeRad: phaseFor(config.seed, body.id + "-node"),
        argumentOfPeriapsisRad: phaseFor(config.seed, body.id + "-periapsis")
      };
    }),
    scenario.encounterIntegrationSeconds,
    { maximumSubsteps: options.maximumEncounterSubsteps ?? 100_000 }
  );
  const stellarEvolution = evolveStarToEndpoint({
    id: "star",
    initialMassKg: star.massKg,
    initialAgeSeconds: 0,
    endpointAgeSeconds: scenario.endpointAgeSeconds,
    metallicitySolar: star.metallicitySolar
  });
  const finalSystem = finalizePlanetarySystem({
    id: config.scenario.id,
    endpointAgeSeconds: scenario.endpointAgeSeconds,
    stellar: {
      id: "star",
      name: star.name,
      massKg: stellarEvolution.finalMassKg,
      radiusM: stellarEvolution.finalRadiusM,
      luminosityW: stellarEvolution.finalLuminosityW,
      ageSeconds: scenario.endpointAgeSeconds,
      evolutionState: stellarEvolution.finalState
    },
    dynamics: encounters,
    bodyPhysics: planetaryPostProcessing.bodies.map(body => ({
      id: body.id,
      classification: body.classification,
      interior: body.interior,
      atmosphere: body.atmosphere,
      thermal: body.thermal,
      structure: body.structure
    })),
    stellarEvolution
  });
  // Feed only collision events actually detected by the direct encounter integrator
  // into the impact/debris solver. No collision means no synthetic impact record.
  const encounterImpactInputs = encounters.events.flatMap(event => {
    if (!event.impact) return [];
    const impact = event.impact;
    const parentSemiMajorAxisM = impact.parentSemiMajorAxisM;
    if (parentSemiMajorAxisM === null) return [];
    return [{
      id: `encounter-impact-${event.elapsedTimeSeconds}-${impact.targetId}-${impact.impactorId}`,
      target: { massKg: impact.targetMassKg, radiusM: impact.targetRadiusM },
      impactor: { massKg: impact.impactorMassKg, radiusM: impact.impactorRadiusM },
      relativeSpeedMps: impact.relativeSpeedMps,
      impactParameterFraction: impact.impactParameterFraction,
      disruptionSpecificEnergyJPerKg: impact.disruptionSpecificEnergyJPerKg,
      parentSemiMajorAxisM,
      stellarMassKg: impact.stellarMassKg,
      debrisBulkDensityKgM3: 3000
    }];
  });
  const suppliedInteractions = options.planetaryInteractions ?? {};
  const planetaryInteractions: PlanetaryInteractionPipelineResult =
    runPlanetaryInteractionPipeline({
      ...suppliedInteractions,
      giantImpacts: [...encounterImpactInputs, ...(suppliedInteractions.giantImpacts ?? [])]
    });
  // Stage 10D.48: system-wide optimistic satellite-capacity diagnostic.
  // It uses only residual solids after planetesimal/pebble accretion; no captured
  // moon mass is fabricated and the result is explicitly an upper bound.
  const satelliteSystemCapacity = estimateSatelliteSystemCapacity({
    stellarMassKg: finalSystem.stellar.massKg,
    satelliteBulkDensityKgM3: 3000,
    radialEdgesM: disk.summary.radialGrid,
    residualDustSurfaceDensityKgM2: diskDispersal.dustSurfaceDensityKgM2,
    planets: finalSystem.planets.map(planet => ({
      id: planet.id,
      massKg: planet.massKg,
      radiusM: planet.physicalRadiusM,
      semiMajorAxisM: planet.orbital.semiMajorAxisM,
      eccentricity: planet.orbital.eccentricity
    }))
  });
  // Stage 10D-25 reports Earth-like candidates and broad architecture without altering the physical result.
  const architecture = evaluateFormationArchitecture(finalSystem);
  const history: FormationEngineHistory = Object.freeze({
    diskInitial: Object.freeze({ ...disk.summary }),
    hydrodynamics: Object.freeze({
      solver: "2-D polar gas Euler + pressureless dust fluid; alpha shear, beta cooling and implicit drag",
      backend: pythonHydroResult ? pythonHydroResult.backend : "typescript-reference",
      radialCells: 128, azimuthalCells: hydroAzimuthalCells,
      integrationDurationSeconds: hydroDurationSeconds,
      innerEdgeOrbits: hydroInnerEdgeOrbits,
      diagnostics: hydroDiagnostics,
      radialGasSurfaceDensityKgM2: hydroRadialGasProfile,
      radialDustSurfaceDensityKgM2: hydroRadialDustProfile
    }),
    diskEvolution: Object.freeze({ ...diskState }),
    diskDispersal: Object.freeze({ ...diskDispersal }),
    dustGrowth: Object.freeze({ ...growth }),
    planetesimalFormation: Object.freeze({ ...planetesimals }),
    embryoSeeding: Object.freeze({ seeds: seeding.seeds, seededMassKg: seeding.seededMassKg,
      selectedCellIndices: seeding.selectedCellIndices }),
    embryoAccretion: Object.freeze({ ...accretion }),
    pebbleAccretion: Object.freeze(pebbleAccretion ? { ...pebbleAccretion } : { skipped: true }),
    migration: Object.freeze({ ...migration, coupledDiskMigration: gasCoupling ? {
      substepCount: gasCoupling.migrationSubstepCount,
      angularMomentumChangeKgM2PerSecond: gasCoupling.migrationAngularMomentumChangeKgM2PerSecond,
      resonanceCaptures: gasCoupling.migrationResonanceCaptures,
      activeResonances: gasCoupling.activeMigrationResonances,
      history: gasCoupling.migrationHistory,
      bodies: gasCoupling.bodies.map(body => ({
        id: body.id, initialSemiMajorAxisM: body.initialSemiMajorAxisM,
        finalSemiMajorAxisM: body.finalSemiMajorAxisM, netMigrationM: body.netMigrationM,
        finalLocalGasFraction: body.finalLocalGasFraction
      }))
    } : null }),
    encounters: Object.freeze({ ...encounters }),
    stellarEvolution: Object.freeze({ ...stellarEvolution }),
    planetaryPostProcessing: Object.freeze({ ...planetaryPostProcessing }),
    gasCoupling: Object.freeze(gasCoupling ? { ...gasCoupling } : { skipped: true }),
    satelliteSystemCapacity,
    circumplanetarySatelliteSystems,
    planetaryInteractions
  });
  const archive = createFormationArchive({
    seed: config.seed,
    modelVersion: config.modelVersion,
    endpointAgeSeconds: scenario.endpointAgeSeconds,
    finalizedSystem: finalSystem,
    stageSnapshots: history
  });
  const diagnostics = Object.freeze([
    ...(planetaryInteractions.eventCount > 0
      ? []
      : ["No collision/capture/disk-interaction event records were supplied; interaction modules ran in empty-event mode and did not invent satellites."]),
    ...(gasCoupling ? [] : ["Time-resolved planetary gas coupling was skipped because no disk lifetime remained after solid growth."]),
    ...(pebbleAccretion ? [] : ["Pebble accretion was skipped because no disk lifetime remained after solid growth."]),
    "Circumplanetary satellite counts are reduced-order formation outputs; long-term moon-moon dynamics, tidal evolution and billion-year survival are not yet modeled.",
    "The direct encounter solver covers only the configured short integration interval; it does not integrate the complete 4.567-billion-year history.",
    "The seed controls reproducible orbital phases and is archived; stage-level disk solvers remain deterministic and do not yet sample a stochastic ensemble."
  ]);
  return Object.freeze({
    config,
    system: finalSystem,
    archive,
    diagnostics,
    architecture
  });
}


/** Synchronous browser-compatible reference path using the TypeScript solver. */
export function runPlanetaryFormation(
  config: FormationEngineConfig,
  options: FormationEngineOptions = {}
): FormationEngineResult {
  return runPlanetaryFormationInternal(config, options);
}

/**
 * Browser entry point: run the 2-D hydro stage in the local native Python
 * worker, then return annular profiles to the TypeScript formation pipeline.
 */
export async function runPlanetaryFormationWithPython(
  config: FormationEngineConfig,
  options: FormationEngineOptions = {},
  endpoint = PSFE_PYTHON_DEFAULT_ENDPOINT
): Promise<FormationEngineResult> {
  validateConfig(config);
  const hydroAzimuthalCells = options.hydrodynamics?.azimuthalCells ?? 8;
  const hydroInnerEdgeOrbits = options.hydrodynamics?.innerEdgeOrbits ?? 1;
  const hydroCfl = options.hydrodynamics?.cfl ?? 0.25;
  if (!Number.isInteger(hydroAzimuthalCells) || hydroAzimuthalCells < 8 || hydroAzimuthalCells > 64 ||
      !Number.isFinite(hydroInnerEdgeOrbits) || hydroInnerEdgeOrbits <= 0 || hydroInnerEdgeOrbits > 5 ||
      !Number.isFinite(hydroCfl) || hydroCfl <= 0 || hydroCfl > 0.35) {
    throw new RangeError("Invalid 2-D hydrodynamics resolution, orbit interval or CFL setting.");
  }
  const star = config.star;
  const disk = new ProtoplanetaryDisk({
    stellarMassKg: star.massKg,
    stellarLuminosityW: star.luminosityW,
    stellarRadiusM: star.radiusM,
    diskMassKg: config.disk.diskMassKg,
    innerRadiusM: config.disk.innerRadiusM,
    outerRadiusM: config.disk.outerRadiusM,
    characteristicRadiusM: config.disk.characteristicRadiusM,
    metallicityDex: config.disk.metallicityDex,
    alphaViscosity: config.disk.alphaViscosity,
    gasToDustRatio: config.disk.gasToDustRatio,
    ...(config.disk.dustStokesNumber === undefined ? {} : { dustStokesNumber: config.disk.dustStokesNumber })
  });
  const hydroEdges = disk.summary.radialGrid;
  const hydroRadii = hydroEdges.slice(0, -1).map((radius, index) =>
    Math.sqrt(radius * hydroEdges[index + 1]));
  const hydroInitial = hydroRadii.map(radiusM => disk.stateAt(radiusM));
  const innerOmega = Math.sqrt(DISK_G * star.massKg / (config.disk.innerRadiusM ** 3));
  const hydroDurationSeconds = hydroInnerEdgeOrbits * 2 * Math.PI / innerOmega;
  const result = await advanceHydrodynamicsWithPython({
    config: {
      radialCells: 128,
      azimuthalCells: hydroAzimuthalCells,
      innerRadiusM: config.disk.innerRadiusM,
      outerRadiusM: config.disk.outerRadiusM,
      stellarMassKg: star.massKg,
      cfl: hydroCfl,
      maximumTimeStepSeconds: hydroDurationSeconds,
      alphaViscosity: disk.input.alphaViscosity,
      coolingTimeOrbits: 1,
      irradiationTemperatureProfileK: hydroInitial.map(state => state.irradiationTemperatureK),
      dustStokesNumber: config.disk.dustStokesNumber ?? disk.input.dustStokesNumber,
      gasToDustRatio: config.disk.gasToDustRatio
    },
    initial: {
      surfaceDensityKgM2: disk.surfaceDensityAt(hydroRadii[0]).gasKgM2,
      temperatureK: hydroInitial[0].temperatureK,
      meanMolecularWeight: disk.input.meanMolecularWeight,
      surfaceDensityProfileKgM2: hydroRadii.map(radiusM => disk.surfaceDensityAt(radiusM).gasKgM2),
      temperatureProfileK: hydroInitial.map(state => state.temperatureK),
      azimuthalVelocityProfileMPerSecond: hydroInitial.map(state => state.gasOrbitalVelocityMPerSecond),
      dustSurfaceDensityProfileKgM2: hydroRadii.map(radiusM => disk.surfaceDensityAt(radiusM).dustKgM2),
      dustAzimuthalVelocityProfileMPerSecond: hydroInitial.map(state => state.gasOrbitalVelocityMPerSecond)
    },
    durationSeconds: hydroDurationSeconds
  }, endpoint);
  return runPlanetaryFormationInternal(config, options, result);
}
