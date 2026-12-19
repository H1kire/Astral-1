/**
 * PSFE H2 — vertically integrated, compressible 2-D polar gas hydrodynamics.
 *
 * Conservative state: [Sigma, Sigma*vr, Sigma*vphi, E].
 * Finite-volume Rusanov fluxes on an annular (r,phi) mesh; periodic azimuth,
 * transmissive radial boundaries, stellar gravity and ideal-gas closure.
 * SI units throughout. This is a genuine 2-D Euler solver, not yet the
 * viscous/radiative/dust-complete final disk model (those are H3/H4).
 */
import { DISK_G } from "./disk-model";

export interface PolarHydroConfig {
  radialCells: number;
  azimuthalCells: number;
  innerRadiusM: number;
  outerRadiusM: number;
  stellarMassKg: number;
  adiabaticIndex?: number;
  cfl?: number;
  densityFloorKgM2?: number;
  pressureFloorPa?: number;
  maximumTimeStepSeconds?: number;
  /** Shakura-Sunyaev alpha; angular-momentum transport uses the thin-disk shear stress. */
  alphaViscosity?: number;
  /** Cooling time in local inverse orbital frequencies: t_cool = beta / Omega. */
  coolingTimeOrbits?: number;
  irradiationTemperatureK?: number;
  irradiationTemperatureProfileK?: readonly number[];
  dustStokesNumber?: number;
  gasToDustRatio?: number;
}
export interface PolarHydroInitialState {
  surfaceDensityKgM2: number;
  radialVelocityMPerSecond?: number;
  azimuthalVelocityMPerSecond?: number;
  temperatureK: number;
  meanMolecularWeight?: number;
  surfaceDensityProfileKgM2?: readonly number[];
  temperatureProfileK?: readonly number[];
  radialVelocityProfileMPerSecond?: readonly number[];
  azimuthalVelocityProfileMPerSecond?: readonly number[];
  dustSurfaceDensityProfileKgM2?: readonly number[];
  dustRadialVelocityProfileMPerSecond?: readonly number[];
  dustAzimuthalVelocityProfileMPerSecond?: readonly number[];
}
export interface PolarHydroDiagnostics {
  elapsedTimeSeconds: number;
  gasMassKg: number;
  initialGasMassKg: number;
  innerBoundaryMassLossKg: number;
  outerBoundaryMassLossKg: number;
  massConservationErrorKg: number;
  totalEnergyJ: number;
  initialTotalEnergyJ: number;
  innerBoundaryEnergyLossJ: number;
  outerBoundaryEnergyLossJ: number;
  stellarGravityWorkJ: number;
  energyBudgetResidualJ: number;
  minimumSurfaceDensityKgM2: number;
  minimumPressurePa: number;
  maximumMachNumber: number;
  radialCells: number;
  azimuthalCells: number;
  dustMassKg: number;
  initialDustMassKg: number;
  dustMassConservationErrorKg: number;
  innerDustBoundaryMassLossKg: number;
  outerDustBoundaryMassLossKg: number;
  maximumDustToGasRatio: number;
  viscousHeatingEnergyJ: number;
  radiatedEnergyJ: number;
  dragDissipationEnergyJ: number;
  dragEnergyTransferToGasJ: number;
  /** Number of adaptive integration substeps used by the most recent advance call. */
  substeps: number;
}
type State = [number, number, number, number];
type DustState = [number, number, number];
interface Primitive { rho: number; vr: number; vp: number; pressure: number; energy: number; sound: number; }
const KB = 1.380649e-23;
const MP = 1.67262192369e-27;
const SQRT2PI = Math.sqrt(2 * Math.PI);

