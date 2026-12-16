/**
 * PSFE — Circumplanetary Disk Accretion.
 * Conservatively routes incoming circumstellar material to the planet,
 * its circumplanetary disk, or an explicitly escaping reservoir.
 */
export interface CircumplanetaryAccretionInput {
  id:string; initialDiskMassKg:number; incomingCircumstellarMassKg:number;
  captureFraction:number; diskRetentionFraction:number; directPlanetAccretionFraction:number;
}
export interface CircumplanetaryAccretionResult {
  id:string; initialDiskMassKg:number; incomingMassKg:number; capturedMassKg:number;
  addedToDiskMassKg:number; directlyAccretedByPlanetMassKg:number; escapedMassKg:number;
  finalDiskMassKg:number; massConservationErrorKg:number; caveats:readonly string[];
}
const fraction=(v:number,n:string)=>{if(!Number.isFinite(v)||v<0||v>1)throw new RangeError(n+" must be within [0,1].");};
export function accreteCircumplanetaryDisk(i:CircumplanetaryAccretionInput):CircumplanetaryAccretionResult {
  if(!i.id.trim())throw new RangeError("id must not be empty.");
  for(const [v,n] of [[i.initialDiskMassKg,"initialDiskMassKg"],[i.incomingCircumstellarMassKg,"incomingCircumstellarMassKg"]] as const)if(!Number.isFinite(v)||v<0)throw new RangeError(n+" must be finite and non-negative.");
  fraction(i.captureFraction,"captureFraction");fraction(i.diskRetentionFraction,"diskRetentionFraction");fraction(i.directPlanetAccretionFraction,"directPlanetAccretionFraction");
  const captured=i.incomingCircumstellarMassKg*i.captureFraction;
  const retained=captured*i.diskRetentionFraction;
  const direct=captured*(1-i.diskRetentionFraction)*i.directPlanetAccretionFraction;
  const escaped=i.incomingCircumstellarMassKg-captured+captured*(1-i.diskRetentionFraction)*(1-i.directPlanetAccretionFraction);
  const final=i.initialDiskMassKg+retained;
  const error=i.initialDiskMassKg+i.incomingCircumstellarMassKg-(final+direct+escaped);
  return Object.freeze({id:i.id,initialDiskMassKg:i.initialDiskMassKg,incomingMassKg:i.incomingCircumstellarMassKg,capturedMassKg:captured,addedToDiskMassKg:retained,directlyAccretedByPlanetMassKg:direct,escapedMassKg:escaped,finalDiskMassKg:final,massConservationErrorKg:error,caveats:Object.freeze([
    "Capture and retention fractions are explicit closure parameters, not inferred from a hydrodynamic flow solution.",
    "This module accounts mass only; angular momentum, thermal energy, magnetic stresses and gas-dust separation require coupled disk physics.",
    "A zero capture fraction correctly leaves the circumplanetary disk unchanged."
  ])});
}
