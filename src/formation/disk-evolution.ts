/**
 * PSFE — Stage 2: time evolution of a protoplanetary disk.
 * Conservative finite-volume radial transport; SI units throughout.
 */
import { BOLTZMANN, DISK_G, PROTON_MASS, STEFAN_BOLTZMANN, ProtoplanetaryDisk } from "./disk-model";

export interface PressureBump {
  radiusM: number;
  widthM: number;
  /** Dimensionless amplitude added to ln(P). */
  amplitude: number;
}
export interface DiskEvolutionOptions {
  photoevaporationRateKgPerSecond?: number;
  photoevaporationRadiusM?: number;
  photoevaporationLogWidth?: number;
  pressureBumps?: readonly PressureBump[];
  maximumTimeStepSeconds?: number;
  stabilityFactor?: number;
  maximumSubsteps?: number;
  initialGasSurfaceDensityKgM2?: readonly number[];
  initialDustSurfaceDensityKgM2?: readonly number[];
}
export interface DiskEvolutionSnapshot {
  elapsedTimeSeconds: number;
  gasMassKg: number;
  planetAccretedGasKg: number;
  planetesimalDustTransferredKg: number;
  planetAccretedDustKg: number;
  dustMassKg: number;
  accretedGasKg: number;
  accretedDustKg: number;
  photoevaporatedGasKg: number;
  photoevaporatedDustKg: number;
  stellarAccretionRateKgPerSecond: number;
  waterSnowLineRadiusM: number | null;
  gasRadialFluxKgPerSecond: readonly number[];
  gasSurfaceDensityKgM2: readonly number[];
  dustSurfaceDensityKgM2: readonly number[];
  temperatureK: readonly number[];
  toomreQ: readonly number[];
  pressureGradient: readonly number[];
  dustStokesNumber: readonly number[];
  dustRadialVelocityMPerSecond: readonly number[];
  gravitationallyUnstableCellCount: number;
}
export interface DiskEvolutionSummary {
  elapsedTimeSeconds: number;
  initialGasMassKg: number;
  planetAccretedGasKg: number;
  planetesimalDustTransferredKg: number;
  planetAccretedDustKg: number;
  initialDustMassKg: number;
  gasMassKg: number;
  dustMassKg: number;
  accretedGasKg: number;
  accretedDustKg: number;
  photoevaporatedGasKg: number;
  photoevaporatedDustKg: number;
  gasMassConservationErrorKg: number;
  dustMassConservationErrorKg: number;
  stellarAccretionRateKgPerSecond: number;
  waterSnowLineRadiusM: number | null;
  radialCellCount: number;
  gravitationallyUnstableCellCount: number;
}
export interface DiskGasAccretionRequest {
  id: string;
  radiusM: number;
  requestedMassKg: number;
}
export interface DiskGasAccretionAllocation {
  id: string;
  cellIndex: number;
  requestedMassKg: number;
  accretedMassKg: number;
}
export interface DiskGasAccretionResult {
  totalRequestedMassKg: number;
  totalAccretedMassKg: number;
  allocations: readonly DiskGasAccretionAllocation[];
}

export interface DiskDustAccretionRequest {
  id: string;
  cellIndex: number;
  requestedMassKg: number;
}
export interface DiskDustAccretionAllocation {
  id: string;
  cellIndex: number;
  requestedMassKg: number;
  accretedMassKg: number;
}
export interface DiskDustAccretionResult {
  totalRequestedMassKg: number;
  totalAccretedMassKg: number;
  allocations: readonly DiskDustAccretionAllocation[];
}

