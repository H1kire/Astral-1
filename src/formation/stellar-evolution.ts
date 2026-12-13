/**
 * PSFE — Stage 9D: approximate stellar evolution to the system endpoint.
 * Main-sequence scaling, calibrated post-main-sequence phases and remnant
 * prescriptions. This is a bounded population model, not a stellar code.
 */
export type StellarEndpointState =
  | "main-sequence"
  | "subgiant"
  | "giant"
  | "supergiant"
  | "white-dwarf"
  | "neutron-star"
  | "black-hole";
export type StellarMassLossRegime = "none" | "adiabatic" | "impulsive";

export interface StellarEvolutionInput {
  id: string;
  initialMassKg: number;
  initialAgeSeconds: number;
  endpointAgeSeconds: number;
  metallicitySolar?: number;
}
export interface StellarEvolutionSnapshot {
  id: string;
  initialMassKg: number;
  finalMassKg: number;
  initialRadiusM: number;
  finalRadiusM: number;
  initialLuminosityW: number;
  finalLuminosityW: number;
  initialEffectiveTemperatureK: number;
  finalEffectiveTemperatureK: number;
  initialAgeSeconds: number;
  finalAgeSeconds: number;
  metallicitySolar: number;
  mainSequenceLifetimeSeconds: number;
  timeSinceMainSequenceSeconds: number;
  massLostKg: number;
  massLossRegime: StellarMassLossRegime;
  initialState: "main-sequence";
  finalState: StellarEndpointState;
  remnant: "none" | "white-dwarf" | "neutron-star" | "black-hole";
  adiabaticOrbitExpansionFactor: number | null;
  caveats: readonly string[];
}

const SOLAR_MASS_KG = 1.98847e30;
const SOLAR_RADIUS_M = 695_700_000;
const SOLAR_LUMINOSITY_W = 3.828e26;
const SOLAR_TEMPERATURE_K = 5772;
const YEAR_SECONDS = 365.25 * 24 * 60 * 60;
const GYR_SECONDS = 1e9 * YEAR_SECONDS;
const CHANDRASEKHAR_MASS_SOLAR = 1.44;

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) {
    throw new RangeError(`${name} must be finite and positive.`);
  }
}
function nonNegative(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0) {
    throw new RangeError(`${name} must be finite and non-negative.`);
  }
}
function clamp(value: number, lower: number, upper: number): number {
  return Math.max(lower, Math.min(upper, value));
}
function mainSequenceLuminositySolar(massSolar: number, metallicitySolar: number): number {
  const metallicityCorrection = Math.pow(metallicitySolar, -0.08);
  if (massSolar < 0.43) return 0.23 * Math.pow(massSolar, 2.3) * metallicityCorrection;
  if (massSolar < 2) return Math.pow(massSolar, 4) * metallicityCorrection;
  if (massSolar < 20) return 1.5 * Math.pow(massSolar, 3.5) * metallicityCorrection;
  return 32000 * massSolar * metallicityCorrection;
}
function mainSequenceRadiusSolar(massSolar: number): number {
  if (massSolar < 1) return Math.pow(massSolar, 0.8);
  if (massSolar < 10) return Math.pow(massSolar, 0.57);
  return 1.33 * Math.pow(massSolar, 0.55);
}
function effectiveTemperature(luminosityW: number, radiusM: number): number {
  const sigma = 5.670374419e-8;
  return Math.pow(luminosityW /
    (4 * Math.PI * radiusM ** 2 * sigma), 0.25);
}
function whiteDwarfRadiusM(massKg: number): number {
  const massSolar = massKg / SOLAR_MASS_KG;
  const ratio = clamp(massSolar / CHANDRASEKHAR_MASS_SOLAR, 1e-6, 0.999999);
  return 0.0112 * SOLAR_RADIUS_M *
    Math.sqrt(Math.pow(1 / ratio, 2 / 3) - Math.pow(ratio, 2 / 3));
}

/**
 * Evolves a single star from its supplied initial mass to an endpoint epoch.
 * Isotropic low/intermediate-mass giant-branch mass loss is treated as
 * adiabatic for planetary orbits; core-collapse supernova mass loss is
 * classified as impulsive so the finalizer can test planet unbinding.
 */
