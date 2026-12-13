/**
 * PSFE — Stage 7B: atmospheric acquisition, volatile supply and escape.
 * Deterministic, bounded, SI-based and independent of rendering/live N-body.
 */
import { BOLTZMANN, DISK_G } from "./disk-model";

export interface AtmosphericSpeciesFractions {
  hydrogenHelium: number;
  waterVapour: number;
  carbonDioxide: number;
  nitrogen: number;
}
export interface VolatileSpeciesFractions {
  waterVapour: number;
  carbonDioxide: number;
  nitrogen: number;
}
export interface AtmosphereEvolutionInput {
  id: string;
  /** Solid/interior mass, excluding the atmosphere. */
  solidMassKg: number;
  /** Radius returned by Stage 7A's solid-interior model. */
  solidRadiusM: number;
  semiMajorAxisM: number;
  stellarLuminosityW: number;
  stellarAgeAtStartSeconds: number;
  evolutionDurationSeconds: number;
  initialAtmosphereMassKg: number;
  initialAtmosphereComposition: AtmosphericSpeciesFractions;
  /** Finite local gas reservoir available while the disk is present. */
  diskGasAvailableKg: number;
  diskGasLifetimeSeconds: number;
  /** Disk-physics supply ceiling applied independently at each integration step. */
  gasAccretionRateLimitKgPerSecond?: number;
  /** Kelvin–Helmholtz capture timescale may be supplied to calibrate opacity. */
  kelvinHelmholtzTimescaleSeconds?: number;
  maximumEnvelopeToCoreMassRatio?: number;
  solidVolatileReservoirKg: number;
  outgassingFraction: number;
  outgassedVolatileComposition: VolatileSpeciesFractions;
  xuvSaturatedLuminosityW: number;
  xuvSaturationDurationSeconds?: number;
  xuvDecayExponent?: number;
  escapeEfficiency?: number;
  xuvRadiusFactor?: number;
  impactEnergyJ?: number;
  impactElapsedTimeSeconds?: number;
  impactCouplingEfficiency?: number;
  bondAlbedo?: number;
  integrationSteps?: number;
}

export interface AtmosphericMassInventory {
  hydrogenHeliumKg: number;
  waterVapourKg: number;
  carbonDioxideKg: number;
  nitrogenKg: number;
}
export interface AtmosphericHistoryFrame {
  elapsedTimeSeconds: number;
  atmosphericMassKg: number;
  surfacePressurePa: number;
  xuvLuminosityW: number;
  gasCapturedKg: number;
  massEscapedKg: number;
  massStrippedByImpactKg: number;
}
export interface AtmosphereEvolutionSnapshot {
  id: string;
  finalAgeSeconds: number;
  solidMassKg: number;
  finalPlanetMassKg: number;
  atmosphericMassKg: number;
  gasEnvelopeMassKg: number;
  secondaryAtmosphereMassKg: number;
  speciesMassKg: AtmosphericMassInventory;
  gasCapturedKg: number;
  outgassedVolatileMassKg: number;
  massEscapedKg: number;
  massStrippedByImpactKg: number;
  massConservationErrorKg: number;
  equilibriumTemperatureK: number;
  surfacePressurePa: number;
  atmosphericScaleHeightM: number;
  meanMolecularMassKg: number;
  jeansParameter: Readonly<Record<keyof AtmosphericSpeciesFractions, number>>;
  history: readonly AtmosphericHistoryFrame[];
  integrationStepCount: number;
  caveats: readonly string[];
}

