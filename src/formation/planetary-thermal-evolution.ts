/**
 * PSFE — Stage 7C: long-term planetary interior thermal evolution.
 * One-zone thermal reservoir with radiogenic heating and parameterized cooling.
 * Deterministic, bounded, SI-based and renderer-independent.
 */
const DEFAULTS = {
  specificHeatCapacityJPerKgK: 1000,
  integrationSteps: 256
} as const;

export interface PlanetaryThermalEvolutionInput {
  id: string;
  solidMassKg: number;
  physicalRadiusM: number;
  initialInteriorTemperatureK: number;
  equilibriumTemperatureK: number;
  initialRadiogenicPowerW: number;
  radiogenicHalfLifeSeconds: number;
  thermalRelaxationTimeSeconds: number;
  evolutionDurationSeconds: number;
  specificHeatCapacityJPerKgK?: number;
  integrationSteps?: number;
}

export interface ThermalHistoryFrame {
  elapsedTimeSeconds: number;
  interiorTemperatureK: number;
  radiogenicPowerW: number;
  coolingPowerW: number;
  surfaceHeatFluxWm2: number;
}
export interface PlanetaryThermalEvolutionSnapshot {
  id: string;
  finalAgeIntervalSeconds: number;
  initialInteriorTemperatureK: number;
  finalInteriorTemperatureK: number;
  equilibriumTemperatureK: number;
  initialRadiogenicPowerW: number;
  finalRadiogenicPowerW: number;
  radiogenicEnergyAddedJ: number;
  energyRadiatedJ: number;
  thermalEnergyChangeJ: number;
  energyConservationErrorJ: number;
  finalSurfaceHeatFluxWm2: number;
  history: readonly ThermalHistoryFrame[];
  integrationStepCount: number;
  caveats: readonly string[];
}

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

/**
 * Evolves a bulk interior temperature using:
 * dT/dt = -(T - T_eq)/tau + P_rad(t)/(M * c_p).
 * The linear cooling term is integrated exponentially; radiogenic input is
 * integrated over each step using its exact mean for exponential decay.
 */