export function evolveStarToEndpoint(
  input: StellarEvolutionInput
): StellarEvolutionSnapshot {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  positive(input.initialMassKg, "initialMassKg");
  nonNegative(input.initialAgeSeconds, "initialAgeSeconds");
  positive(input.endpointAgeSeconds, "endpointAgeSeconds");
  const metallicitySolar = input.metallicitySolar ?? 1;
  positive(metallicitySolar, "metallicitySolar");
  if (metallicitySolar < 0.05 || metallicitySolar > 3) {
    throw new RangeError("metallicitySolar must be between 0.05 and 3.");
  }
  if (input.endpointAgeSeconds < input.initialAgeSeconds) {
    throw new RangeError("endpointAgeSeconds cannot precede initialAgeSeconds.");
  }

  const initialMassSolar = input.initialMassKg / SOLAR_MASS_KG;
  if (initialMassSolar < 0.08 || initialMassSolar > 150) {
    throw new RangeError("initialMassKg must correspond to a 0.08–150 solar-mass star.");
  }
  const initialLuminosityW =
    mainSequenceLuminositySolar(initialMassSolar, metallicitySolar) * SOLAR_LUMINOSITY_W;
  const initialRadiusM = mainSequenceRadiusSolar(initialMassSolar) * SOLAR_RADIUS_M;
  const initialEffectiveTemperatureK = effectiveTemperature(initialLuminosityW, initialRadiusM);
  const mainSequenceLifetimeSeconds = 10 * GYR_SECONDS *
    Math.pow(initialMassSolar, -2.5) *
    Math.pow(metallicitySolar, 0.12);
  const age = input.endpointAgeSeconds - input.initialAgeSeconds;
  const timeSinceMainSequenceSeconds = Math.max(0, age - mainSequenceLifetimeSeconds);

  let finalMassKg = input.initialMassKg;
  let finalRadiusM = initialRadiusM;
  let finalLuminosityW = initialLuminosityW;
  let finalState: StellarEndpointState = "main-sequence";
  let remnant: StellarEvolutionSnapshot["remnant"] = "none";
  let massLossRegime: StellarMassLossRegime = "none";
  let adiabaticOrbitExpansionFactor: number | null = 1;

  if (age < mainSequenceLifetimeSeconds) {
    // The star remains on the main sequence at the requested epoch.
  } else if (initialMassSolar >= 8) {
    const supergiantDuration = 0.05 * mainSequenceLifetimeSeconds;
    if (age < mainSequenceLifetimeSeconds + supergiantDuration) {
      const progress = clamp(timeSinceMainSequenceSeconds / supergiantDuration, 0, 1);
      finalState = "supergiant";
      const radiusMultiplier = 20 + 80 * progress;
      const luminosityMultiplier = 2 + 98 * progress;
      finalRadiusM = initialRadiusM * radiusMultiplier;
      finalLuminosityW = initialLuminosityW * luminosityMultiplier;
      massLossRegime = "impulsive";
      adiabaticOrbitExpansionFactor = null;
    } else if (initialMassSolar < 25) {
      finalState = "neutron-star";
      remnant = "neutron-star";
      finalMassKg = 1.4 * SOLAR_MASS_KG;
      finalRadiusM = 12_000;
      const coolingAge = age - mainSequenceLifetimeSeconds - supergiantDuration;
      finalLuminosityW = SOLAR_LUMINOSITY_W * 1e-3 *
        Math.pow(1 + coolingAge / (1e6 * YEAR_SECONDS), -1.2);
      massLossRegime = "impulsive";
      adiabaticOrbitExpansionFactor = null;
    } else {
      finalState = "black-hole";
      remnant = "black-hole";
      finalMassKg = clamp(0.2 * input.initialMassKg, 3 * SOLAR_MASS_KG,
        0.5 * input.initialMassKg);
      finalRadiusM = 2 * 6.6743e-11 * finalMassKg / (299_792_458 ** 2);
      finalLuminosityW = SOLAR_LUMINOSITY_W * 1e-12;
      massLossRegime = "impulsive";
      adiabaticOrbitExpansionFactor = null;
    }
  } else {
    const subgiantDuration = 0.01 * mainSequenceLifetimeSeconds;
    const giantDuration = 0.09 * mainSequenceLifetimeSeconds;
    const whiteDwarfMassKg = (0.109 * initialMassSolar + 0.394) * SOLAR_MASS_KG;
    const postMainSequenceProgress = timeSinceMainSequenceSeconds /
      (subgiantDuration + giantDuration);
    if (timeSinceMainSequenceSeconds < subgiantDuration) {
      const progress = clamp(timeSinceMainSequenceSeconds / subgiantDuration, 0, 1);
      finalState = "subgiant";
      finalRadiusM = initialRadiusM * (1 + 2 * progress);
      finalLuminosityW = initialLuminosityW * (1 + progress);
      massLossRegime = "adiabatic";
    } else if (timeSinceMainSequenceSeconds < subgiantDuration + giantDuration) {
      const progress = clamp((timeSinceMainSequenceSeconds - subgiantDuration) /
        giantDuration, 0, 1);
      finalState = "giant";
      finalRadiusM = initialRadiusM * (3 + 97 * progress);
      finalLuminosityW = initialLuminosityW * (2 + 198 * progress);
      const massLossProgress = progress * progress;
      finalMassKg = input.initialMassKg -
        (input.initialMassKg - whiteDwarfMassKg) * massLossProgress;
      massLossRegime = "adiabatic";
    } else {
      finalState = "white-dwarf";
      remnant = "white-dwarf";
      finalMassKg = whiteDwarfMassKg;
      finalRadiusM = whiteDwarfRadiusM(finalMassKg);
      const coolingAge = timeSinceMainSequenceSeconds -
        subgiantDuration - giantDuration;
      finalLuminosityW = SOLAR_LUMINOSITY_W * 0.01 *
        Math.pow(1 + coolingAge / (100e6 * YEAR_SECONDS), -1.2);
      massLossRegime = "adiabatic";
    }
    if (massLossRegime === "adiabatic") {
      adiabaticOrbitExpansionFactor = input.initialMassKg / finalMassKg;
    }
    // Keep this value explicit for archive/debugging; phase is not used to
    // extrapolate stellar tracks beyond the broad calibrated phase durations.
    void postMainSequenceProgress;
  }

  if (finalMassKg > input.initialMassKg) {
    throw new RangeError("The stellar endpoint prescription cannot increase stellar mass.");
  }
  const finalEffectiveTemperatureK = effectiveTemperature(finalLuminosityW, finalRadiusM);
  return Object.freeze({
    id: input.id,
    initialMassKg: input.initialMassKg,
    finalMassKg,
    initialRadiusM,
    finalRadiusM,
    initialLuminosityW,
    finalLuminosityW,
    initialEffectiveTemperatureK,
    finalEffectiveTemperatureK,
    initialAgeSeconds: input.initialAgeSeconds,
    finalAgeSeconds: input.endpointAgeSeconds,
    metallicitySolar,
    mainSequenceLifetimeSeconds,
    timeSinceMainSequenceSeconds,
    massLostKg: input.initialMassKg - finalMassKg,
    massLossRegime,
    initialState: "main-sequence" as const,
    finalState,
    remnant,
    adiabaticOrbitExpansionFactor,
    caveats: Object.freeze([
      "Main-sequence luminosity, radius and lifetime use broad mass-metallicity power-law fits, not a calibrated stellar-evolution track library.",
      "Subgiant and giant durations, luminosity/radius expansion and giant-branch mass loss are parameterized phase approximations.",
      "White-dwarf masses use a simple initial-final mass relation; cooling luminosity and radius are approximate.",
      "Core-collapse remnants use fixed neutron-star mass/radius or a simple black-hole mass fraction; fallback, binary interaction and detailed supernova physics are omitted.",
      "Low/intermediate-mass isotropic winds are treated as adiabatic for planetary orbits. Core-collapse mass loss is treated as impulsive; natal kicks are not modeled.",
      "The model assumes a single isolated star and does not include rotation, magnetic braking, binary mass transfer, mergers or detailed composition-dependent tracks."
    ])
  });
}
