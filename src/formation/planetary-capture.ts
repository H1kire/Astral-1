/**
 * PSFE — Planetary Capture Formation.
 * Evaluates capture of a star-orbiting planet by a massive planetary host.
 * Requires explicit energy dissipation or multi-body energy exchange.
 */
import { DISK_G } from "./disk-model";
export interface PlanetaryCaptureInput {
  id:string; hostMassKg:number; hostRadiusM:number; hostSemiMajorAxisM:number;
  stellarMassKg:number; intruderMassKg:number; intruderRadiusM:number;
  relativeVelocityAtInfinityMps:number; encounterImpactParameterM:number;
  dissipatedSpecificEnergyJPerKg:number;
}
export interface PlanetaryCaptureResult {
  id:string; captured:boolean; outcome:"bound-planetary-satellite"|"unbound-encounter"|"planetary-collision"|"unstable-capture";
  relativeSpecificEnergyJPerKg:number; semiMajorAxisM:number|null; eccentricity:number|null;
  periapsisM:number|null; apoapsisM:number|null; hostHillRadiusM:number; stableOuterRadiusM:number;
  energyLossJPerKg:number; caveats:readonly string[];
}
const positive=(v:number,n:string)=>{if(!Number.isFinite(v)||v<=0)throw new RangeError(n+" must be positive and finite.");};
export function evaluatePlanetaryCapture(i:PlanetaryCaptureInput):PlanetaryCaptureResult {
  if(!i.id.trim())throw new RangeError("id must not be empty.");
  for(const [v,n] of [[i.hostMassKg,"hostMassKg"],[i.hostRadiusM,"hostRadiusM"],[i.hostSemiMajorAxisM,"hostSemiMajorAxisM"],[i.stellarMassKg,"stellarMassKg"],[i.intruderMassKg,"intruderMassKg"],[i.intruderRadiusM,"intruderRadiusM"]] as const)positive(v,n);
  if(!Number.isFinite(i.relativeVelocityAtInfinityMps)||i.relativeVelocityAtInfinityMps<0||!Number.isFinite(i.encounterImpactParameterM)||i.encounterImpactParameterM<0||!Number.isFinite(i.dissipatedSpecificEnergyJPerKg)||i.dissipatedSpecificEnergyJPerKg<0)throw new RangeError("Encounter parameters must be finite and non-negative.");
  const mu=DISK_G*(i.hostMassKg+i.intruderMassKg);
  const energy=0.5*i.relativeVelocityAtInfinityMps**2-i.dissipatedSpecificEnergyJPerKg;
  const hill=i.hostSemiMajorAxisM*Math.cbrt(i.hostMassKg/(3*i.stellarMassKg)),stable=0.4*hill;
  const h=i.encounterImpactParameterM*i.relativeVelocityAtInfinityMps;
  let a:number|null=null,e:number|null=null,rp:number|null=null,ra:number|null=null;
  let outcome:PlanetaryCaptureResult["outcome"]="unbound-encounter";
  if(energy<0){
    a=-mu/(2*energy);e=Math.sqrt(Math.max(0,1+2*energy*h*h/(mu*mu)));rp=a*(1-e);ra=a*(1+e);
    if(rp<=i.hostRadiusM+i.intruderRadiusM)outcome="planetary-collision";
    else if(ra>=stable)outcome="unstable-capture";
    else outcome="bound-planetary-satellite";
  }
  return Object.freeze({id:i.id,captured:outcome==="bound-planetary-satellite",outcome,relativeSpecificEnergyJPerKg:energy,semiMajorAxisM:a,eccentricity:e,periapsisM:rp,apoapsisM:ra,hostHillRadiusM:hill,stableOuterRadiusM:stable,energyLossJPerKg:i.dissipatedSpecificEnergyJPerKg,caveats:Object.freeze([
    "This is a two-body post-encounter orbital test with an explicit energy-loss term, not a full star-host-intruder three-body integration.",
    "The energy-loss term must be supplied by a resolved third-body exchange, gas drag or tidal calculation; capture is never assumed.",
    "A planet bound to a giant is accepted only if its orbit avoids collision and remains within the adopted 0.4-Hill stability boundary."
  ])});
}