export function evolvePlanetaryThermalState(
  input: PlanetaryThermalEvolutionInput
): PlanetaryThermalEvolutionSnapshot {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  positive(input.solidMassKg, "solidMassKg");
  positive(input.physicalRadiusM, "physicalRadiusM");
  positive(input.initialInteriorTemperatureK, "initialInteriorTemperatureK");
  positive(input.equilibriumTemperatureK, "equilibriumTemperatureK");
  nonNegative(input.initialRadiogenicPowerW, "initialRadiogenicPowerW");
  positive(input.radiogenicHalfLifeSeconds, "radiogenicHalfLifeSeconds");
  positive(input.thermalRelaxationTimeSeconds, "thermalRelaxationTimeSeconds");
  positive(input.evolutionDurationSeconds, "evolutionDurationSeconds");
  const settings = {
    specificHeatCapacityJPerKgK:
      input.specificHeatCapacityJPerKgK ?? DEFAULTS.specificHeatCapacityJPerKgK,
    integrationSteps: input.integrationSteps ?? DEFAULTS.integrationSteps
  };
  positive(settings.specificHeatCapacityJPerKgK, "specificHeatCapacityJPerKgK");
  positive(settings.integrationSteps, "integrationSteps");
  if (input.initialInteriorTemperatureK < input.equilibriumTemperatureK) {
    throw new RangeError("initialInteriorTemperatureK must be at least equilibriumTemperatureK.");
  }
  if (!Number.isInteger(settings.integrationSteps) || settings.integrationSteps < 32 ||
      settings.integrationSteps > 4096) {
    throw new RangeError("integrationSteps must be an integer from 32 to 4096.");
  }

  const heatCapacityJK = input.solidMassKg * settings.specificHeatCapacityJPerKgK;
  const areaM2 = 4 * Math.PI * input.physicalRadiusM ** 2;
  const decayRate = Math.LN2 / input.radiogenicHalfLifeSeconds;
  const dt = input.evolutionDurationSeconds / settings.integrationSteps;
  const relaxation = Math.exp(-dt / input.thermalRelaxationTimeSeconds);
  const sourceResponseSeconds = input.thermalRelaxationTimeSeconds * (1 - relaxation);
  let temperature = input.initialInteriorTemperatureK;
  let radiogenicEnergyAddedJ = 0;
  let energyRadiatedJ = 0;
  const history: ThermalHistoryFrame[] = [];

  const radiogenicAt = (elapsed: number): number =>
    input.initialRadiogenicPowerW * Math.exp(-decayRate * elapsed);
  const record = (elapsed: number): void => {
    const radiogenicPowerW = radiogenicAt(elapsed);
    const coolingPowerW = heatCapacityJK *
      (temperature - input.equilibriumTemperatureK) /
      input.thermalRelaxationTimeSeconds;
    history.push(Object.freeze({
      elapsedTimeSeconds: elapsed,
      interiorTemperatureK: temperature,
      radiogenicPowerW,
      coolingPowerW,
      surfaceHeatFluxWm2: Math.max(0, coolingPowerW) / areaM2
    }));
  };
  record(0);

  for (let step = 0; step < settings.integrationSteps; step += 1) {
    const elapsed = step * dt;
    const averageRadiogenicPowerW = input.initialRadiogenicPowerW *
      Math.exp(-decayRate * elapsed) *
      (1 - Math.exp(-decayRate * dt)) / (decayRate * dt);
    const radiogenicEnergy = averageRadiogenicPowerW * dt;
    const nextTemperature = input.equilibriumTemperatureK +
      (temperature - input.equilibriumTemperatureK) * relaxation +
      (averageRadiogenicPowerW / heatCapacityJK) * sourceResponseSeconds;
    const thermalEnergyChange = heatCapacityJK * (nextTemperature - temperature);
    radiogenicEnergyAddedJ += radiogenicEnergy;
    energyRadiatedJ += radiogenicEnergy - thermalEnergyChange;
    temperature = Math.max(input.equilibriumTemperatureK, nextTemperature);
    record((step + 1) * dt);
  }

  const thermalEnergyChangeJ = heatCapacityJK *
    (temperature - input.initialInteriorTemperatureK);
  const energyConservationErrorJ = radiogenicEnergyAddedJ -
    energyRadiatedJ - thermalEnergyChangeJ;
  const finalFrame = history[history.length - 1];

  return Object.freeze({
    id: input.id,
    finalAgeIntervalSeconds: input.evolutionDurationSeconds,
    initialInteriorTemperatureK: input.initialInteriorTemperatureK,
    finalInteriorTemperatureK: temperature,
    equilibriumTemperatureK: input.equilibriumTemperatureK,
    initialRadiogenicPowerW: input.initialRadiogenicPowerW,
    finalRadiogenicPowerW: finalFrame.radiogenicPowerW,
    radiogenicEnergyAddedJ,
    energyRadiatedJ,
    thermalEnergyChangeJ,
    energyConservationErrorJ,
    finalSurfaceHeatFluxWm2: finalFrame.surfaceHeatFluxWm2,
    history: Object.freeze(history),
    integrationStepCount: settings.integrationSteps,
    caveats: Object.freeze([
      "The interior is represented as one bulk thermal reservoir; core and mantle temperatures are not independently evolved.",
      "Cooling is a calibrated first-order relaxation term, not resolved mantle convection, conduction or boundary-layer physics.",
      "Radiogenic heating is represented by one effective exponentially decaying power source, not isotope-by-isotope abundances.",
      "Tidal heating, latent heat, differentiation energy, impacts during the interval and phase transitions are omitted.",
      "The equilibrium temperature is an external lower-bound forcing; atmospheric greenhouse feedback is not coupled in this stage."
    ])
  });
}