function finitePositive(value: number, label: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${label} must be finite and positive.`);
}
function minmod(a: number, b: number): number {
  return a * b <= 0 ? 0 : Math.sign(a) * Math.min(Math.abs(a), Math.abs(b));
}

export class PolarProtoplanetaryHydro {
  readonly config: Readonly<Required<PolarHydroConfig>>;
  readonly radialEdgesM: readonly number[];
  readonly azimuthalEdgesRad: readonly number[];
  readonly radialCentresM: readonly number[];
  readonly azimuthalCentresRad: readonly number[];
  readonly #areas: Float64Array;
  #state: State[];
  #elapsed = 0;
  #initialMass = 0;
  #initialTotalEnergy = 0;
  #innerEnergyLoss = 0;
  #outerEnergyLoss = 0;
  #stellarGravityWork = 0;
  #innerLoss = 0;
  #outerLoss = 0;
  readonly #meanMolecularWeight: number;
  #dustState: DustState[];
  #initialDustMass = 0;
  #innerDustLoss = 0;
  #outerDustLoss = 0;
  #viscousHeatingEnergy = 0;
  #radiatedEnergy = 0;
  #dragDissipationEnergy = 0;
  #dragEnergyTransferToGas = 0;
  #lastSubsteps = 0;

  constructor(config: PolarHydroConfig, initial: PolarHydroInitialState) {
    finitePositive(config.radialCells, "radialCells");
    finitePositive(config.azimuthalCells, "azimuthalCells");
    if (!Number.isInteger(config.radialCells) || config.radialCells < 4) throw new RangeError("radialCells must be an integer >= 4.");
    if (!Number.isInteger(config.azimuthalCells) || config.azimuthalCells < 4) throw new RangeError("azimuthalCells must be an integer >= 4.");
    finitePositive(config.innerRadiusM, "innerRadiusM");
    finitePositive(config.outerRadiusM, "outerRadiusM");
    finitePositive(config.stellarMassKg, "stellarMassKg");
    if (config.outerRadiusM <= config.innerRadiusM) throw new RangeError("outerRadiusM must exceed innerRadiusM.");
    const gamma = config.adiabaticIndex ?? 1.4;
    const cfl = config.cfl ?? 0.35;
    const densityFloor = config.densityFloorKgM2 ?? 1e-12;
    const pressureFloor = config.pressureFloorPa ?? 1e-12;
    const maxDt = config.maximumTimeStepSeconds ?? Number.MAX_VALUE;
    const alpha = config.alphaViscosity ?? 0;
    const coolingBeta = config.coolingTimeOrbits ?? 1;
    const irradiationTemperature = config.irradiationTemperatureK ?? 10;
    const stokes = config.dustStokesNumber ?? 0.01;
    const gasToDustRatio = config.gasToDustRatio ?? 100;
    const irradiationProfile = config.irradiationTemperatureProfileK ?? [];
    if (irradiationProfile.length !== 0 && irradiationProfile.length !== config.radialCells) {
      throw new RangeError("irradiationTemperatureProfileK must match radialCells.");
    }
    irradiationProfile.forEach((value, index) => finitePositive(value, `irradiationTemperatureProfileK[${index}]`));
    if (!Number.isFinite(alpha) || alpha < 0 || alpha > 1) throw new RangeError("alphaViscosity must be in [0, 1].");
    finitePositive(coolingBeta, "coolingTimeOrbits");
    finitePositive(irradiationTemperature, "irradiationTemperatureK");
    if (!Number.isFinite(stokes) || stokes <= 0 || stokes > 1) throw new RangeError("dustStokesNumber must be in (0, 1].");
    finitePositive(gasToDustRatio, "gasToDustRatio");
    if (!(gamma > 1 && gamma <= 2)) throw new RangeError("adiabaticIndex must be in (1, 2].");
    if (!(cfl > 0 && cfl <= 0.45)) throw new RangeError("cfl must be in (0, 0.45].");
    finitePositive(densityFloor, "densityFloorKgM2");
    finitePositive(pressureFloor, "pressureFloorPa");
    finitePositive(maxDt, "maximumTimeStepSeconds");
    finitePositive(initial.surfaceDensityKgM2, "initial.surfaceDensityKgM2");
    finitePositive(initial.temperatureK, "initial.temperatureK");
    const mu = initial.meanMolecularWeight ?? 2.34;
    finitePositive(mu, "meanMolecularWeight");
    this.#meanMolecularWeight = mu;
    for (const [name, profile] of [[ "surfaceDensityProfileKgM2", initial.surfaceDensityProfileKgM2 ], [ "temperatureProfileK", initial.temperatureProfileK ], [ "radialVelocityProfileMPerSecond", initial.radialVelocityProfileMPerSecond ], [ "azimuthalVelocityProfileMPerSecond", initial.azimuthalVelocityProfileMPerSecond ], [ "dustSurfaceDensityProfileKgM2", initial.dustSurfaceDensityProfileKgM2 ], [ "dustRadialVelocityProfileMPerSecond", initial.dustRadialVelocityProfileMPerSecond ], [ "dustAzimuthalVelocityProfileMPerSecond", initial.dustAzimuthalVelocityProfileMPerSecond ]] as const) {
      if (profile && profile.length !== config.radialCells) throw new RangeError(String(name) + " must match radialCells.");
      if (profile) profile.forEach((value, index) => {
        if (!Number.isFinite(value) || ((name === "surfaceDensityProfileKgM2" || name === "temperatureProfileK") && value <= 0) ||
            (name === "dustSurfaceDensityProfileKgM2" && value < 0)) throw new RangeError(String(name) + "[" + index + "] has an invalid value.");
      });
    }
    this.config = Object.freeze({
      radialCells: config.radialCells, azimuthalCells: config.azimuthalCells,
      innerRadiusM: config.innerRadiusM, outerRadiusM: config.outerRadiusM,
      stellarMassKg: config.stellarMassKg, adiabaticIndex: gamma, cfl,
      densityFloorKgM2: densityFloor, pressureFloorPa: pressureFloor,
      maximumTimeStepSeconds: maxDt, alphaViscosity: alpha,
      coolingTimeOrbits: coolingBeta, irradiationTemperatureK: irradiationTemperature,
      dustStokesNumber: stokes, gasToDustRatio,
      irradiationTemperatureProfileK: Object.freeze(irradiationProfile.length
        ? [...irradiationProfile] : Array.from({ length: config.radialCells }, () => irradiationTemperature))
    });
    const nr = this.config.radialCells, np = this.config.azimuthalCells;
    const radialEdges = Array.from({ length: nr + 1 }, (_, i) =>
      this.config.innerRadiusM * Math.pow(this.config.outerRadiusM / this.config.innerRadiusM, i / nr));
    const phiEdges = Array.from({ length: np + 1 }, (_, i) => 2 * Math.PI * i / np);
    this.radialEdgesM = Object.freeze(radialEdges);
    this.azimuthalEdgesRad = Object.freeze(phiEdges);
    this.radialCentresM = Object.freeze(radialEdges.slice(0, -1).map((r, i) => Math.sqrt(r * radialEdges[i + 1])));
    this.azimuthalCentresRad = Object.freeze(phiEdges.slice(0, -1).map((p, i) => 0.5 * (p + phiEdges[i + 1])));
    this.#areas = new Float64Array(nr * np);
    this.#state = new Array<State>(nr * np);
    this.#dustState = new Array<DustState>(nr * np);
    const vr = initial.radialVelocityMPerSecond ?? 0;
    const vp = initial.azimuthalVelocityMPerSecond ?? 0;

    for (let i = 0; i < nr; i++) {
      const area = 0.5 * (radialEdges[i + 1] ** 2 - radialEdges[i] ** 2) * (2 * Math.PI / np);
      for (let j = 0; j < np; j++) {
        const k = this.index(i, j);
        this.#areas[k] = area;
        const sigma = initial.surfaceDensityProfileKgM2?.[i] ?? initial.surfaceDensityKgM2;
        const temperature = initial.temperatureProfileK?.[i] ?? initial.temperatureK;
        const cellVr = initial.radialVelocityProfileMPerSecond?.[i] ?? vr;
        const cellVp = initial.azimuthalVelocityProfileMPerSecond?.[i] ?? vp;
        const pressure = sigma * KB * temperature / (mu * MP);
        const kinetic = 0.5 * sigma * (cellVr * cellVr + cellVp * cellVp);
        const internal = pressure / (gamma - 1);
        this.#state[k] = [sigma, sigma * cellVr, sigma * cellVp, internal + kinetic];
        const dustSigma = initial.dustSurfaceDensityProfileKgM2?.[i] ?? sigma / gasToDustRatio;
        if (!Number.isFinite(dustSigma) || dustSigma < 0) {
          throw new RangeError("dustSurfaceDensityProfileKgM2 must contain finite non-negative values.");
        }
        const dustVr = initial.dustRadialVelocityProfileMPerSecond?.[i] ?? cellVr;
        const dustVp = initial.dustAzimuthalVelocityProfileMPerSecond?.[i] ?? cellVp;
        if (!Number.isFinite(dustVr) || !Number.isFinite(dustVp)) {
          throw new RangeError("Dust velocity profiles must contain finite values.");
        }
        this.#dustState[k] = [dustSigma, dustSigma * dustVr, dustSigma * dustVp];
      }
    }
    this.#initialMass = this.mass();
    this.#initialDustMass = this.dustMass();
    this.#initialTotalEnergy = this.gasTotalEnergy();
  }

  get diagnostics(): PolarHydroDiagnostics {
    let minRho = Number.POSITIVE_INFINITY, minP = Number.POSITIVE_INFINITY, maxMach = 0, energy = 0;
    for (let k = 0; k < this.#state.length; k++) {
      const q = this.primitive(this.#state[k]);
      minRho = Math.min(minRho, q.rho);
      minP = Math.min(minP, q.pressure);
      maxMach = Math.max(maxMach, Math.hypot(q.vr, q.vp) / q.sound);
      energy += q.energy * this.#areas[k];
    }
    const gasMassKg = this.mass();
    return Object.freeze({
      elapsedTimeSeconds: this.#elapsed, gasMassKg, initialGasMassKg: this.#initialMass,
      innerBoundaryMassLossKg: this.#innerLoss, outerBoundaryMassLossKg: this.#outerLoss,
      massConservationErrorKg: this.#initialMass - gasMassKg - this.#innerLoss - this.#outerLoss,
      totalEnergyJ: energy, initialTotalEnergyJ: this.#initialTotalEnergy,
      innerBoundaryEnergyLossJ: this.#innerEnergyLoss, outerBoundaryEnergyLossJ: this.#outerEnergyLoss,
      stellarGravityWorkJ: this.#stellarGravityWork,
      energyBudgetResidualJ: energy - this.#initialTotalEnergy + this.#innerEnergyLoss + this.#outerEnergyLoss +
        this.#radiatedEnergy - this.#stellarGravityWork - this.#dragEnergyTransferToGas,
      dragEnergyTransferToGasJ: this.#dragEnergyTransferToGas,
      minimumSurfaceDensityKgM2: minRho, minimumPressurePa: minP,
      maximumMachNumber: maxMach, radialCells: this.config.radialCells,
      azimuthalCells: this.config.azimuthalCells,
      dustMassKg: this.dustMass(), initialDustMassKg: this.#initialDustMass,
      dustMassConservationErrorKg: this.#initialDustMass - this.dustMass() - this.#innerDustLoss - this.#outerDustLoss,
      innerDustBoundaryMassLossKg: this.#innerDustLoss, outerDustBoundaryMassLossKg: this.#outerDustLoss,
      maximumDustToGasRatio: this.maximumDustToGasRatio(),
      viscousHeatingEnergyJ: this.#viscousHeatingEnergy,
      radiatedEnergyJ: this.#radiatedEnergy, dragDissipationEnergyJ: this.#dragDissipationEnergy,
      substeps: this.#lastSubsteps
    });
  }

  cell(i: number, j: number): Readonly<{ surfaceDensityKgM2: number; radialVelocityMPerSecond: number; azimuthalVelocityMPerSecond: number; pressurePa: number; temperatureK: number }> {
    if (!Number.isInteger(i) || i < 0 || i >= this.config.radialCells ||
        !Number.isInteger(j) || j < 0 || j >= this.config.azimuthalCells) throw new RangeError("Cell index is outside the mesh.");
    const p = this.primitive(this.#state[this.index(i, j)]);
    return Object.freeze({ surfaceDensityKgM2: p.rho, radialVelocityMPerSecond: p.vr,
      azimuthalVelocityMPerSecond: p.vp, pressurePa: p.pressure,
      temperatureK: p.pressure / p.rho * (this.#meanMolecularWeight * MP) / KB });
  }

  radialAverageDustSurfaceDensityKgM2(): readonly number[] {
    const result: number[] = [];
    for (let i = 0; i < this.config.radialCells; i++) {
      let weighted = 0;
      for (let j = 0; j < this.config.azimuthalCells; j++) weighted += this.#dustState[this.index(i, j)][0];
      result.push(weighted / this.config.azimuthalCells);
    }
    return Object.freeze(result);
  }

  radialAverageSurfaceDensityKgM2(): readonly number[] {
    const result: number[] = [];
    for (let i = 0; i < this.config.radialCells; i++) {
      let weighted = 0;
      for (let j = 0; j < this.config.azimuthalCells; j++) weighted += this.#state[this.index(i, j)][0];
      result.push(weighted / this.config.azimuthalCells);
    }
    return Object.freeze(result);
  }

  advance(durationSeconds: number): PolarHydroDiagnostics {
    finitePositive(durationSeconds, "durationSeconds");
    let remaining = durationSeconds;
    let steps = 0;
    while (remaining > Math.max(1e-12, durationSeconds * 1e-13)) {
      if (++steps > 2_000_000) throw new RangeError("Hydrodynamic integration exceeded the substep safety limit.");
      const dt = Math.min(remaining, this.config.maximumTimeStepSeconds, this.stableTimeStep());
      if (!Number.isFinite(dt) || dt <= 0) throw new RangeError("Hydrodynamic solver produced an invalid timestep.");
      this.step(dt);
      this.#elapsed += dt;
      remaining -= dt;
    }
    this.#lastSubsteps = steps;
    return this.diagnostics;
  }

  private index(i: number, j: number): number { return i * this.config.azimuthalCells + j; }
  private dustMass(): number {
    let sum = 0;
    for (let k = 0; k < this.#dustState.length; k++) sum += this.#dustState[k][0] * this.#areas[k];
    return sum;
  }
  private maximumDustToGasRatio(): number {
    let maximum = 0;
    for (let k = 0; k < this.#state.length; k++) {
      maximum = Math.max(maximum, this.#dustState[k][0] / Math.max(this.#state[k][0], this.config.densityFloorKgM2));
    }
    return maximum;
  }
  private mass(): number {
    let sum = 0;
    for (let k = 0; k < this.#state.length; k++) sum += this.#state[k][0] * this.#areas[k];
    return sum;
  }
  private gasTotalEnergy(): number {
    let sum = 0;
    for (let k = 0; k < this.#state.length; k++) sum += this.#state[k][3] * this.#areas[k];
    return sum;
  }
  private primitive(u: State): Primitive {
    const rho = Math.max(this.config.densityFloorKgM2, u[0]);
    const vr = u[1] / rho, vp = u[2] / rho;
    const kinetic = 0.5 * rho * (vr * vr + vp * vp);
    const pressure = Math.max(this.config.pressureFloorPa, (this.config.adiabaticIndex - 1) * (u[3] - kinetic));
    return { rho, vr, vp, pressure, energy: u[3], sound: Math.sqrt(this.config.adiabaticIndex * pressure / rho) };
  }
  private physicalFlux(u: State, direction: "r" | "phi"): State {
    const p = this.primitive(u), v = direction === "r" ? p.vr : p.vp;
    if (direction === "r") return [p.rho * p.vr, p.rho * p.vr * p.vr + p.pressure,
      p.rho * p.vr * p.vp, (p.energy + p.pressure) * p.vr];
    return [p.rho * p.vp, p.rho * p.vr * p.vp,
      p.rho * p.vp * p.vp + p.pressure, (p.energy + p.pressure) * p.vp];
  }
  private numericalFlux(left: State, right: State, direction: "r" | "phi"): State {
    const fl = this.physicalFlux(left, direction), fr = this.physicalFlux(right, direction);
    const pl = this.primitive(left), pr = this.primitive(right);
    const speed = Math.max(Math.abs(direction === "r" ? pl.vr : pl.vp) + pl.sound,
      Math.abs(direction === "r" ? pr.vr : pr.vp) + pr.sound);
    return [0, 1, 2, 3].map(k => 0.5 * (fl[k] + fr[k]) -
      0.5 * speed * (right[k] - left[k])) as State;
  }

  private stableTimeStep(): number {
    let limit = this.config.maximumTimeStepSeconds;
    const dphi = 2 * Math.PI / this.config.azimuthalCells;
    for (let i = 0; i < this.config.radialCells; i++) {
      const dr = this.radialEdgesM[i + 1] - this.radialEdgesM[i];
      const r = this.radialCentresM[i];
      for (let j = 0; j < this.config.azimuthalCells; j++) {
        const p = this.primitive(this.#state[this.index(i, j)]);
        const speed = Math.abs(p.vr) + p.sound;
        const azimuthSpeed = Math.abs(p.vp) + p.sound;
        const orbitalFrequency = Math.sqrt(DISK_G * this.config.stellarMassKg / (r * r * r));
        // Explicit source-term stability: resolve stellar acceleration as well
        // as acoustic/advection waves. The gravity timescale is not optional.
        const gravityLimit = 0.05 / orbitalFrequency;
        const dust = this.#dustState[this.index(i, j)];
        const dustVr = dust[0] > 0 ? dust[1] / dust[0] : 0;
        const dustVp = dust[0] > 0 ? dust[2] / dust[0] : 0;
        const nu = this.config.alphaViscosity * p.pressure / p.rho /
          Math.max(orbitalFrequency, 1e-30);
        const viscousLimit = nu > 0 ? 0.2 * dr * dr / nu : Number.MAX_VALUE;
        const stoppingTime = this.config.dustStokesNumber / orbitalFrequency;
        const dragLimit = stoppingTime * 0.5;
        limit = Math.min(limit, this.config.cfl * dr / Math.max(speed, 1e-30),
          this.config.cfl * r * dphi / Math.max(azimuthSpeed, 1e-30),
          this.config.cfl * dr / Math.max(Math.abs(dustVr), 1e-30),
          this.config.cfl * r * dphi / Math.max(Math.abs(dustVp), 1e-30),
          gravityLimit, viscousLimit, dragLimit);
      }
    }
    return limit;
  }

  private dustNumericalFlux(left: DustState, right: DustState, direction: "r" | "phi"): DustState {
    const primitive = (u: DustState) => ({
      rho: Math.max(0, u[0]),
      vr: u[0] > 0 ? u[1] / u[0] : 0,
      vp: u[0] > 0 ? u[2] / u[0] : 0
    });
    const l = primitive(left), r = primitive(right);
    const vl = direction === "r" ? l.vr : l.vp;
    const vr = direction === "r" ? r.vr : r.vp;
    const flux = (u: DustState, p: typeof l): DustState => direction === "r"
      ? [u[0] * p.vr, u[0] * p.vr * p.vr, u[0] * p.vr * p.vp]
      : [u[0] * p.vp, u[0] * p.vr * p.vp, u[0] * p.vp * p.vp];
    const fl = flux(left, l), fr = flux(right, r), speed = Math.max(Math.abs(vl), Math.abs(vr));
    return [0, 1, 2].map(q => 0.5 * (fl[q] + fr[q]) - 0.5 * speed * (right[q] - left[q])) as DustState;
  }

  private step(dt: number): void {
    const nr = this.config.radialCells, np = this.config.azimuthalCells;
    const radialFlux = new Array<State>((nr + 1) * np);
    const azimuthFlux = new Array<State>(nr * np);
    const dustRadialFlux = new Array<DustState>((nr + 1) * np);
    const dustAzimuthFlux = new Array<DustState>(nr * np);
    // Transmissive radial boundaries: copy the edge state into the ghost face.
    for (let j = 0; j < np; j++) {
      radialFlux[j] = this.numericalFlux(this.#state[this.index(0, j)], this.#state[this.index(0, j)], "r");
      for (let i = 1; i < nr; i++) radialFlux[i * np + j] =
        this.numericalFlux(this.#state[this.index(i - 1, j)], this.#state[this.index(i, j)], "r");
      radialFlux[nr * np + j] = this.numericalFlux(this.#state[this.index(nr - 1, j)], this.#state[this.index(nr - 1, j)], "r");
      dustRadialFlux[j] = this.dustNumericalFlux(this.#dustState[this.index(0, j)], this.#dustState[this.index(0, j)], "r");
      for (let i = 1; i < nr; i++) dustRadialFlux[i * np + j] =
        this.dustNumericalFlux(this.#dustState[this.index(i - 1, j)], this.#dustState[this.index(i, j)], "r");
      dustRadialFlux[nr * np + j] = this.dustNumericalFlux(this.#dustState[this.index(nr - 1, j)], this.#dustState[this.index(nr - 1, j)], "r");
    }
    for (let i = 0; i < nr; i++) for (let j = 0; j < np; j++) {
      const next = (j + 1) % np;
      azimuthFlux[this.index(i, j)] = this.numericalFlux(
        this.#state[this.index(i, j)], this.#state[this.index(i, next)], "phi");
      dustAzimuthFlux[this.index(i, j)] = this.dustNumericalFlux(
        this.#dustState[this.index(i, j)], this.#dustState[this.index(i, next)], "phi");
    }
    const nextState = new Array<State>(this.#state.length);
    const nextDustState = new Array<DustState>(this.#dustState.length);
    for (let i = 0; i < nr; i++) {
      const dr = this.radialEdgesM[i + 1] - this.radialEdgesM[i];
      const r = this.radialCentresM[i];
      const dphi = 2 * Math.PI / np;
      for (let j = 0; j < np; j++) {
        const k = this.index(i, j), left = radialFlux[i * np + j], right = radialFlux[(i + 1) * np + j];
        const lower = azimuthFlux[this.index(i, (j + np - 1) % np)];
        const upper = azimuthFlux[this.index(i, j)];
        const radialFaceInner = this.radialEdgesM[i] * dphi;
        const radialFaceOuter = this.radialEdgesM[i + 1] * dphi;
        const azimuthFace = dr;
        const area = this.#areas[k];
        const u = this.#state[k], p = this.primitive(u);
        const updated: State = [0, 0, 0, 0];
        for (let q = 0; q < 4; q++) {
          updated[q] = u[q] - dt / area *
            (right[q] * radialFaceOuter - left[q] * radialFaceInner +
             (upper[q] - lower[q]) * azimuthFace);
        }
        // Cylindrical-coordinate geometric terms and central-star gravity.
        const geometricRadial = (p.rho * p.vp * p.vp + p.pressure) / r;
        const gravity = DISK_G * this.config.stellarMassKg / (r * r);
        updated[1] += dt * (geometricRadial - p.rho * gravity);
        updated[2] -= dt * p.rho * p.vr * p.vp / r;
        updated[3] -= dt * p.rho * p.vr * gravity;
        this.#stellarGravityWork += -dt * p.rho * p.vr * gravity * area;
        if (!updated.every(Number.isFinite) || updated[0] <= 0 ||
            updated[3] - 0.5 * (updated[1] ** 2 + updated[2] ** 2) / updated[0] <= 0) {
          throw new RangeError(`Hydrodynamic state became non-physical at cell (${i}, ${j}); reduce the timestep or refine the mesh.`);
        }
        nextState[k] = updated;

        const dust = this.#dustState[k];
        const dustLeft = dustRadialFlux[i * np + j], dustRight = dustRadialFlux[(i + 1) * np + j];
        const dustLower = dustAzimuthFlux[this.index(i, (j + np - 1) % np)];
        const dustUpper = dustAzimuthFlux[this.index(i, j)];
        const dustUpdated: DustState = [0, 0, 0];
        for (let q = 0; q < 3; q++) {
          dustUpdated[q] = dust[q] - dt / area *
            (dustRight[q] * radialFaceOuter - dustLeft[q] * radialFaceInner +
             (dustUpper[q] - dustLower[q]) * azimuthFace);
        }
        const dustSigma = Math.max(0, dust[0]);
        const dustVr = dustSigma > 0 ? dust[1] / dustSigma : 0;
        const dustVp = dustSigma > 0 ? dust[2] / dustSigma : 0;
        dustUpdated[1] += dt * (dustSigma * dustVp * dustVp / r - dustSigma * gravity);
        dustUpdated[2] -= dt * dustSigma * dustVr * dustVp / r;
        if (!dustUpdated.every(Number.isFinite) || dustUpdated[0] < -1e-12) {
          throw new RangeError(`Dust hydrodynamic state became non-physical at cell (${i}, ${j}).`);
        }
        nextDustState[k] = dustUpdated[0] > 1e-30
          ? [dustUpdated[0], dustUpdated[1], dustUpdated[2]] : [0, 0, 0];
      }
    }
    // Boundary mass fluxes are recorded with outward-positive signs.
    let inner = 0, outer = 0, innerEnergy = 0, outerEnergy = 0;
    for (let j = 0; j < np; j++) {
      const dphi = 2 * Math.PI / np;
      inner -= radialFlux[j][0] * this.radialEdgesM[0] * dphi * dt;
      outer += radialFlux[nr * np + j][0] * this.radialEdgesM[nr] * dphi * dt;
      innerEnergy -= radialFlux[j][3] * this.radialEdgesM[0] * dphi * dt;
      outerEnergy += radialFlux[nr * np + j][3] * this.radialEdgesM[nr] * dphi * dt;
    }
    this.#innerEnergyLoss += innerEnergy;
    this.#outerEnergyLoss += outerEnergy;
    this.#innerLoss += inner;
    this.#outerLoss += outer;
    let innerDust = 0, outerDust = 0;
    for (let j = 0; j < np; j++) {
      const dphi = 2 * Math.PI / np;
      innerDust -= dustRadialFlux[j][0] * this.radialEdgesM[0] * dphi * dt;
      outerDust += dustRadialFlux[nr * np + j][0] * this.radialEdgesM[nr] * dphi * dt;
    }
    this.#innerDustLoss += innerDust;
    this.#outerDustLoss += outerDust;
    this.#state = nextState;
    this.#dustState = nextDustState;
    this.applyViscosityAndThermalSources(dt);
    this.applyDustGasDrag(dt);
  }

  /** Conservative thin-disk alpha shear torque, viscous dissipation and beta cooling. */
  private applyViscosityAndThermalSources(dt: number): void {
    const alpha = this.config.alphaViscosity;
    const nr = this.config.radialCells, np = this.config.azimuthalCells;
    const dphi = 2 * Math.PI / np;
    const torque = new Float64Array((nr + 1) * np);
    const torqueWork = new Float64Array((nr + 1) * np);
    if (alpha > 0) {
      for (let j = 0; j < np; j++) {
        for (let i = 1; i < nr; i++) {
          const left = this.primitive(this.#state[this.index(i - 1, j)]);
          const right = this.primitive(this.#state[this.index(i, j)]);
          const rFace = this.radialEdgesM[i];
          const omegaLeft = left.vp / this.radialCentresM[i - 1];
          const omegaRight = right.vp / this.radialCentresM[i];
          const gradient = (omegaRight - omegaLeft) /
            (this.radialCentresM[i] - this.radialCentresM[i - 1]);
          const sigma = 0.5 * (left.rho + right.rho);
          const sound2 = 0.5 * (left.pressure / left.rho + right.pressure / right.rho);
          const omega = Math.sqrt(DISK_G * this.config.stellarMassKg / (rFace ** 3));
          const nu = alpha * sound2 / omega;
          // Outward angular-momentum flux is -2πr²τ_rφ; Keplerian shear has dΩ/dr < 0.
          const tauRphi = -sigma * nu * rFace * gradient;
          const face = i * np + j;
          torque[face] = rFace * rFace * tauRphi * dphi;
          // A viscous torque transports mechanical energy at the face rate Ω * F_J.
          // Keeping this stress-work flux makes angular-momentum transport energy-aware.
          torqueWork[face] = 0.5 * (omegaLeft + omegaRight) * torque[face];
        }
      }
    }
    for (let i = 0; i < nr; i++) {
      const r = this.radialCentresM[i];
      const omega = Math.sqrt(DISK_G * this.config.stellarMassKg / (r ** 3));
      const coolingTime = this.config.coolingTimeOrbits / omega;
      for (let j = 0; j < np; j++) {
        const k = this.index(i, j), u = this.#state[k], p = this.primitive(u);
        const area = this.#areas[k];
        const innerFace = i * np + j, outerFace = (i + 1) * np + j;
        const innerTorque = torque[innerFace], outerTorque = torque[outerFace];
        const azimuthalMomentumChange = dt * (innerTorque - outerTorque) / (area * r);
        // Evaluate ΔK algebraically instead of subtracting two large, nearly
        // equal kinetic energies; this avoids cancellation in the heat budget.
        const kineticChange = azimuthalMomentumChange *
          (2 * u[2] + azimuthalMomentumChange) / (2 * u[0]);
        u[2] += azimuthalMomentumChange;
        // Conservative stress work changes total energy. Its excess over ΔK is viscous heat.
        const stressWorkChange = dt * (torqueWork[innerFace] - torqueWork[outerFace]) / area;
        u[3] += stressWorkChange;
        // Keep the signed discrete dissipation: clamping would conceal a stress-work sign error.
        this.#viscousHeatingEnergy += (stressWorkChange - kineticChange) * area;
        const kinetic = 0.5 * (u[1] * u[1] + u[2] * u[2]) / u[0];
        const internal = Math.max(this.config.pressureFloorPa / (this.config.adiabaticIndex - 1), u[3] - kinetic);
        const equilibriumPressure = p.rho * KB * this.config.irradiationTemperatureProfileK[i] /
          (this.#meanMolecularWeight * MP);
        const equilibriumInternal = equilibriumPressure / (this.config.adiabaticIndex - 1);
        const relaxedInternal = equilibriumInternal + (internal - equilibriumInternal) *
          Math.exp(-dt / coolingTime);
        const energyChange = relaxedInternal - internal;
        u[3] += energyChange;
        this.#radiatedEnergy -= energyChange * area;
        if (!u.every(Number.isFinite) || u[3] <= kinetic) {
          throw new RangeError(`Viscous/radiative source produced a non-physical gas state at (${i}, ${j}).`);
        }
      }
    }
  }

  /** Exact local drag relaxation; equal-and-opposite momentum exchange conserves mixture momentum. */
  private applyDustGasDrag(dt: number): void {
    const np = this.config.azimuthalCells;
    for (let i = 0; i < this.config.radialCells; i++) {
      const r = this.radialCentresM[i];
      const omega = Math.sqrt(DISK_G * this.config.stellarMassKg / (r ** 3));
      const stoppingTime = this.config.dustStokesNumber / omega;
      for (let j = 0; j < np; j++) {
        const k = this.index(i, j), gas = this.#state[k], dust = this.#dustState[k];
        const sigmaG = gas[0], sigmaD = dust[0];
        if (sigmaG <= 0 || sigmaD <= 0) continue;
        const eps = sigmaD / sigmaG;
        const vgR = gas[1] / sigmaG, vgP = gas[2] / sigmaG;
        const vdR = dust[1] / sigmaD, vdP = dust[2] / sigmaD;
        const baryR = (vgR + eps * vdR) / (1 + eps);
        const baryP = (vgP + eps * vdP) / (1 + eps);
        const decay = Math.exp(-dt * (1 + eps) / stoppingTime);
        const relR = (vdR - vgR) * decay;
        const relP = (vdP - vgP) * decay;
        const nextVgR = baryR - eps * relR / (1 + eps);
        const nextVgP = baryP - eps * relP / (1 + eps);
        const nextVdR = baryR + relR / (1 + eps);
        const nextVdP = baryP + relP / (1 + eps);
        // Track signed energy exchanged with the gas control volume. This differs
        // from relative-motion dissipation because bulk kinetic energy is redistributed.
        const gasEnergyBeforeDrag = gas[3];
        // Evaluate drag heating from the analytically lost relative kinetic energy.
        // Subtracting beforeK - afterK loses precision because both totals are much
        // larger than their difference (catastrophic cancellation).
        const reducedSurfaceDensity = sigmaD / (1 + eps);
        const relativeVelocitySquared = (vdR - vgR) ** 2 + (vdP - vgP) ** 2;
        const dissipated = 0.5 * reducedSurfaceDensity * relativeVelocitySquared *
          -Math.expm1(-2 * dt * (1 + eps) / stoppingTime);
        gas[1] = sigmaG * nextVgR;
        gas[2] = sigmaG * nextVgP;
        gas[3] += dissipated;
        dust[1] = sigmaD * nextVdR;
        dust[2] = sigmaD * nextVdP;
        this.#dragDissipationEnergy += dissipated * this.#areas[k];
        this.#dragEnergyTransferToGas += (gas[3] - gasEnergyBeforeDrag) * this.#areas[k];
      }
    }
  }
}