const YEAR_SECONDS = 365.25 * 24 * 60 * 60;
const EARTH_MASS_KG = 5.9722e24;
const STEFAN_BOLTZMANN = 5.670374419e-8;
const PROTON_MASS_KG = 1.67262192369e-27;
const SPECIES_MASS_KG = {
  hydrogenHelium: 2.3 * PROTON_MASS_KG,
  waterVapour: 18 * PROTON_MASS_KG,
  carbonDioxide: 44 * PROTON_MASS_KG,
  nitrogen: 28 * PROTON_MASS_KG
} as const;
const DEFAULTS = {
  xuvSaturationDurationSeconds: 100e6 * YEAR_SECONDS,
  xuvDecayExponent: 1.3,
  escapeEfficiency: 0.15,
  xuvRadiusFactor: 1.1,
  maximumEnvelopeToCoreMassRatio: 10,
  impactCouplingEfficiency: 0.1,
  bondAlbedo: 0.3,
  integrationSteps: 512
} as const;

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be finite and positive.`);
}
function nonNegative(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0) throw new RangeError(`${name} must be finite and non-negative.`);
}
function fraction(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0 || value > 1) throw new RangeError(`${name} must be between 0 and 1.`);
}
function normalize<T extends Record<string, number>>(source: T, name: string): T {
  const values = Object.values(source);
  values.forEach((value, index) => fraction(value, `${name}[${index}]`));
  const sum = values.reduce((total, value) => total + value, 0);
  if (Math.abs(sum - 1) > 1e-6) throw new RangeError(`${name} fractions must sum to 1.`);
  return source;
}
function totalMass(mass: AtmosphericMassInventory): number {
  return mass.hydrogenHeliumKg + mass.waterVapourKg +
    mass.carbonDioxideKg + mass.nitrogenKg;
}
function removeProportionally(mass: AtmosphericMassInventory, amountKg: number): number {
  const before = totalMass(mass);
  if (before <= 0 || amountKg <= 0) return 0;
  const removed = Math.min(before, amountKg);
  const retainedFraction = (before - removed) / before;
  mass.hydrogenHeliumKg *= retainedFraction;
  mass.waterVapourKg *= retainedFraction;
  mass.carbonDioxideKg *= retainedFraction;
  mass.nitrogenKg *= retainedFraction;
  return removed;
}
function meanParticleMass(mass: AtmosphericMassInventory): number {
  const total = totalMass(mass);
  if (total <= 0) return 0;
  const inverse = mass.hydrogenHeliumKg / SPECIES_MASS_KG.hydrogenHelium +
    mass.waterVapourKg / SPECIES_MASS_KG.waterVapour +
    mass.carbonDioxideKg / SPECIES_MASS_KG.carbonDioxide +
    mass.nitrogenKg / SPECIES_MASS_KG.nitrogen;
  return total / inverse;
}
function xuvLuminosity(
  saturatedLuminosityW: number,
  stellarAgeSeconds: number,
  saturationDurationSeconds: number,
  decayExponent: number
): number {
  if (stellarAgeSeconds <= saturationDurationSeconds) return saturatedLuminosityW;
  return saturatedLuminosityW *
    Math.pow(stellarAgeSeconds / saturationDurationSeconds, -decayExponent);
}

/**
 * Evolves a finite atmosphere with parameterized Kelvin–Helmholtz gas capture,
 * volatile outgassing, energy-limited XUV escape and one impact-stripping event.
 * The disk reservoir, atmosphere and lost mass are explicitly accounted for.
 */
export function evolvePlanetaryAtmosphere(
  input: AtmosphereEvolutionInput
): AtmosphereEvolutionSnapshot {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  positive(input.solidMassKg, "solidMassKg");
  positive(input.solidRadiusM, "solidRadiusM");
  positive(input.semiMajorAxisM, "semiMajorAxisM");
  positive(input.stellarLuminosityW, "stellarLuminosityW");
  nonNegative(input.stellarAgeAtStartSeconds, "stellarAgeAtStartSeconds");
  positive(input.evolutionDurationSeconds, "evolutionDurationSeconds");
  nonNegative(input.initialAtmosphereMassKg, "initialAtmosphereMassKg");
  nonNegative(input.diskGasAvailableKg, "diskGasAvailableKg");
  nonNegative(input.diskGasLifetimeSeconds, "diskGasLifetimeSeconds");
  if (input.gasAccretionRateLimitKgPerSecond !== undefined) {
    nonNegative(input.gasAccretionRateLimitKgPerSecond, "gasAccretionRateLimitKgPerSecond");
  }
  nonNegative(input.solidVolatileReservoirKg, "solidVolatileReservoirKg");
  fraction(input.outgassingFraction, "outgassingFraction");
  nonNegative(input.xuvSaturatedLuminosityW, "xuvSaturatedLuminosityW");
  if (input.diskGasLifetimeSeconds > input.evolutionDurationSeconds) {
    throw new RangeError("diskGasLifetimeSeconds must not exceed evolutionDurationSeconds.");
  }
  if (input.solidVolatileReservoirKg > input.solidMassKg) {
    throw new RangeError("solidVolatileReservoirKg cannot exceed solidMassKg.");
  }

  const initialComposition = normalize({ ...input.initialAtmosphereComposition }, "initialAtmosphereComposition");
  const volatileComposition = normalize({ ...input.outgassedVolatileComposition }, "outgassedVolatileComposition");
  const settings = {
    xuvSaturationDurationSeconds: input.xuvSaturationDurationSeconds ?? DEFAULTS.xuvSaturationDurationSeconds,
    xuvDecayExponent: input.xuvDecayExponent ?? DEFAULTS.xuvDecayExponent,
    escapeEfficiency: input.escapeEfficiency ?? DEFAULTS.escapeEfficiency,
    xuvRadiusFactor: input.xuvRadiusFactor ?? DEFAULTS.xuvRadiusFactor,
    maximumEnvelopeToCoreMassRatio: input.maximumEnvelopeToCoreMassRatio ?? DEFAULTS.maximumEnvelopeToCoreMassRatio,
    impactCouplingEfficiency: input.impactCouplingEfficiency ?? DEFAULTS.impactCouplingEfficiency,
    bondAlbedo: input.bondAlbedo ?? DEFAULTS.bondAlbedo,
    integrationSteps: input.integrationSteps ?? DEFAULTS.integrationSteps,
    kelvinHelmholtzTimescaleSeconds: input.kelvinHelmholtzTimescaleSeconds ??
      1e7 * YEAR_SECONDS * Math.pow(input.solidMassKg / (5 * EARTH_MASS_KG), -3),
    impactEnergyJ: input.impactEnergyJ ?? 0,
    impactElapsedTimeSeconds: input.impactElapsedTimeSeconds ?? 0
  };
  positive(settings.xuvSaturationDurationSeconds, "xuvSaturationDurationSeconds");
  positive(settings.xuvDecayExponent, "xuvDecayExponent");
  positive(settings.kelvinHelmholtzTimescaleSeconds, "kelvinHelmholtzTimescaleSeconds");
  positive(settings.maximumEnvelopeToCoreMassRatio, "maximumEnvelopeToCoreMassRatio");
  nonNegative(settings.impactEnergyJ, "impactEnergyJ");
  nonNegative(settings.impactElapsedTimeSeconds, "impactElapsedTimeSeconds");
  fraction(settings.escapeEfficiency, "escapeEfficiency");
  fraction(settings.impactCouplingEfficiency, "impactCouplingEfficiency");
  fraction(settings.bondAlbedo, "bondAlbedo");
  positive(settings.xuvRadiusFactor, "xuvRadiusFactor");
  positive(settings.integrationSteps, "integrationSteps");
  if (settings.xuvRadiusFactor > 5) throw new RangeError("xuvRadiusFactor must not exceed 5.");
  if (settings.maximumEnvelopeToCoreMassRatio > 100) {
    throw new RangeError("maximumEnvelopeToCoreMassRatio must not exceed 100.");
  }
  if (!Number.isInteger(settings.integrationSteps) || settings.integrationSteps < 32 ||
      settings.integrationSteps > 4096) {
    throw new RangeError("integrationSteps must be an integer from 32 to 4096.");
  }
  if (settings.impactElapsedTimeSeconds > input.evolutionDurationSeconds) {
    throw new RangeError("impactElapsedTimeSeconds must lie within the modeled interval.");
  }

  const outgassedVolatileMassKg = input.solidVolatileReservoirKg * input.outgassingFraction;
  const remainingSolidMassKg = input.solidMassKg - outgassedVolatileMassKg;
  const atmosphere: AtmosphericMassInventory = {
    hydrogenHeliumKg: input.initialAtmosphereMassKg * initialComposition.hydrogenHelium,
    waterVapourKg: input.initialAtmosphereMassKg * initialComposition.waterVapour,
    carbonDioxideKg: input.initialAtmosphereMassKg * initialComposition.carbonDioxide,
    nitrogenKg: input.initialAtmosphereMassKg * initialComposition.nitrogen
  };
  atmosphere.waterVapourKg += outgassedVolatileMassKg * volatileComposition.waterVapour;
  atmosphere.carbonDioxideKg += outgassedVolatileMassKg * volatileComposition.carbonDioxide;
  atmosphere.nitrogenKg += outgassedVolatileMassKg * volatileComposition.nitrogen;

  const maxEnvelopeMassKg = remainingSolidMassKg * settings.maximumEnvelopeToCoreMassRatio;
  const maximumCaptureKg = Math.max(0, maxEnvelopeMassKg - atmosphere.hydrogenHeliumKg);
  const remainingDiskGasKg = Math.min(input.diskGasAvailableKg, maximumCaptureKg);
  const radiusXuvM = input.solidRadiusM * settings.xuvRadiusFactor;
  const surfaceAreaM2 = 4 * Math.PI * input.solidRadiusM ** 2;
  const equilibriumTemperatureK = Math.pow(
    input.stellarLuminosityW * (1 - settings.bondAlbedo) /
      (16 * Math.PI * STEFAN_BOLTZMANN * input.semiMajorAxisM ** 2), 0.25
  );
  const stepSeconds = input.evolutionDurationSeconds / settings.integrationSteps;
  let gasCapturedKg = 0;
  let massEscapedKg = 0;
  let massStrippedByImpactKg = 0;
  let diskGasRemainingKg = remainingDiskGasKg;
  let impactApplied = false;
  const history: AtmosphericHistoryFrame[] = [];

  const record = (elapsedTimeSeconds: number, xuvLuminosityW: number): void => {
    const atmosphericMassKg = totalMass(atmosphere);
    const planetMassKg = remainingSolidMassKg + atmosphericMassKg;
    const gravity = DISK_G * planetMassKg / (input.solidRadiusM ** 2);
    history.push(Object.freeze({
      elapsedTimeSeconds,
      atmosphericMassKg,
      surfacePressurePa: atmosphericMassKg * gravity / surfaceAreaM2,
      xuvLuminosityW,
      gasCapturedKg,
      massEscapedKg,
      massStrippedByImpactKg
    }));
  };
  record(0, xuvLuminosity(
    input.xuvSaturatedLuminosityW, input.stellarAgeAtStartSeconds,
    settings.xuvSaturationDurationSeconds, settings.xuvDecayExponent
  ));

  for (let step = 0; step < settings.integrationSteps; step += 1) {
    const elapsed = step * stepSeconds;
    const nextElapsed = elapsed + stepSeconds;
    if (elapsed < input.diskGasLifetimeSeconds && diskGasRemainingKg > 0) {
      const activeSeconds = Math.min(stepSeconds, input.diskGasLifetimeSeconds - elapsed);
      const captured = diskGasRemainingKg *
        (1 - Math.exp(-activeSeconds / settings.kelvinHelmholtzTimescaleSeconds));
      const supplyLimitedKg = input.gasAccretionRateLimitKgPerSecond === undefined
        ? Number.POSITIVE_INFINITY
        : input.gasAccretionRateLimitKgPerSecond * activeSeconds;
      const accepted = Math.min(captured, diskGasRemainingKg, supplyLimitedKg,
        Math.max(0, maxEnvelopeMassKg - totalMass(atmosphere)));
      atmosphere.hydrogenHeliumKg += accepted;
      diskGasRemainingKg -= accepted;
      gasCapturedKg += accepted;
    }

    if (!impactApplied && input.impactEnergyJ !== undefined &&
        nextElapsed >= settings.impactElapsedTimeSeconds) {
      const atmosphereMass = totalMass(atmosphere);
      const planetMass = remainingSolidMassKg + atmosphereMass;
      const bindingEnergyJ = atmosphereMass > 0
        ? DISK_G * planetMass * atmosphereMass / input.solidRadiusM
        : 0;
      const stripped = bindingEnergyJ > 0
        ? removeProportionally(atmosphere,
          atmosphereMass * Math.min(1, settings.impactCouplingEfficiency *
            settings.impactEnergyJ / bindingEnergyJ))
        : 0;
      massStrippedByImpactKg += stripped;
      impactApplied = true;
    }

    const midpointAge = input.stellarAgeAtStartSeconds + elapsed + stepSeconds / 2;
    const xuv = xuvLuminosity(
      input.xuvSaturatedLuminosityW, midpointAge,
      settings.xuvSaturationDurationSeconds, settings.xuvDecayExponent
    );
    const atmosphericMass = totalMass(atmosphere);
    if (atmosphericMass > 0 && xuv > 0) {
      const planetMass = remainingSolidMassKg + atmosphericMass;
      const fluxWm2 = xuv / (4 * Math.PI * input.semiMajorAxisM ** 2);
      const escapeRateKgPerSecond = settings.escapeEfficiency * Math.PI *
        Math.pow(radiusXuvM, 3) * fluxWm2 / (DISK_G * planetMass);
      massEscapedKg += removeProportionally(atmosphere, escapeRateKgPerSecond * stepSeconds);
    }
    record(nextElapsed, xuv);
  }

  const atmosphericMassKg = totalMass(atmosphere);
  const finalPlanetMassKg = remainingSolidMassKg + atmosphericMassKg;
  const surfaceGravity = DISK_G * finalPlanetMassKg / input.solidRadiusM ** 2;
  const meanMolecularMassKg = meanParticleMass(atmosphere);
  const atmosphericScaleHeightM = atmosphericMassKg > 0
    ? BOLTZMANN * equilibriumTemperatureK / (meanMolecularMassKg * surfaceGravity)
    : 0;
  const surfacePressurePa = atmosphericMassKg * surfaceGravity / surfaceAreaM2;
  const jeansParameter = Object.freeze({
    hydrogenHelium: DISK_G * finalPlanetMassKg * SPECIES_MASS_KG.hydrogenHelium /
      (BOLTZMANN * equilibriumTemperatureK * input.solidRadiusM),
    waterVapour: DISK_G * finalPlanetMassKg * SPECIES_MASS_KG.waterVapour /
      (BOLTZMANN * equilibriumTemperatureK * input.solidRadiusM),
    carbonDioxide: DISK_G * finalPlanetMassKg * SPECIES_MASS_KG.carbonDioxide /
      (BOLTZMANN * equilibriumTemperatureK * input.solidRadiusM),
    nitrogen: DISK_G * finalPlanetMassKg * SPECIES_MASS_KG.nitrogen /
      (BOLTZMANN * equilibriumTemperatureK * input.solidRadiusM)
  });
  const accountedMassKg = input.solidMassKg + input.initialAtmosphereMassKg +
    gasCapturedKg - massEscapedKg - massStrippedByImpactKg;
  const massConservationErrorKg = accountedMassKg -
    (remainingSolidMassKg + atmosphericMassKg);
  const secondaryAtmosphereMassKg = atmosphere.waterVapourKg +
    atmosphere.carbonDioxideKg + atmosphere.nitrogenKg;

  return Object.freeze({
    id: input.id,
    finalAgeSeconds: input.stellarAgeAtStartSeconds + input.evolutionDurationSeconds,
    solidMassKg: remainingSolidMassKg,
    finalPlanetMassKg,
    atmosphericMassKg,
    gasEnvelopeMassKg: atmosphere.hydrogenHeliumKg,
    secondaryAtmosphereMassKg,
    speciesMassKg: Object.freeze({ ...atmosphere }),
    gasCapturedKg,
    outgassedVolatileMassKg,
    massEscapedKg,
    massStrippedByImpactKg,
    massConservationErrorKg,
    equilibriumTemperatureK,
    surfacePressurePa,
    atmosphericScaleHeightM,
    meanMolecularMassKg,
    jeansParameter,
    history: Object.freeze(history),
    integrationStepCount: settings.integrationSteps,
    caveats: Object.freeze([
      "Gas capture uses a Kelvin–Helmholtz timescale parameterization and a finite supplied disk-gas reservoir; it is not a radiation-hydrodynamic envelope solver.",
      "When supplied, the per-step gas accretion ceiling limits capture to the local viscous disk supply after an approximate gap-opening reduction; it is not a global hydrodynamic flow calculation.",
      "Atmospheric escape is energy-limited and uses a prescribed saturated XUV luminosity followed by a power-law decay; recombination-limited and diffusion-limited regimes are omitted.",
      "Escape removes the mixed atmosphere proportionally. Jeans parameters are diagnostics, not a species-resolved kinetic escape calculation.",
      "Outgassing is supplied as a bulk volatile fraction with an explicit species split; mantle melting, tectonics and time-dependent volcanic chemistry are not modeled.",
      "Impact stripping uses a single energy-coupling estimate; impact geometry, ejecta hydrodynamics, reaccretion and volatile chemistry are omitted.",
      "Equilibrium temperature assumes global redistribution and the supplied Bond albedo; greenhouse feedback, clouds and atmospheric radiative transfer are omitted."
    ])
  });
}
