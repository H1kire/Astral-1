/**
 * PSFE — Gravitational Capture Formation.
 * Tests whether a flyby becomes a bound satellite after a specified physical
 * energy-loss channel. A conservative flyby with no dissipation is not captured.
 */
import { DISK_G } from "./disk-model";
export interface GravitationalCaptureInput {
  id:string; primaryMassKg:number; primaryRadiusM:number; stellarMassKg:number;
  primarySemiMajorAxisM:number; incomingMassKg:number; incomingRadiusM:number;
  velocityAtInfinityMps:number; impactParameterM:number;
  dissipatedSpecificEnergyJPerKg:number;
}
export interface GravitationalCaptureResult {
  id:string; captured:boolean; outcome:"captured-satellite"|"unbound-flyby"|"collision"|"outside-stable-region";
  initialSpecificEnergyJPerKg:number; finalSpecificEnergyJPerKg:number;
  semiMajorAxisM:number|null; eccentricity:number|null; periapsisM:number|null; apoapsisM:number|null;
  hillRadiusM:number; stableOuterRadiusM:number; captureMechanismEnergyLossJPerKg:number;
  caveats:readonly string[];
}
const pos=(v:number,n:string)=>{if(!Number.isFinite(v)||v<=0)throw new RangeError(n+" must be positive and finite.");};
export function evaluateGravitationalCapture(i:GravitationalCaptureInput):GravitationalCaptureResult {
  if(!i.id.trim())throw new RangeError("id must not be empty.");
  for(const [v,n] of [[i.primaryMassKg,"primaryMassKg"],[i.primaryRadiusM,"primaryRadiusM"],[i.stellarMassKg,"stellarMassKg"],[i.primarySemiMajorAxisM,"primarySemiMajorAxisM"],[i.incomingMassKg,"incomingMassKg"],[i.incomingRadiusM,"incomingRadiusM"]] as const)pos(v,n);
  if(!Number.isFinite(i.velocityAtInfinityMps)||i.velocityAtInfinityMps<0||!Number.isFinite(i.impactParameterM)||i.impactParameterM<0||!Number.isFinite(i.dissipatedSpecificEnergyJPerKg)||i.dissipatedSpecificEnergyJPerKg<0)throw new RangeError("Flyby speed, impact parameter and dissipated energy must be finite and non-negative.");
  const mu=DISK_G*(i.primaryMassKg+i.incomingMassKg);
  const initial=0.5*i.velocityAtInfinityMps**2;
  const final=initial-i.dissipatedSpecificEnergyJPerKg;
  const hill=i.primarySemiMajorAxisM*Math.cbrt(i.primaryMassKg/(3*i.stellarMassKg));
  const stable=0.4*hill;
  const h=i.impactParameterM*i.velocityAtInfinityMps;
  let outcome:GravitationalCaptureResult["outcome"]="unbound-flyby",a:number|null=null,e:number|null=null,rp:number|null=null,ra:number|null=null;
  if(final<0){
    a=-mu/(2*final);
    e=Math.sqrt(Math.max(0,1+(2*final*h*h)/(mu*mu)));
    rp=a*(1-e);ra=a*(1+e);
    if(rp<=i.primaryRadiusM+i.incomingRadiusM)outcome="collision";
    else if(ra>=stable)outcome="outside-stable-region";
    else outcome="captured-satellite";
  }
  return Object.freeze({id:i.id,captured:outcome==="captured-satellite",outcome,initialSpecificEnergyJPerKg:initial,finalSpecificEnergyJPerKg:final,semiMajorAxisM:a,eccentricity:e,periapsisM:rp,apoapsisM:ra,hillRadiusM:hill,stableOuterRadiusM:stable,captureMechanismEnergyLossJPerKg:i.dissipatedSpecificEnergyJPerKg,caveats:Object.freeze([
    "Capture requires an explicitly supplied energy-loss channel; a purely conservative two-body hyperbolic flyby is not captured.",
    "The energy loss is a closure input representing gas drag, tides or a third-body exchange; those mechanisms are not individually integrated here.",
    "A captured orbit is accepted only when its pericentre clears the primary and its apocentre lies inside 0.4 Hill radius.",
    "No moon is created when the encounter remains unbound, collides, or produces an orbit outside the adopted stable region."
  ])});
}
