/**
 * PSFE — Giant Impact Formation.
 * Reduced-order collision mechanics that produces an explicit debris outcome.
 * This is NOT an SPH/hydrodynamic impact solver; its ejecta partition is a
 * documented closure model and is intentionally exposed in the result.
 */
import { DISK_G } from "./disk-model";
import { formSatelliteFromImpactDebris, type ImpactDebrisSnapshot } from "./impact-satellite-formation";

export interface GiantImpactBody {
  massKg: number;
  radiusM: number;
}
export interface GiantImpactInput {
  id: string;
  target: GiantImpactBody;
  impactor: GiantImpactBody;
  relativeSpeedMps: number;
  impactParameterFraction: number;
  /** Material-dependent catastrophic-disruption specific energy, J/kg. */
  disruptionSpecificEnergyJPerKg: number;
  parentSemiMajorAxisM: number;
  stellarMassKg: number;
  debrisBulkDensityKgM3: number;
  /** Fraction of mutual escape speed assigned to the mean ejecta speed. */
  ejectaSpeedFractionOfEscape?: number;
}
export interface GiantImpactOutcome {
  id: string;
  totalMassBeforeKg: number;
  reducedMassKg: number;
  mutualEscapeSpeedMps: number;
  impactSpecificEnergyJPerKg: number;
  disruptionEnergyRatio: number;
  impactAngularMomentumKgM2PerSecond: number;
  remnantMassKg: number;
  debrisMassKg: number;
  boundDebrisFraction: number;
  unboundDebrisMassKg: number;
  specificOrbitalEnergyJPerKg: number;
  specificAngularMomentumM2PerSecond: number;
  circularizationRadiusM: number | null;
  outcome: "low-energy-merger" | "partial-disruption" | "catastrophic-disruption";
  modelFidelity: "REDUCED_ORDER_NOT_SPH";
  caveats: readonly string[];
}
const clamp=(x:number,min:number,max:number)=>Math.max(min,Math.min(max,x));
const positive=(x:number,n:string)=>{if(!Number.isFinite(x)||x<=0)throw new RangeError(n+" must be finite and positive.");};
export function simulateGiantImpact(input:GiantImpactInput):GiantImpactOutcome {
  if(!input.id.trim())throw new RangeError("id must not be empty.");
  positive(input.target.massKg,"target.massKg");positive(input.target.radiusM,"target.radiusM");
  positive(input.impactor.massKg,"impactor.massKg");positive(input.impactor.radiusM,"impactor.radiusM");
  positive(input.relativeSpeedMps,"relativeSpeedMps");positive(input.disruptionSpecificEnergyJPerKg,"disruptionSpecificEnergyJPerKg");
  positive(input.parentSemiMajorAxisM,"parentSemiMajorAxisM");positive(input.stellarMassKg,"stellarMassKg");positive(input.debrisBulkDensityKgM3,"debrisBulkDensityKgM3");
  if(!Number.isFinite(input.impactParameterFraction)||input.impactParameterFraction<0||input.impactParameterFraction>1)throw new RangeError("impactParameterFraction must be within [0,1].");
  const total=input.target.massKg+input.impactor.massKg;
  const reduced=input.target.massKg*input.impactor.massKg/total;
  const radius=input.target.radiusM+input.impactor.radiusM;
  const mu=DISK_G*total;
  const vEscape=Math.sqrt(2*mu/radius);
  const q=0.5*reduced*input.relativeSpeedMps**2/total;
  const ratio=q/input.disruptionSpecificEnergyJPerKg;
  const debrisFraction=clamp(0.015+0.28*ratio,0,0.55);
  const debrisMass=total*debrisFraction;
  const remnantMass=total-debrisMass;
  const ejectaFactor=input.ejectaSpeedFractionOfEscape??0.55;
  if(!Number.isFinite(ejectaFactor)||ejectaFactor<0)throw new RangeError("ejectaSpeedFractionOfEscape must be finite and non-negative.");
  const ejectaSpeed=ejectaFactor*vEscape;
  const specificEnergy=0.5*ejectaSpeed**2-DISK_G*remnantMass/Math.max(input.target.radiusM,input.impactor.radiusM);
  const boundFraction=specificEnergy<0?clamp(1-(ejectaSpeed/vEscape)**2,0,1):0;
  const angularMomentum=reduced*input.impactParameterFraction*radius*input.relativeSpeedMps;
  const specificAngularMomentum=debrisMass>0?angularMomentum/Math.max(debrisMass,1):0;
  const circularizationRadius=remnantMass>0&&specificAngularMomentum>0
    ?specificAngularMomentum**2/(DISK_G*remnantMass):null;
  return Object.freeze({
    id:input.id,totalMassBeforeKg:total,reducedMassKg:reduced,mutualEscapeSpeedMps:vEscape,
    impactSpecificEnergyJPerKg:q,disruptionEnergyRatio:ratio,impactAngularMomentumKgM2PerSecond:angularMomentum,
    remnantMassKg:remnantMass,debrisMassKg:debrisMass,boundDebrisFraction:boundFraction,
    unboundDebrisMassKg:debrisMass*(1-boundFraction),specificOrbitalEnergyJPerKg:specificEnergy,
    specificAngularMomentumM2PerSecond:specificAngularMomentum,circularizationRadiusM:circularizationRadius,
    outcome:ratio<0.1?"low-energy-merger":ratio<1?"partial-disruption":"catastrophic-disruption",
    modelFidelity:"REDUCED_ORDER_NOT_SPH",
    caveats:Object.freeze([
      "Collision kinematics, reduced mass, impact energy and impact angular momentum are calculated from supplied physical initial conditions.",
      "Ejecta mass and velocity use an explicit reduced-order closure; shock propagation, equation of state, melting, vaporization and fragment hydrodynamics are not solved.",
      "For research-grade impact outcomes, replace the ejecta closure with an SPH or validated hydrocode result before passing debris to impact-satellite-formation.ts.",
      "This module does not guarantee a satellite. The downstream debris solver may return zero satellites."
    ])
  });
}

/**
 * Runs the collision calculation and passes its calculated ejecta directly to
 * the existing debris-to-satellite solver. A null satellite is a valid result.
 */
export interface GiantImpactSatelliteResult {
  impact: GiantImpactOutcome;
  satelliteFormation: ImpactDebrisSnapshot;
}
export function simulateGiantImpactAndSatellite(input:GiantImpactInput):GiantImpactSatelliteResult {
  const impact=simulateGiantImpact(input);
  const combinedVolumeM3=(4/3)*Math.PI*(input.target.radiusM**3+input.impactor.radiusM**3);
  const remnantRadiusM=Math.cbrt(3*combinedVolumeM3*impact.remnantMassKg/
    (4*Math.PI*impact.totalMassBeforeKg));
  const satelliteFormation=formSatelliteFromImpactDebris({
    id:input.id,
    parentMassKg:impact.remnantMassKg,
    parentRadiusM:remnantRadiusM,
    parentSemiMajorAxisM:input.parentSemiMajorAxisM,
    stellarMassKg:input.stellarMassKg,
    satelliteBulkDensityKgM3:input.debrisBulkDensityKgM3,
    debrisMassKg:impact.debrisMassKg,
    boundDebrisFraction:impact.boundDebrisFraction,
    specificAngularMomentumM2PerSecond:Math.max(impact.specificAngularMomentumM2PerSecond,1e-12),
    specificOrbitalEnergyJPerKg:impact.specificOrbitalEnergyJPerKg
  });
  return Object.freeze({impact,satelliteFormation});
}