interface Cell {
  innerM: number;
  outerM: number;
  centreM: number;
  areaM2: number;
  widthM: number;
}
interface Fields {
  temperatureK: number[];
  soundSpeed: number[];
  viscosity: number[];
  pressureGradient: number[];
  gasFlux: number[];
  gasVelocity: number[];
  dustVelocity: number[];
  dustDiffusivity: number[];
  gasPressureVelocity: number[];
  gasViscousFactor: number[];
  toomreQ: number[];
}
const DEFAULTS = {
  photoevaporationRateKgPerSecond: 0,
  photoevaporationLogWidth: 0.35,
  maximumTimeStepSeconds: 1e12,
  stabilityFactor: 0.2,
  maximumSubsteps: 200_000
} as const;
function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be finite and positive.`);
}
function nonNegative(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0) throw new RangeError(`${name} must be finite and non-negative.`);
}
function total(values: readonly number[]): number {
  return values.reduce((sum, value) => sum + value, 0);
}
function boundedDustToGasRatio(dustSurfaceDensity: number, gasSurfaceDensity: number): number {
  if (!(dustSurfaceDensity > 0) || !(gasSurfaceDensity > 0)) return 0;
  // У пиловій домінації NSH-рівняння мають скінченну границю; обмеження
  // запобігає переповненню epsilon та невизначеним операціям Infinity/Infinity.
  return Math.min(1e100, dustSurfaceDensity / gasSurfaceDensity);
}
function frozen(values: readonly number[]): readonly number[] {
  return Object.freeze([...values]);
}

/** Solve a tridiagonal M-matrix without an explicit diffusion CFL limit. */
function solveTridiagonal(
  lower: readonly number[], diagonal: readonly number[],
  upper: readonly number[], rhs: readonly number[]
): number[] {
  const n = diagonal.length;
  const c = new Array<number>(n).fill(0);
  const d = new Array<number>(n).fill(0);
  let pivot = diagonal[0];
  if (!Number.isFinite(pivot) || pivot <= 0) throw new RangeError("Implicit disk solve has an invalid pivot.");
  c[0] = n > 1 ? upper[0] / pivot : 0;
  d[0] = rhs[0] / pivot;
  for (let i = 1; i < n; i += 1) {
    pivot = diagonal[i] - lower[i] * c[i - 1];
    if (!Number.isFinite(pivot) || pivot <= 0) throw new RangeError("Implicit disk solve lost diagonal dominance.");
    c[i] = i + 1 < n ? upper[i] / pivot : 0;
    d[i] = (rhs[i] - lower[i] * d[i - 1]) / pivot;
  }
  const result = new Array<number>(n);
  result[n - 1] = d[n - 1];
  for (let i = n - 2; i >= 0; i -= 1) result[i] = d[i] - c[i] * result[i + 1];
  const solutionScale = Math.max(1, ...result.map(value => Math.abs(value)));
  for (let i = 0; i < n; i += 1) {
    if (!Number.isFinite(result[i]) || result[i] < -solutionScale * 1e-12) {
      throw new RangeError("Implicit disk solve produced a non-physical surface density.");
    }
    if (result[i] < 0) result[i] = 0;
  }
  return result;
}

export class ProtoplanetaryDiskEvolution {
  readonly disk: ProtoplanetaryDisk;
  readonly options: Readonly<{
    photoevaporationRateKgPerSecond: number;
    photoevaporationRadiusM: number;
    photoevaporationLogWidth: number;
    maximumTimeStepSeconds: number;
    stabilityFactor: number;
    maximumSubsteps: number;
    pressureBumps: readonly PressureBump[];
  }>;
  readonly #cells: readonly Cell[];
  readonly #edges: readonly number[];
  readonly #initialGasMassKg: number;
  readonly #initialDustMassKg: number;
  #gas: number[];
  #dust: number[];
  #dustStokesNumberProfile: number[];
  #elapsed = 0;
  #accretedGas = 0;
  #accretedDust = 0;
  #windGas = 0;
  #windDust = 0;
  #planetAccretedGas = 0;
  #planetesimalDustTransferred = 0;
  #planetAccretedDust = 0;
  #accretionRate: number;

  constructor(disk: ProtoplanetaryDisk, options: DiskEvolutionOptions = {}) {
    this.disk = disk;
    const merged = { ...DEFAULTS, ...options };
    positive(merged.maximumTimeStepSeconds, "maximumTimeStepSeconds");
    positive(merged.stabilityFactor, "stabilityFactor");
    positive(merged.maximumSubsteps, "maximumSubsteps");
    nonNegative(merged.photoevaporationRateKgPerSecond, "photoevaporationRateKgPerSecond");
    positive(merged.photoevaporationLogWidth, "photoevaporationLogWidth");
    if (merged.stabilityFactor > 0.4) throw new RangeError("stabilityFactor must not exceed 0.4.");
    const windRadius = merged.photoevaporationRadiusM ?? disk.input.characteristicRadiusM;
    if (merged.photoevaporationRateKgPerSecond > 0) {
      positive(windRadius, "photoevaporationRadiusM");
      if (windRadius < disk.input.innerRadiusM || windRadius > disk.input.outerRadiusM) {
        throw new RangeError("photoevaporationRadiusM must lie inside the disk.");
      }
    }
    const bumps = (options.pressureBumps ?? []).map((bump, index) => {
      positive(bump.radiusM, `pressureBumps[${index}].radiusM`);
      positive(bump.widthM, `pressureBumps[${index}].widthM`);
      if (!Number.isFinite(bump.amplitude) || bump.amplitude < 0 || bump.amplitude > 5) {
        throw new RangeError(`pressureBumps[${index}].amplitude must be between 0 and 5.`);
      }
      if (bump.radiusM < disk.input.innerRadiusM || bump.radiusM > disk.input.outerRadiusM) {
        throw new RangeError(`pressureBumps[${index}] must lie inside the disk.`);
      }
      return Object.freeze({ ...bump });
    });
    this.options = Object.freeze({
      photoevaporationRateKgPerSecond: merged.photoevaporationRateKgPerSecond,
      photoevaporationRadiusM: windRadius,
      photoevaporationLogWidth: merged.photoevaporationLogWidth,
      maximumTimeStepSeconds: merged.maximumTimeStepSeconds,
      stabilityFactor: merged.stabilityFactor,
      maximumSubsteps: merged.maximumSubsteps,
      pressureBumps: Object.freeze(bumps)
    });
    this.#edges = disk.summary.radialGrid;
    this.#cells = Object.freeze(this.#edges.slice(0, -1).map((innerM, index) => {
      const outerM = this.#edges[index + 1];
      return Object.freeze({
        innerM, outerM, centreM: Math.sqrt(innerM * outerM),
        areaM2: Math.PI * (outerM * outerM - innerM * innerM),
        widthM: outerM - innerM
      });
    }));
    // Store annulus-averaged surface density so the finite-volume mesh starts
    // with the same integrated gas and dust masses as the continuous Stage 1 disk.
    if (options.initialDustSurfaceDensityKgM2 &&
        options.initialDustSurfaceDensityKgM2.length !== this.#cells.length) {
      throw new RangeError("initialDustSurfaceDensityKgM2 must match the radial disk grid.");
    }
    if (options.initialGasSurfaceDensityKgM2 &&
        options.initialGasSurfaceDensityKgM2.length !== this.#cells.length) {
      throw new RangeError("initialGasSurfaceDensityKgM2 must match the radial disk grid.");
    }
    this.#gas = options.initialGasSurfaceDensityKgM2
      ? options.initialGasSurfaceDensityKgM2.map((value, index) => {
          if (!Number.isFinite(value) || value <= 0) {
            throw new RangeError(`initialGasSurfaceDensityKgM2[${index}] must be finite and positive.`);
          }
          return value;
        })
      : this.#cells.map(cell => this.annulusAverage(cell.innerM, cell.outerM, "gasKgM2"));
    this.#dust = options.initialDustSurfaceDensityKgM2
      ? options.initialDustSurfaceDensityKgM2.map((value, index) => {
          if (!Number.isFinite(value) || value < 0) {
            throw new RangeError(`initialDustSurfaceDensityKgM2[${index}] must be finite and non-negative.`);
          }
          return value;
        })
      : this.#cells.map(cell => this.annulusAverage(cell.innerM, cell.outerM, "dustKgM2"));
    this.#dustStokesNumberProfile = this.#cells.map(() => disk.input.dustStokesNumber);
    this.#initialGasMassKg = this.massOf(this.#gas);
    this.#initialDustMassKg = this.massOf(this.#dust);
    this.#accretionRate = disk.input.accretionRateKgPerSecond;
  }

  get summary(): DiskEvolutionSummary {
    const gasMassKg = this.massOf(this.#gas);
    const dustMassKg = this.massOf(this.#dust);
    const fields = this.deriveFields();
    return Object.freeze({
      elapsedTimeSeconds: this.#elapsed,
      initialGasMassKg: this.#initialGasMassKg,
      initialDustMassKg: this.#initialDustMassKg,
      planetAccretedGasKg: this.#planetAccretedGas,
      planetesimalDustTransferredKg: this.#planetesimalDustTransferred,
      planetAccretedDustKg: this.#planetAccretedDust,
      gasMassKg, dustMassKg,
      accretedGasKg: this.#accretedGas,
      accretedDustKg: this.#accretedDust,
      photoevaporatedGasKg: this.#windGas,
      photoevaporatedDustKg: this.#windDust,
      gasMassConservationErrorKg: this.#initialGasMassKg - gasMassKg - this.#accretedGas - this.#windGas - this.#planetAccretedGas,
      dustMassConservationErrorKg: this.#initialDustMassKg - dustMassKg - this.#accretedDust - this.#windDust - this.#planetesimalDustTransferred - this.#planetAccretedDust,
      stellarAccretionRateKgPerSecond: this.#accretionRate,
      waterSnowLineRadiusM: this.findSnowLine(fields.temperatureK),
      radialCellCount: this.#cells.length,
      gravitationallyUnstableCellCount: fields.toomreQ.filter(value => value < 1).length
    });
  }

  snapshot(): DiskEvolutionSnapshot {
    const fields = this.deriveFields();
    return Object.freeze({
      elapsedTimeSeconds: this.#elapsed,
      gasMassKg: this.massOf(this.#gas),
      planetAccretedGasKg: this.#planetAccretedGas,
      planetesimalDustTransferredKg: this.#planetesimalDustTransferred,
      planetAccretedDustKg: this.#planetAccretedDust,
      dustMassKg: this.massOf(this.#dust),
      accretedGasKg: this.#accretedGas,
      accretedDustKg: this.#accretedDust,
      photoevaporatedGasKg: this.#windGas,
      photoevaporatedDustKg: this.#windDust,
      stellarAccretionRateKgPerSecond: this.#accretionRate,
      waterSnowLineRadiusM: this.findSnowLine(fields.temperatureK),
      gasRadialFluxKgPerSecond: frozen(fields.gasFlux),
      gasSurfaceDensityKgM2: frozen(this.#gas),
      dustSurfaceDensityKgM2: frozen(this.#dust),
      temperatureK: frozen(fields.temperatureK),
      toomreQ: frozen(fields.toomreQ),
      pressureGradient: frozen(fields.pressureGradient),
      dustStokesNumber: frozen(this.#dustStokesNumberProfile),
      dustRadialVelocityMPerSecond: frozen(fields.dustVelocity),
      gravitationallyUnstableCellCount: fields.toomreQ.filter(value => value < 1).length
    });
  }

  /**
   * Replaces the representative Stokes number per annulus after Stage 3 particle
   * growth. Subsequent disk steps use this profile for pebble drift and diffusion.
   */
  setDustStokesNumberProfile(stokesNumbers: readonly number[]): void {
    if (stokesNumbers.length !== this.#cells.length) {
      throw new RangeError("Dust Stokes profile must match the disk radial grid.");
    }
    const next = stokesNumbers.map((value, index) => {
      if (!Number.isFinite(value) || value <= 0 || value > 1) {
        throw new RangeError(`Dust Stokes profile[${index}] must be in (0, 1].`);
      }
      return value;
    });
    this.#dustStokesNumberProfile = next;
  }

  advance(durationSeconds: number): DiskEvolutionSnapshot {
    positive(durationSeconds, "durationSeconds");
    let remaining = durationSeconds;
    let steps = 0;
    while (remaining > Math.max(1e-9, durationSeconds * 1e-14)) {
      if (steps >= this.options.maximumSubsteps) {
        throw new RangeError("Disk evolution exceeded maximumSubsteps; split the requested interval.");
      }
      const fields = this.deriveFields();
      const dt = Math.min(remaining, this.options.maximumTimeStepSeconds, this.stableTimeStep(fields));
      if (!Number.isFinite(dt) || dt <= 0) throw new RangeError("Disk evolution produced an invalid timestep.");
      this.advanceOneStep(dt, fields);
      remaining -= dt;
      this.#elapsed += dt;
      steps += 1;
    }
    return this.snapshot();
  }

  /**
   * Clears the remaining nebular gas when the configured disk lifetime ends.
   * The removed gas is booked to the photoevaporated sink, preserving the
   * finite-volume gas mass ledger. Solids remain in the disk reservoir.
   */
  disperseGas(): DiskEvolutionSnapshot {
    const remainingGasKg = this.massOf(this.#gas);
    if (remainingGasKg > 0) {
      this.#gas.fill(0);
      this.#windGas += remainingGasKg;
      this.#accretionRate = 0;
    }
    return this.snapshot();
  }

  /**
   * Removes gas captured by formed embryos from the live disk reservoir.
   * Requests in the same annulus share its finite mass proportionally.
   */
  accreteGasAtRadii(
    requests: readonly DiskGasAccretionRequest[]
  ): DiskGasAccretionResult {
    const ids = new Set<string>();
    const grouped = new Map<number, { request: DiskGasAccretionRequest; index: number }[]>();
    const allocations: DiskGasAccretionAllocation[] = requests.map((request, requestIndex) => {
      if (!request.id.trim() || ids.has(request.id)) {
        throw new RangeError("Gas accretion request IDs must be non-empty and unique.");
      }
      ids.add(request.id);
      positive(request.radiusM, "gas accretion radius");
      nonNegative(request.requestedMassKg, "requested gas mass");
      if (request.radiusM < this.#edges[0] || request.radiusM > this.#edges[this.#edges.length - 1]) {
        throw new RangeError("Gas accretion radius must lie inside the disk.");
      }
      let cellIndex = this.#cells.length - 1;
      for (let index = 0; index < this.#cells.length; index += 1) {
        if (request.radiusM >= this.#cells[index].innerM &&
            request.radiusM < this.#cells[index].outerM) {
          cellIndex = index;
          break;
        }
      }
      const group = grouped.get(cellIndex) ?? [];
      group.push({ request, index: requestIndex });
      grouped.set(cellIndex, group);
      return {
        id: request.id,
        cellIndex,
        requestedMassKg: request.requestedMassKg,
        accretedMassKg: 0
      };
    });

    let totalRequestedMassKg = 0;
    let totalAccretedMassKg = 0;
    for (const [cellIndex, group] of grouped) {
      const cell = this.#cells[cellIndex];
      const availableMassKg = this.#gas[cellIndex] * cell.areaM2;
      const requestedMassKg = group.reduce((sum, item) => sum + item.request.requestedMassKg, 0);
      const acceptedMassKg = Math.min(availableMassKg, requestedMassKg);
      const acceptedFraction = requestedMassKg > 0 ? acceptedMassKg / requestedMassKg : 0;
      this.#gas[cellIndex] = (availableMassKg - acceptedMassKg) / cell.areaM2;
      for (const item of group) {
        allocations[item.index] = Object.freeze({
          ...allocations[item.index],
          accretedMassKg: item.request.requestedMassKg * acceptedFraction
        });
      }
      totalRequestedMassKg += requestedMassKg;
      totalAccretedMassKg += acceptedMassKg;
    }
    this.#planetAccretedGas += totalAccretedMassKg;
    return Object.freeze({
      totalRequestedMassKg,
      totalAccretedMassKg,
      allocations: Object.freeze(allocations)
    });
  }

  /**
   * Removes dust/pebbles from live annuli and transfers that mass to formed
   * planetary embryos. Requests in each annulus share its finite inventory.
   */
  accreteDustAtCells(
    requests: readonly DiskDustAccretionRequest[]
  ): DiskDustAccretionResult {
    return this.removeDustAtCells(requests, "planetary-accretion");
  }

  /**
   * Transfers dust into the Stage 3 planetesimal reservoir without duplicating
   * it in the live gas/dust disk.
   */
  transferDustToPlanetesimalsAtCells(
    requests: readonly DiskDustAccretionRequest[]
  ): DiskDustAccretionResult {
    return this.removeDustAtCells(requests, "planetesimals");
  }

  private removeDustAtCells(
    requests: readonly DiskDustAccretionRequest[],
    destination: "planetary-accretion" | "planetesimals"
  ): DiskDustAccretionResult {
    const ids = new Set<string>();
    const grouped = new Map<number, { request: DiskDustAccretionRequest; index: number }[]>();
    const allocations: DiskDustAccretionAllocation[] = requests.map((request, requestIndex) => {
      if (!request.id.trim() || ids.has(request.id)) {
        throw new RangeError("Dust transfer request IDs must be non-empty and unique.");
      }
      ids.add(request.id);
      if (!Number.isInteger(request.cellIndex) ||
          request.cellIndex < 0 || request.cellIndex >= this.#cells.length) {
        throw new RangeError("Dust transfer cellIndex must identify a modeled annulus.");
      }
      nonNegative(request.requestedMassKg, "requested dust mass");
      const group = grouped.get(request.cellIndex) ?? [];
      group.push({ request, index: requestIndex });
      grouped.set(request.cellIndex, group);
      return {
        id: request.id,
        cellIndex: request.cellIndex,
        requestedMassKg: request.requestedMassKg,
        accretedMassKg: 0
      };
    });

    let totalRequestedMassKg = 0;
    let totalAccretedMassKg = 0;
    for (const [cellIndex, group] of grouped) {
      const cell = this.#cells[cellIndex];
      const availableMassKg = this.#dust[cellIndex] * cell.areaM2;
      const requestedMassKg = group.reduce((sum, item) => sum + item.request.requestedMassKg, 0);
      const acceptedMassKg = Math.min(availableMassKg, requestedMassKg);
      const acceptedFraction = requestedMassKg > 0 ? acceptedMassKg / requestedMassKg : 0;
      this.#dust[cellIndex] = (availableMassKg - acceptedMassKg) / cell.areaM2;
      for (const item of group) {
        allocations[item.index] = Object.freeze({
          ...allocations[item.index],
          accretedMassKg: item.request.requestedMassKg * acceptedFraction
        });
      }
      totalRequestedMassKg += requestedMassKg;
      totalAccretedMassKg += acceptedMassKg;
    }
    if (destination === "planetary-accretion") {
      this.#planetAccretedDust += totalAccretedMassKg;
    } else {
      this.#planetesimalDustTransferred += totalAccretedMassKg;
    }
    return Object.freeze({
      totalRequestedMassKg,
      totalAccretedMassKg,
      allocations: Object.freeze(allocations)
    });
  }

  private massOf(surfaceDensity: readonly number[]): number {
    return surfaceDensity.reduce((mass, sigma, index) => mass + sigma * this.#cells[index].areaM2, 0);
  }
  private annulusAverage(innerM: number, outerM: number, component: "gasKgM2" | "dustKgM2"): number {
    const middleM = 0.5 * (innerM + outerM);
    const inner = this.disk.surfaceDensityAt(innerM)[component] * innerM;
    const middle = this.disk.surfaceDensityAt(middleM)[component] * middleM;
    const outer = this.disk.surfaceDensityAt(outerM)[component] * outerM;
    const integratedMass = 2 * Math.PI * (outerM - innerM) * (inner + 4 * middle + outer) / 6;
    const annulusArea = Math.PI * (outerM * outerM - innerM * innerM);
    return integratedMass / annulusArea;
  }

  private deriveFields(): Fields {
    const n = this.#cells.length;
    const temperatureK = new Array<number>(n);
    const soundSpeed = new Array<number>(n);
    const viscosity = new Array<number>(n);
    const pressure = new Array<number>(n);
    const pressureGradient = new Array<number>(n);
    const gasFlux = new Array<number>(n + 1).fill(0);
    const gasVelocity = new Array<number>(n);
    const dustVelocity = new Array<number>(n);
    const dustDiffusivity = new Array<number>(n);
    const gasPressureVelocity = new Array<number>(n);
    const gasViscousFactor = new Array<number>(n);
    const toomreQ = new Array<number>(n);
    const input = this.disk.input;
    const mu = input.meanMolecularWeight * PROTON_MASS;

    for (let i = 0; i < n; i += 1) {
      const radius = this.#cells[i].centreM;
      const initialState = this.disk.stateAt(radius);
      const irradiationT4 = Math.pow(initialState.irradiationTemperatureK, 4);
      const boundary = Math.max(0, 1 - Math.sqrt(input.stellarRadiusM / radius));
      const viscousT4 = this.#accretionRate > 0
        ? 3 * DISK_G * input.stellarMassKg * this.#accretionRate * boundary /
          (8 * Math.PI * STEFAN_BOLTZMANN * Math.pow(radius, 3))
        : 0;
      temperatureK[i] = Math.pow(irradiationT4 + viscousT4, 0.25);
      soundSpeed[i] = Math.sqrt(BOLTZMANN * temperatureK[i] / mu);
      const omega = Math.sqrt(DISK_G * input.stellarMassKg / Math.pow(radius, 3));
      const scaleHeight = soundSpeed[i] / omega;
      viscosity[i] = input.alphaViscosity * soundSpeed[i] * scaleHeight;
      pressure[i] = this.#gas[i] * soundSpeed[i] * omega / Math.sqrt(2 * Math.PI);
      toomreQ[i] = this.#gas[i] > 0
        ? soundSpeed[i] * omega / (Math.PI * DISK_G * this.#gas[i])
        : Number.MAX_VALUE; // Finite archive-safe representation of the gas-free limit.
    }

    for (let i = 0; i < n; i += 1) {
      const left = Math.max(0, i - 1), right = Math.min(n - 1, i + 1);
      pressureGradient[i] = left === right ? 0 :
        (Math.log(Math.max(pressure[right], 1e-300)) - Math.log(Math.max(pressure[left], 1e-300))) /
        (Math.log(this.#cells[right].centreM) - Math.log(this.#cells[left].centreM));
      for (const bump of this.options.pressureBumps) {
        const delta = this.#cells[i].centreM - bump.radiusM;
        pressureGradient[i] += -bump.amplitude * delta / (bump.widthM * bump.widthM) *
          this.#cells[i].centreM * Math.exp(-0.5 * Math.pow(delta / bump.widthM, 2));
      }
    }

    const torque = viscosity.map((nu, i) => nu * this.#gas[i] * Math.sqrt(this.#cells[i].centreM));
    const first = this.#cells[0];
    gasFlux[0] = 6 * Math.PI * Math.sqrt(first.innerM) * torque[0] /
      Math.max(first.centreM - input.stellarRadiusM, first.widthM * 0.25);
    for (let edge = 1; edge < n; edge += 1) {
      const left = this.#cells[edge - 1], right = this.#cells[edge];
      gasFlux[edge] = 6 * Math.PI * Math.sqrt(this.#edges[edge]) *
        (torque[edge] - torque[edge - 1]) / (right.centreM - left.centreM);
    }
    gasFlux[n] = 0;

    // Nakagawa-Sekiya-Hayashi single-size two-fluid equilibrium closure.
    // Dust drag feeds back on gas radial motion; the eps -> 0 limit recovers
    // the passive-dust drift law used by the previous model.
    for (let i = 0; i < n; i += 1) {
      const radius = this.#cells[i].centreM;
      const meanFlux = 0.5 * (gasFlux[i] + gasFlux[i + 1]);
      const rawViscousGasVelocity = this.#gas[i] > 0
        ? -meanFlux / (2 * Math.PI * radius * this.#gas[i]) : 0;
      // Thin-disk radial inflow is subsonic. In nearly empty annuli the
      // flux-to-density quotient can overflow even though the transported
      // mass is vanishingly small; cap the characteristic velocity at c_s.
      // Face fluxes remain conservative and the donor-cell limiter books all
      // transferred mass, while the CFL estimate stays finite and positive.
      const viscousGasVelocity = Number.isFinite(rawViscousGasVelocity)
        ? Math.max(-soundSpeed[i], Math.min(soundSpeed[i], rawViscousGasVelocity))
        : -Math.sign(meanFlux) * soundSpeed[i];
      const st = this.#dustStokesNumberProfile[i];
      const vK = Math.sqrt(DISK_G * input.stellarMassKg / radius);
      const eta = -0.5 * Math.pow(soundSpeed[i] / vK, 2) * pressureGradient[i];
      const epsilon = boundedDustToGasRatio(this.#dust[i], this.#gas[i]);
      const denominator = (1 + epsilon) ** 2 + st * st;
      const viscousFactor = (1 + epsilon + st * st) / denominator;
      const pressureGasVelocity = 2 * epsilon * st * eta * vK / denominator;
      const rawGasVelocity = viscousFactor * viscousGasVelocity + pressureGasVelocity;
      const rawDustVelocity = ((1 + epsilon) * viscousGasVelocity -
        2 * st * eta * vK) / denominator;
      gasViscousFactor[i] = viscousFactor;
      gasPressureVelocity[i] = Number.isFinite(pressureGasVelocity)
        ? Math.max(-soundSpeed[i], Math.min(soundSpeed[i], pressureGasVelocity))
        : -Math.sign(eta) * soundSpeed[i];
      // The pressure-gradient estimate uses a logarithmic floor in depleted
      // annuli. Across a gas cavity this can create an artificial, enormous
      // eta*vK drift even when the actual dust mass is negligible. Keep both
      // fluids within the local isothermal signal speed; this is a numerical
      // admissibility bound, not a substitute for resolving a shock/front.
      gasVelocity[i] = Number.isFinite(rawGasVelocity)
        ? Math.max(-soundSpeed[i], Math.min(soundSpeed[i], rawGasVelocity))
        : -Math.sign(meanFlux) * soundSpeed[i];
      dustVelocity[i] = Number.isFinite(rawDustVelocity)
        ? Math.max(-soundSpeed[i], Math.min(soundSpeed[i], rawDustVelocity))
        : -Math.sign(eta) * soundSpeed[i];
      dustDiffusivity[i] = viscosity[i] / (1 + st * st);
    }
    // Rebuild conservative face fluxes from the back-reacted gas velocity.
    // The stellar inner boundary is absorbing: never inject mass from the star
    // back into the disk when the drag closure produces outward radial motion.
    gasFlux[0] = Math.max(0, -2 * Math.PI * this.#edges[0] * this.#gas[0] * gasVelocity[0]);
    for (let edge = 1; edge < n; edge += 1) {
      const radius = this.#edges[edge];
      const massVelocity = 0.5 * (
        this.#gas[edge - 1] * gasVelocity[edge - 1] +
        this.#gas[edge] * gasVelocity[edge]
      );
      gasFlux[edge] = -2 * Math.PI * radius * massVelocity;
    }
    gasFlux[n] = 0;
    return {
      temperatureK, soundSpeed, viscosity, pressureGradient, gasFlux,
      gasVelocity, dustVelocity, dustDiffusivity, gasPressureVelocity,
      gasViscousFactor, toomreQ
    };
  }

  private stableTimeStep(fields: Fields): number {
    let limit = this.options.maximumTimeStepSeconds;
    for (let i = 0; i < this.#cells.length; i += 1) {
      const cell = this.#cells[i];
      // Viscous and dust diffusion are implicit; only explicit advection is CFL-limited.
      const speed = Math.max(
        Math.abs(fields.gasPressureVelocity[i]),
        Math.abs(fields.dustVelocity[i])
      );
      // First-order upwind transport with the positivity-preserving face limiter
      // remains monotone below CFL=1; 0.8 avoids excessive subcycling while
      // retaining a safety margin for the coupled gas/dust advection.
      if (speed > 0) limit = Math.min(limit, 0.8 * cell.widthM / speed);
    }
    const rate = this.options.photoevaporationRateKgPerSecond;
    if (rate > 0) {
      const weights = this.windWeights(), weightSum = total(weights);
      for (let i = 0; i < this.#cells.length; i += 1) {
        const localRate = rate * weights[i] / weightSum;
        const mass = this.#gas[i] * this.#cells[i].areaM2;
        if (localRate > 0 && mass > 0) limit = Math.min(limit, 0.1 * mass / localRate);
      }
    }
    return limit;
  }

  private windWeights(): number[] {
    const radius = this.options.photoevaporationRadiusM;
    const width = this.options.photoevaporationLogWidth;
    return this.#cells.map(cell =>
      Math.exp(-0.5 * Math.pow(Math.log(cell.centreM / radius) / width, 2)) * cell.areaM2
    );
  }

  /** Backward-Euler finite-volume solve for viscous angular-momentum transport. */
  private advanceGasViscosityImplicit(dt: number, fields: Fields): number {
    const n = this.#cells.length;
    const lower = new Array<number>(n).fill(0);
    const diagonal = new Array<number>(n);
    const upper = new Array<number>(n).fill(0);
    const rhs = new Array<number>(n);
    const b = this.#cells.map((cell, i) => fields.viscosity[i] * Math.sqrt(cell.centreM));
    const face = new Array<number>(n + 1).fill(0);
    for (let edge = 1; edge < n; edge += 1) {
      const left = this.#cells[edge - 1], right = this.#cells[edge];
      const factor = 0.5 * (fields.gasViscousFactor[edge - 1] + fields.gasViscousFactor[edge]);
      face[edge] = 6 * Math.PI * Math.sqrt(this.#edges[edge]) * factor /
        (right.centreM - left.centreM);
    }
    const first = this.#cells[0];
    const innerDistance = Math.max(first.centreM - this.disk.input.stellarRadiusM, first.widthM * 0.25);
    face[0] = 6 * Math.PI * Math.sqrt(first.innerM) * fields.gasViscousFactor[0] / innerDistance;
    for (let i = 0; i < n; i += 1) {
      const cell = this.#cells[i], left = face[i], right = face[i + 1];
      diagonal[i] = cell.areaM2 + dt * (left + right) * b[i];
      if (i > 0) lower[i] = -dt * left * b[i - 1];
      if (i + 1 < n) upper[i] = -dt * right * b[i + 1];
      rhs[i] = this.#gas[i] * cell.areaM2;
    }
    const next = solveTridiagonal(lower, diagonal, upper, rhs);
    const accretedMassKg = dt * face[0] * b[0] * next[0];
    this.#gas = next;
    return accretedMassKg;
  }

  /** Implicit diffusion of dust-to-gas ratio with zero-flux radial boundaries. */
  private advanceDustDiffusionImplicit(dt: number, fields: Fields): void {
    const n = this.#cells.length;
    const lower = new Array<number>(n).fill(0);
    const diagonal = new Array<number>(n);
    const upper = new Array<number>(n).fill(0);
    const rhs = new Array<number>(n);
    const gas = this.#gas.map(value => Math.max(value, 1e-100));
    const face = new Array<number>(n + 1).fill(0);
    for (let edge = 1; edge < n; edge += 1) {
      const left = this.#cells[edge - 1], right = this.#cells[edge];
      const diffusivity = 0.5 * (fields.dustDiffusivity[edge - 1] + fields.dustDiffusivity[edge]);
      const gasSigma = 0.5 * (gas[edge - 1] + gas[edge]);
      face[edge] = 2 * Math.PI * this.#edges[edge] * diffusivity * gasSigma /
        (right.centreM - left.centreM);
    }
    for (let i = 0; i < n; i += 1) {
      const cell = this.#cells[i], left = face[i], right = face[i + 1];
      diagonal[i] = cell.areaM2 + dt * (left + right) / gas[i];
      if (i > 0) lower[i] = -dt * left / gas[i - 1];
      if (i + 1 < n) upper[i] = -dt * right / gas[i + 1];
      rhs[i] = this.#dust[i] * cell.areaM2;
    }
    this.#dust = solveTridiagonal(lower, diagonal, upper, rhs);
  }

  private advanceOneStep(dt: number, fields: Fields): void {
    const n = this.#cells.length;
    const viscousAccretedGasKg = this.advanceGasViscosityImplicit(dt, fields);
    this.advanceDustDiffusionImplicit(dt, fields);
    const gasFlux = new Array<number>(n + 1).fill(0);
    const dustFlux = new Array<number>(n + 1).fill(0);
    for (let edge = 1; edge < n; edge += 1) {
      const left = edge - 1, right = edge, radius = this.#edges[edge];
      const dustVelocity = 0.5 * (fields.dustVelocity[left] + fields.dustVelocity[right]);
      const upstreamDust = dustVelocity < 0 ? this.#dust[right] : this.#dust[left];
      dustFlux[edge] = -2 * Math.PI * radius * dustVelocity * upstreamDust;
      const gasVelocity = 0.5 * (fields.gasPressureVelocity[left] + fields.gasPressureVelocity[right]);
      const upstreamGas = gasVelocity < 0 ? this.#gas[right] : this.#gas[left];
      gasFlux[edge] = -2 * Math.PI * radius * gasVelocity * upstreamGas;
    }
    const innerVelocity = fields.gasPressureVelocity[0];
    gasFlux[0] = innerVelocity < 0
      ? -2 * Math.PI * this.#edges[0] * innerVelocity * this.#gas[0] : 0;
    dustFlux[0] = (viscousAccretedGasKg / dt + gasFlux[0]) *
      boundedDustToGasRatio(this.#dust[0], this.#gas[0]);
    dustFlux[n] = 0;

    // Positivity-preserving conservative flux limiter. Scale only outgoing
    // face fluxes when a timestep would remove more mass than a donor annulus
    // contains. This prevents clipping from silently destroying gas or dust.
    const limitOutgoing = (flux: number[], surfaceDensity: readonly number[]): void => {
      const outgoing = new Array<number>(n).fill(0);
      for (let i = 0; i < n; i += 1) {
        outgoing[i] += Math.max(0, flux[i]);
        outgoing[i] += Math.max(0, -flux[i + 1]);
      }
      const factors = outgoing.map((rate, i) => rate > 0
        ? Math.min(1, surfaceDensity[i] * this.#cells[i].areaM2 / (dt * rate))
        : 1);
      if (flux[0] < 0) flux[0] = 0;
      else flux[0] *= factors[0];
      for (let edge = 1; edge < n; edge += 1) {
        flux[edge] *= flux[edge] >= 0 ? factors[edge] : factors[edge - 1];
      }
      if (flux[n] > 0) flux[n] = 0;
      else flux[n] *= factors[n - 1];
    };
    limitOutgoing(gasFlux, this.#gas);
    limitOutgoing(dustFlux, this.#dust);

    const weights = this.windWeights(), weightSum = total(weights);
    const nextGas = new Array<number>(n), nextDust = new Array<number>(n);
    let accretedGas = 0, accretedDust = 0, windGas = 0, windDust = 0;
    for (let i = 0; i < n; i += 1) {
      const cell = this.#cells[i];
      const gasMass = this.#gas[i] * cell.areaM2;
      const dustMass = this.#dust[i] * cell.areaM2;
      const gasTransport = (gasFlux[i + 1] - gasFlux[i]) * dt;
      const dustTransport = (dustFlux[i + 1] - dustFlux[i]) * dt;
      const requestedWind = weightSum > 0
        ? this.options.photoevaporationRateKgPerSecond * weights[i] / weightSum * dt : 0;
      const availableGas = Math.max(0, gasMass + gasTransport);
      const windLossGas = Math.min(availableGas, requestedWind);
      const dustGasRatio = boundedDustToGasRatio(dustMass, gasMass);
      const windLossDust = Math.min(Math.max(0, dustMass + dustTransport), windLossGas * dustGasRatio);
      nextGas[i] = Math.max(0, gasMass + gasTransport - windLossGas) / cell.areaM2;
      nextDust[i] = Math.max(0, dustMass + dustTransport - windLossDust) / cell.areaM2;
      windGas += windLossGas;
      windDust += windLossDust;
    }
    accretedGas = viscousAccretedGasKg + gasFlux[0] * dt;
    accretedDust = dustFlux[0] * dt;
    this.#gas = nextGas;
    this.#dust = nextDust;
    this.#accretedGas += accretedGas;
    this.#accretedDust += accretedDust;
    this.#windGas += windGas;
    this.#windDust += windDust;
    this.#accretionRate = accretedGas / dt;
  }

  private findSnowLine(temperature: readonly number[]): number | null {
    const target = this.disk.input.waterCondensationTemperatureK;
    for (let i = 0; i < temperature.length - 1; i += 1) {
      if (temperature[i] >= target && temperature[i + 1] < target) {
        const inner = this.#cells[i].centreM, outer = this.#cells[i + 1].centreM;
        const fraction = (target - temperature[i]) / (temperature[i + 1] - temperature[i]);
        return inner * Math.pow(outer / inner, fraction);
      }
    }
    return null;
  }
}
