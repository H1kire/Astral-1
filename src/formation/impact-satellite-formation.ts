/**
 * PSFE — Stage 8B: impact-generated satellite debris.
 * The impact itself is supplied as a bounded debris outcome; this module
 * circularizes bound ejecta and partitions it into rings, moons and residue.
 */
import { DISK_G } from "./disk-model";

export interface ImpactDebrisInput {
  id: string;
  parentMassKg: number;
  parentRadiusM: number;
  parentSemiMajorAxisM: number;
  stellarMassKg: number;
  satelliteBulkDensityKgM3: number;
  debrisMassKg: number;
  boundDebrisFraction: number;
  /** Specific angular momentum about the parent, m²/s. */
  specificAngularMomentumM2PerSecond: number;
  /** Mean parent-relative specific orbital energy of the debris, J/kg. */
  specificOrbitalEnergyJPerKg: number;
  satelliteAccretionEfficiency?: number;
}

export interface ImpactDebrisSatellite {
  id: string;
  massKg: number;
  physicalRadiusM: number;
  semiMajorAxisM: number;
  orbitalPeriodSeconds: number;
  specificOrbitalAngularMomentumM2PerSecond: number;
  origin: "giant-impact-debris";
}
export interface ImpactDebrisSnapshot {
  id: string;
  hillRadiusM: number;
  stableOuterRadiusM: number;
  fluidRocheLimitM: number;
  circularizationRadiusM: number | null;
  initialDebrisMassKg: number;
  boundDebrisMassKg: number;
  unboundDebrisMassKg: number;
  reaccretedMassKg: number;
  ringMassKg: number;
  satelliteMassKg: number;
  residualDebrisMassKg: number;
  unstableDebrisMassKg: number;
  massConservationErrorKg: number;
  satellite: ImpactDebrisSatellite | null;
  caveats: readonly string[];
}

function positive(value: number, name: string): void {
  if (!Number.isFinite(value) || value <= 0) throw new RangeError(`${name} must be finite and positive.`);
}
function nonNegative(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0) throw new RangeError(`${name} must be finite and non-negative.`);
}
function fraction(value: number, name: string): void {
  if (!Number.isFinite(value) || value < 0 || value > 1) {
    throw new RangeError(`${name} must be between 0 and 1.`);
  }
}

export function formSatelliteFromImpactDebris(input: ImpactDebrisInput): ImpactDebrisSnapshot {
  if (!input.id.trim()) throw new RangeError("id must not be empty.");
  positive(input.parentMassKg, "parentMassKg");
  positive(input.parentRadiusM, "parentRadiusM");
  positive(input.parentSemiMajorAxisM, "parentSemiMajorAxisM");
  positive(input.stellarMassKg, "stellarMassKg");
  positive(input.satelliteBulkDensityKgM3, "satelliteBulkDensityKgM3");
  nonNegative(input.debrisMassKg, "debrisMassKg");
  fraction(input.boundDebrisFraction, "boundDebrisFraction");
  positive(input.specificAngularMomentumM2PerSecond, "specificAngularMomentumM2PerSecond");
  if (!Number.isFinite(input.specificOrbitalEnergyJPerKg)) {
    throw new RangeError("specificOrbitalEnergyJPerKg must be finite.");
  }
  const efficiency = input.satelliteAccretionEfficiency ?? 0.65;
  fraction(efficiency, "satelliteAccretionEfficiency");

  const parentDensityKgM3 = input.parentMassKg /
    ((4 / 3) * Math.PI * input.parentRadiusM ** 3);
  const hillRadiusM = input.parentSemiMajorAxisM *
    Math.cbrt(input.parentMassKg / (3 * input.stellarMassKg));
  const stableOuterRadiusM = 0.4 * hillRadiusM;
  const fluidRocheLimitM = 2.44 * input.parentRadiusM *
    Math.cbrt(parentDensityKgM3 / input.satelliteBulkDensityKgM3);
  const gravitationalParameter = DISK_G * input.parentMassKg;

  let boundDebrisMassKg = 0;
  let unboundDebrisMassKg = input.debrisMassKg;
  let reaccretedMassKg = 0;
  let ringMassKg = 0;
  let satelliteMassKg = 0;
  let residualDebrisMassKg = 0;
  let unstableDebrisMassKg = 0;
  let circularizationRadiusM: number | null = null;
  let satellite: ImpactDebrisSatellite | null = null;

  if (input.specificOrbitalEnergyJPerKg < 0) {
    boundDebrisMassKg = input.debrisMassKg * input.boundDebrisFraction;
    unboundDebrisMassKg = input.debrisMassKg - boundDebrisMassKg;
    circularizationRadiusM =
      input.specificAngularMomentumM2PerSecond ** 2 / gravitationalParameter;

    if (circularizationRadiusM <= input.parentRadiusM) {
      reaccretedMassKg = boundDebrisMassKg;
    } else if (circularizationRadiusM < fluidRocheLimitM) {
      ringMassKg = boundDebrisMassKg;
    } else if (circularizationRadiusM <= stableOuterRadiusM) {
      satelliteMassKg = boundDebrisMassKg * efficiency;
      residualDebrisMassKg = boundDebrisMassKg - satelliteMassKg;
      if (satelliteMassKg > 0) {
        const physicalRadiusM = Math.cbrt(
          3 * satelliteMassKg / (4 * Math.PI * input.satelliteBulkDensityKgM3)
        );
        satellite = Object.freeze({
          id: `${input.id}-impact-moon`,
          massKg: satelliteMassKg,
          physicalRadiusM,
          semiMajorAxisM: circularizationRadiusM,
          orbitalPeriodSeconds: 2 * Math.PI *
            Math.sqrt(circularizationRadiusM ** 3 / gravitationalParameter),
          specificOrbitalAngularMomentumM2PerSecond: input.specificAngularMomentumM2PerSecond,
          origin: "giant-impact-debris" as const
        });
      }
    } else {
      unstableDebrisMassKg = boundDebrisMassKg;
    }
  }

  const accountedMassKg = unboundDebrisMassKg + reaccretedMassKg + ringMassKg +
    satelliteMassKg + residualDebrisMassKg + unstableDebrisMassKg;
  const massConservationErrorKg = input.debrisMassKg - accountedMassKg;

  return Object.freeze({
    id: input.id,
    hillRadiusM,
    stableOuterRadiusM,
    fluidRocheLimitM,
    circularizationRadiusM,
    initialDebrisMassKg: input.debrisMassKg,
    boundDebrisMassKg,
    unboundDebrisMassKg,
    reaccretedMassKg,
    ringMassKg,
    satelliteMassKg,
    residualDebrisMassKg,
    unstableDebrisMassKg,
    massConservationErrorKg,
    satellite,
    caveats: Object.freeze([
      "Impact hydrodynamics, projectile geometry, shock physics, melting, vaporization and ejecta reaccretion are not solved; debris mass, bound fraction, mean specific energy and angular momentum are explicit outputs from an upstream impact model.",
      "The debris is represented by one mean specific orbital energy and angular momentum, so a broad distribution of circularization radii is not resolved.",
      "The fluid Roche limit and 0.4-Hill stability boundary are first-order circular-orbit criteria; inclination, eccentricity, parent oblateness and stellar perturbations are omitted.",
      "Satellite growth is represented by one accretion-efficiency parameter; debris collisions, fragmentation and long-term tidal evolution are deferred."
    ])
  });
}
