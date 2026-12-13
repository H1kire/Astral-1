/**
 * PSFE — Stage 1: protoplanetary disk physical foundation.
 * All dimensional values use SI units. Renderer-independent; isolated from N-body.
 */
export const DISK_G = 6.6743e-11;
export const BOLTZMANN = 1.380649e-23;
export const PROTON_MASS = 1.67262192369e-27;
export const STEFAN_BOLTZMANN = 5.670374419e-8;
export const ASTRONOMICAL_UNIT = 149_597_870_700;
export const WATER_ICE_CONDENSATION_K = 170;

export interface DiskModelInput {
  stellarMassKg: number;
  stellarLuminosityW: number;
  diskMassKg: number;
  innerRadiusM: number;
  outerRadiusM: number;
  characteristicRadiusM: number;
  surfaceDensityExponent?: number;
  gasToDustRatio?: number;
  metallicityDex?: number;
  alphaViscosity?: number;
  accretionRateKgPerSecond?: number;
  irradiationFactor?: number;
  meanMolecularWeight?: number;
  stellarRadiusM?: number;
  waterCondensationTemperatureK?: number;
  dustStokesNumber?: number;
}
export interface DiskComposition {
  gas: Readonly<Record<"hydrogenHelium" | "volatileVapour" | "other", number>>;
  solids: Readonly<Record<"silicates" | "iron" | "carbonaceous" | "waterIce", number>>;
}
export interface DiskState {
  radiusM: number;
  temperatureK: number;
  irradiationTemperatureK: number;
  viscousTemperatureK: number;
  gasSurfaceDensityKgM2: number;
  dustSurfaceDensityKgM2: number;
  gasMidplaneDensityKgM3: number;
  dustMidplaneDensityKgM3: number;
  midplanePressurePa: number;
  soundSpeedMPerSecond: number;
  keplerianVelocityMPerSecond: number;
  gasOrbitalVelocityMPerSecond: number;
  angularFrequencyPerSecond: number;
  gasScaleHeightM: number;
  dustScaleHeightM: number;
  pressureGradient: number;
  toomreQ: number;
  isGravitationallyUnstable: boolean;
  isInsideWaterSnowLine: boolean;
  composition: DiskComposition;
}
export interface DiskSummary {
  input: Readonly<Required<DiskModelInput>>;
  gasMassKg: number;
  dustMassKg: number;
  effectiveGasToDustRatio: number;
  waterSnowLineRadiusM: number | null;
  radialGrid: readonly number[];
}
const DEFAULTS = {
  surfaceDensityExponent: 1, gasToDustRatio: 100, metallicityDex: 0,
  alphaViscosity: 1e-3, accretionRateKgPerSecond: 0, irradiationFactor: 0.1,
  meanMolecularWeight: 2.34, stellarRadiusM: 6.957e8,
  waterCondensationTemperatureK: WATER_ICE_CONDENSATION_K, dustStokesNumber: 1e-2
} as const;

