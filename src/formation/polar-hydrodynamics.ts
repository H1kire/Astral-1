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
}
export interface PolarHydroDiagnostics {
  elapsedTimeSeconds: number;
  gasMassKg: number;
  initialGasMassKg: number;
  innerBoundaryMassLossKg: number;
  outerBoundaryMassLossKg: number;
  massConservationErrorKg: number;
  totalEnergyJ: number;
  minimumSurfaceDensityKgM2: number;
  minimumPressurePa: number;
  maximumMachNumber: number;
  radialCells: number;
  azimuthalCells: number;
}
type State = [number, number, number, number];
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
  #innerLoss = 0;
  #outerLoss = 0;
  readonly #meanMolecularWeight: number;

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
    for (const [name, profile] of [[ "surfaceDensityProfileKgM2", initial.surfaceDensityProfileKgM2 ], [ "temperatureProfileK", initial.temperatureProfileK ], [ "radialVelocityProfileMPerSecond", initial.radialVelocityProfileMPerSecond ], [ "azimuthalVelocityProfileMPerSecond", initial.azimuthalVelocityProfileMPerSecond ]] as const) {
      if (profile && profile.length !== config.radialCells) throw new RangeError(String(name) + " must match radialCells.");
      if (profile) profile.forEach((value, index) => {
        if (!Number.isFinite(value) || ((name === "surfaceDensityProfileKgM2" || name === "temperatureProfileK") && value <= 0)) throw new RangeError(String(name) + "[" + index + "] has an invalid value.");
      });
    }
    this.config = Object.freeze({
      radialCells: config.radialCells, azimuthalCells: config.azimuthalCells,
      innerRadiusM: config.innerRadiusM, outerRadiusM: config.outerRadiusM,
      stellarMassKg: config.stellarMassKg, adiabaticIndex: gamma, cfl,
      densityFloorKgM2: densityFloor, pressureFloorPa: pressureFloor,
      maximumTimeStepSeconds: maxDt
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
      }
    }
    this.#initialMass = this.mass();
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
      totalEnergyJ: energy, minimumSurfaceDensityKgM2: minRho, minimumPressurePa: minP,
      maximumMachNumber: maxMach, radialCells: this.config.radialCells,
      azimuthalCells: this.config.azimuthalCells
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
    return this.diagnostics;
  }

  private index(i: number, j: number): number { return i * this.config.azimuthalCells + j; }
  private mass(): number {
    let sum = 0;
    for (let k = 0; k < this.#state.length; k++) sum += this.#state[k][0] * this.#areas[k];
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
        limit = Math.min(limit, this.config.cfl * dr / Math.max(speed, 1e-30),
          this.config.cfl * r * dphi / Math.max(azimuthSpeed, 1e-30), gravityLimit);
      }
    }
    return limit;
  }

  private step(dt: number): void {
    const nr = this.config.radialCells, np = this.config.azimuthalCells;
    const radialFlux = new Array<State>((nr + 1) * np);
    const azimuthFlux = new Array<State>(nr * np);
    // Transmissive radial boundaries: copy the edge state into the ghost face.
    for (let j = 0; j < np; j++) {
      radialFlux[j] = this.numericalFlux(this.#state[this.index(0, j)], this.#state[this.index(0, j)], "r");
      for (let i = 1; i < nr; i++) radialFlux[i * np + j] =
        this.numericalFlux(this.#state[this.index(i - 1, j)], this.#state[this.index(i, j)], "r");
      radialFlux[nr * np + j] = this.numericalFlux(this.#state[this.index(nr - 1, j)], this.#state[this.index(nr - 1, j)], "r");
    }
    for (let i = 0; i < nr; i++) for (let j = 0; j < np; j++) {
      const next = (j + 1) % np;
      azimuthFlux[this.index(i, j)] = this.numericalFlux(
        this.#state[this.index(i, j)], this.#state[this.index(i, next)], "phi");
    }
    const nextState = new Array<State>(this.#state.length);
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
        if (!updated.every(Number.isFinite) || updated[0] <= 0 ||
            updated[3] - 0.5 * (updated[1] ** 2 + updated[2] ** 2) / updated[0] <= 0) {
          throw new RangeError(`Hydrodynamic state became non-physical at cell (${i}, ${j}); reduce the timestep or refine the mesh.`);
        }
        nextState[k] = updated;
      }
    }
    // Boundary mass fluxes are recorded with outward-positive signs.
    let inner = 0, outer = 0;
    for (let j = 0; j < np; j++) {
      const dphi = 2 * Math.PI / np;
      inner -= radialFlux[j][0] * this.radialEdgesM[0] * dphi * dt;
      outer += radialFlux[nr * np + j][0] * this.radialEdgesM[nr] * dphi * dt;
    }
    this.#innerLoss += inner;
    this.#outerLoss += outer;
    this.#state = nextState;
  }
}
