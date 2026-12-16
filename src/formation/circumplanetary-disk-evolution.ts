/**
 * PSFE — Circumplanetary Disk Evolution.
 * Time-integrated mass reservoirs for disk survival, accretion, stripping,
 * photoevaporation and transfer to another planet's disk.
 */
export interface CircumplanetaryDiskEvolutionInput {
  id:string; initialDiskMassKg:number; durationSeconds:number;
  planetAccretionRateKgPerSecond:number; photoevaporationRateKgPerSecond:number;
  tidalStrippingRateKgPerSecond:number; transferToOtherDiskRateKgPerSecond:number;
  /** Fraction of stripped/transfer material that remains bound to the stellar disk. */
  returnToCircumstellarDiskFraction:number;
}
export interface CircumplanetaryDiskEvolutionResult {
  id:string; initialMassKg:number; durationSeconds:number; requestedPlanetAccretionKg:number;
  requestedPhotoevaporationKg:number; requestedTidalStrippingKg:number; requestedTransferKg:number;
  actualPlanetAccretionKg:number; actualPhotoevaporationKg:number; actualTidalStrippingKg:number;
  actualTransferKg:number; returnedToCircumstellarDiskKg:number; lostFromSystemKg:number;
  finalDiskMassKg:number; massConservationErrorKg:number;
  state:"depleted"|"surviving"; caveats:readonly string[];
}
const nonneg=(v:number,n:string)=>{if(!Number.isFinite(v)||v<0)throw new RangeError(n+" must be finite and non-negative.");};
export function evolveCircumplanetaryDisk(i:CircumplanetaryDiskEvolutionInput):CircumplanetaryDiskEvolutionResult {
  if(!i.id.trim())throw new RangeError("id must not be empty.");
  for(const [v,n] of [[i.initialDiskMassKg,"initialDiskMassKg"],[i.durationSeconds,"durationSeconds"],[i.planetAccretionRateKgPerSecond,"planetAccretionRateKgPerSecond"],[i.photoevaporationRateKgPerSecond,"photoevaporationRateKgPerSecond"],[i.tidalStrippingRateKgPerSecond,"tidalStrippingRateKgPerSecond"],[i.transferToOtherDiskRateKgPerSecond,"transferToOtherDiskRateKgPerSecond"]] as const)nonneg(v,n);
  if(!Number.isFinite(i.returnToCircumstellarDiskFraction)||i.returnToCircumstellarDiskFraction<0||i.returnToCircumstellarDiskFraction>1)throw new RangeError("returnToCircumstellarDiskFraction must be within [0,1].");
  const requested=[i.planetAccretionRateKgPerSecond,i.photoevaporationRateKgPerSecond,i.tidalStrippingRateKgPerSecond,i.transferToOtherDiskRateKgPerSecond].map(x=>x*i.durationSeconds);
  const total=requested.reduce((a,b)=>a+b,0),scale=total>i.initialDiskMassKg&&total>0?i.initialDiskMassKg/total:1;
  const [planet,photo,tidal,transfer]=requested.map(x=>x*scale);
  // Transfer is an internal hand-off to another circumplanetary disk, not a loss
  // to the stellar disk. Only the stripped fraction can return to the circumstellar reservoir.
  const returned=tidal*i.returnToCircumstellarDiskFraction;
  const lost=photo+(tidal-returned);
  const final=Math.max(0,i.initialDiskMassKg-planet-photo-tidal-transfer);
  const error=i.initialDiskMassKg-(final+planet+transfer+lost+returned);
  return Object.freeze({id:i.id,initialMassKg:i.initialDiskMassKg,durationSeconds:i.durationSeconds,requestedPlanetAccretionKg:requested[0],requestedPhotoevaporationKg:requested[1],requestedTidalStrippingKg:requested[2],requestedTransferKg:requested[3],actualPlanetAccretionKg:planet,actualPhotoevaporationKg:photo,actualTidalStrippingKg:tidal,actualTransferKg:transfer,returnedToCircumstellarDiskKg:returned,lostFromSystemKg:lost,finalDiskMassKg:final,massConservationErrorKg:error,state:final>0?"surviving":"depleted",caveats:Object.freeze([
    "This is a conservative, rate-integrated reservoir model; it does not solve 2D/3D gas hydrodynamics or tidal spiral waves.",
    "Rates are supplied by upstream environment/encounter models and proportionally limited when the requested removal exceeds available disk mass.",
    "Transferred mass is routed to the receiving disk by the caller; this result records the donor-side ledger only.",
    "A disk may survive, be depleted, or transfer all available material. No minimum disk mass or moon count is imposed."
  ])});
}