function finitePositive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be a finite positive SI value.`);
}
function finiteNonNegative(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0) throw new RangeError(`${name} must be finite and non-negative.`);
}
function integrateLogRadius(fn: (radiusM: number) => number, innerRadiusM: number, outerRadiusM: number, intervals = 2048): number {
  const logInner = Math.log(innerRadiusM), logOuter = Math.log(outerRadiusM);
  const step = (logOuter - logInner) / intervals;
  let sum = fn(innerRadiusM) + fn(outerRadiusM);
  for (let index = 1; index < intervals; index += 1) {
    const radius = Math.exp(logInner + step * index);
    sum += (index % 2 === 0 ? 2 : 4) * fn(radius);
  }
  return sum * step / 3;
}
function profileShape(radiusM: number, characteristicRadiusM: number, exponent: number): number {
  const scaledRadius = radiusM / characteristicRadiusM;
  return Math.pow(scaledRadius, -exponent) * Math.exp(-Math.pow(scaledRadius, 2 - exponent));
}
function normalizeSurfaceDensity(componentMassKg: number, input: Required<DiskModelInput>): number {
  if (componentMassKg === 0) return 0;
  const integral = integrateLogRadius(
    radius => profileShape(radius, input.characteristicRadiusM, input.surfaceDensityExponent) * radius * radius,
    input.innerRadiusM, input.outerRadiusM
  );
  const denominator = 2 * Math.PI * integral;
  if (!Number.isFinite(denominator) || denominator <= 0) throw new RangeError("Disk surface-density normalization is not finite.");
  return componentMassKg / denominator;
}
function temperatureComponents(radiusM: number, input: Required<DiskModelInput>) {
  const irradiationFourthPower = input.irradiationFactor * input.stellarLuminosityW /
    (4 * Math.PI * STEFAN_BOLTZMANN * radiusM * radiusM);
  const boundaryFactor = Math.max(0, 1 - Math.sqrt(input.stellarRadiusM / radiusM));
  const viscousFourthPower = input.accretionRateKgPerSecond === 0 ? 0 :
    (3 * DISK_G * input.stellarMassKg * input.accretionRateKgPerSecond * boundaryFactor) /
    (8 * Math.PI * STEFAN_BOLTZMANN * Math.pow(radiusM, 3));
  const irradiationK = Math.pow(Math.max(0, irradiationFourthPower), 0.25);
  const viscousK = Math.pow(Math.max(0, viscousFourthPower), 0.25);
  return { irradiationK, viscousK, totalK: Math.pow(irradiationFourthPower + viscousFourthPower, 0.25) };
}
function makeComposition(insideSnowLine: boolean): DiskComposition {
  const gas = Object.freeze({
    hydrogenHelium: 0.98,
    volatileVapour: insideSnowLine ? 0.015 : 0.01,
    other: insideSnowLine ? 0.005 : 0.01
  });
  const solids = insideSnowLine
    ? Object.freeze({ silicates: 0.5625, iron: 0.25, carbonaceous: 0.1875, waterIce: 0 })
    : Object.freeze({ silicates: 0.45, iron: 0.2, carbonaceous: 0.15, waterIce: 0.2 });
  return Object.freeze({ gas, solids });
}

export class ProtoplanetaryDisk {
  readonly input: Readonly<Required<DiskModelInput>>;
  readonly gasMassKg: number;
  readonly dustMassKg: number;
  readonly effectiveGasToDustRatio: number;
  readonly #gasNormalization: number;
  readonly #dustNormalization: number;
  readonly #snowLineRadiusM: number | null;
  readonly #radialGrid: readonly number[];

  constructor(parameters: DiskModelInput) {
    const input: Required<DiskModelInput> = { ...DEFAULTS, ...parameters };
    finitePositive(input.stellarMassKg, "stellarMassKg");
    finitePositive(input.stellarLuminosityW, "stellarLuminosityW");
    finitePositive(input.diskMassKg, "diskMassKg");
    finitePositive(input.innerRadiusM, "innerRadiusM");
    finitePositive(input.outerRadiusM, "outerRadiusM");
    finitePositive(input.characteristicRadiusM, "characteristicRadiusM");
    finitePositive(input.gasToDustRatio, "gasToDustRatio");
    finitePositive(input.alphaViscosity, "alphaViscosity");
    finitePositive(input.irradiationFactor, "irradiationFactor");
    finitePositive(input.meanMolecularWeight, "meanMolecularWeight");
    finitePositive(input.stellarRadiusM, "stellarRadiusM");
    finitePositive(input.waterCondensationTemperatureK, "waterCondensationTemperatureK");
    finitePositive(input.dustStokesNumber, "dustStokesNumber");
    finiteNonNegative(input.accretionRateKgPerSecond, "accretionRateKgPerSecond");
    if (input.outerRadiusM <= input.innerRadiusM) throw new RangeError("outerRadiusM must be greater than innerRadiusM.");
    if (input.innerRadiusM <= input.stellarRadiusM) throw new RangeError("innerRadiusM must be outside the stellar photosphere.");
    if (input.characteristicRadiusM < input.innerRadiusM || input.characteristicRadiusM > input.outerRadiusM) {
      throw new RangeError("characteristicRadiusM must lie inside the disk boundaries.");
    }
    if (input.surfaceDensityExponent <= 0 || input.surfaceDensityExponent >= 2) {
      throw new RangeError("surfaceDensityExponent must be greater than 0 and less than 2.");
    }
    if (input.metallicityDex < -2 || input.metallicityDex > 1.5) throw new RangeError("metallicityDex must be between -2 and +1.5 dex.");
    if (input.alphaViscosity > 1) throw new RangeError("alphaViscosity must not exceed 1.");
    if (input.dustStokesNumber > 10) throw new RangeError("dustStokesNumber must not exceed 10.");

    this.input = Object.freeze(input);
    this.effectiveGasToDustRatio = input.gasToDustRatio / Math.pow(10, input.metallicityDex);
    this.dustMassKg = input.diskMassKg / (1 + this.effectiveGasToDustRatio);
    this.gasMassKg = input.diskMassKg - this.dustMassKg;
    this.#gasNormalization = normalizeSurfaceDensity(this.gasMassKg, input);
    this.#dustNormalization = normalizeSurfaceDensity(this.dustMassKg, input);
    this.#snowLineRadiusM = this.findWaterSnowLine();
    this.#radialGrid = Object.freeze(Array.from({ length: 129 }, (_, index) =>
      input.innerRadiusM * Math.pow(input.outerRadiusM / input.innerRadiusM, index / 128)
    ));
  }

  get summary(): DiskSummary {
    return Object.freeze({
      input: this.input, gasMassKg: this.gasMassKg, dustMassKg: this.dustMassKg,
      effectiveGasToDustRatio: this.effectiveGasToDustRatio,
      waterSnowLineRadiusM: this.#snowLineRadiusM, radialGrid: this.#radialGrid
    });
  }
  surfaceDensityAt(radiusM: number): { gasKgM2: number; dustKgM2: number } {
    this.assertRadius(radiusM);
    const shape = profileShape(radiusM, this.input.characteristicRadiusM, this.input.surfaceDensityExponent);
    return { gasKgM2: this.#gasNormalization * shape, dustKgM2: this.#dustNormalization * shape };
  }
  temperatureAt(radiusM: number): number {
    this.assertRadius(radiusM);
    return temperatureComponents(radiusM, this.input).totalK;
  }
  stateAt(radiusM: number): DiskState {
    this.assertRadius(radiusM);
    const temperature = temperatureComponents(radiusM, this.input);
    const surface = this.surfaceDensityAt(radiusM);
    const soundSpeed = Math.sqrt(BOLTZMANN * temperature.totalK / (this.input.meanMolecularWeight * PROTON_MASS));
    const angularFrequency = Math.sqrt(DISK_G * this.input.stellarMassKg / Math.pow(radiusM, 3));
    const gasScaleHeight = soundSpeed / angularFrequency;
    const dustScaleHeight = gasScaleHeight * Math.sqrt(this.input.alphaViscosity /
      (this.input.alphaViscosity + this.input.dustStokesNumber));
    const gasMidplaneDensity = surface.gasKgM2 / (Math.sqrt(2 * Math.PI) * gasScaleHeight);
    const dustMidplaneDensity = surface.dustKgM2 / (Math.sqrt(2 * Math.PI) * dustScaleHeight);
    const pressure = gasMidplaneDensity * soundSpeed * soundSpeed;
    const pressureGradient = this.pressureGradientAt(radiusM);
    const keplerianVelocity = Math.sqrt(DISK_G * this.input.stellarMassKg / radiusM);
    const pressureCorrection = 1 + pressureGradient * Math.pow(soundSpeed / keplerianVelocity, 2);
    if (pressureCorrection <= 0) throw new RangeError("Disk pressure gradient produced a non-physical orbital velocity.");
    const toomreQ = soundSpeed * angularFrequency / (Math.PI * DISK_G * surface.gasKgM2);
    const snowLine = this.#snowLineRadiusM;
    const insideSnowLine = snowLine === null
      ? temperature.totalK >= this.input.waterCondensationTemperatureK : radiusM < snowLine;
    return Object.freeze({
      radiusM, temperatureK: temperature.totalK, irradiationTemperatureK: temperature.irradiationK,
      viscousTemperatureK: temperature.viscousK,
      gasSurfaceDensityKgM2: surface.gasKgM2, dustSurfaceDensityKgM2: surface.dustKgM2,
      gasMidplaneDensityKgM3: gasMidplaneDensity, dustMidplaneDensityKgM3: dustMidplaneDensity,
      midplanePressurePa: pressure, soundSpeedMPerSecond: soundSpeed,
      keplerianVelocityMPerSecond: keplerianVelocity,
      gasOrbitalVelocityMPerSecond: keplerianVelocity * Math.sqrt(pressureCorrection),
      angularFrequencyPerSecond: angularFrequency, gasScaleHeightM: gasScaleHeight,
      dustScaleHeightM: dustScaleHeight, pressureGradient, toomreQ,
      isGravitationallyUnstable: toomreQ < 1, isInsideWaterSnowLine: insideSnowLine,
      composition: makeComposition(insideSnowLine)
    });
  }
  private assertRadius(radiusM: number): void {
    if (!Number.isFinite(radiusM) || radiusM < this.input.innerRadiusM || radiusM > this.input.outerRadiusM) {
      throw new RangeError("Radius must be finite and within the disk boundaries.");
    }
  }
  private pressureGradientAt(radiusM: number): number {
    const epsilon = 1e-3;
    const lowerRadius = Math.max(this.input.innerRadiusM, radiusM * (1 - epsilon));
    const upperRadius = Math.min(this.input.outerRadiusM, radiusM * (1 + epsilon));
    if (lowerRadius === upperRadius) return 0;
    const lower = this.midplanePressureWithoutGradient(lowerRadius);
    const upper = this.midplanePressureWithoutGradient(upperRadius);
    return (Math.log(upper) - Math.log(lower)) / (Math.log(upperRadius) - Math.log(lowerRadius));
  }
  private midplanePressureWithoutGradient(radiusM: number): number {
    const temperature = temperatureComponents(radiusM, this.input).totalK;
    const surface = this.#gasNormalization * profileShape(radiusM, this.input.characteristicRadiusM, this.input.surfaceDensityExponent);
    const soundSpeed = Math.sqrt(BOLTZMANN * temperature / (this.input.meanMolecularWeight * PROTON_MASS));
    const scaleHeight = soundSpeed / Math.sqrt(DISK_G * this.input.stellarMassKg / Math.pow(radiusM, 3));
    const density = surface / (Math.sqrt(2 * Math.PI) * scaleHeight);
    return density * soundSpeed * soundSpeed;
  }
  private findWaterSnowLine(): number | null {
    const target = this.input.waterCondensationTemperatureK;
    const innerTemperature = temperatureComponents(this.input.innerRadiusM, this.input).totalK;
    const outerTemperature = temperatureComponents(this.input.outerRadiusM, this.input).totalK;
    if (innerTemperature < target || outerTemperature > target) return null;
    let lower = this.input.innerRadiusM, upper = this.input.outerRadiusM;
    for (let iteration = 0; iteration < 80; iteration += 1) {
      const middle = Math.sqrt(lower * upper);
      if (temperatureComponents(middle, this.input).totalK > target) lower = middle;
      else upper = middle;
    }
    return Math.sqrt(lower * upper);
  }
}
