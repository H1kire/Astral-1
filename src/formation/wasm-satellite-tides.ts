/** Typed bridge for the Rust/WASM parent-satellite tidal evolution stage. */
import { evolve_satellite_tides_json } from "./wasm/pkg/psfe_core.js";
export interface RustSatelliteTidalEvolutionInput {
 id:string; parentMassKg:number; parentRadiusM:number; parentSemiMajorAxisM:number; stellarMassKg:number;
 parentSpinAngularVelocityRadPerSecond:number; parentMomentOfInertiaFactor?:number;
 satelliteMassKg:number; satelliteRadiusM:number; satelliteSemiMajorAxisM:number; satelliteBulkDensityKgM3:number;
 loveNumberK2:number; tidalQualityFactorQ:number; evolutionDurationSeconds:number; integrationSteps?:number;
}
export interface RustSatelliteTidalHistoryFrame {
 elapsedTimeSeconds:number; semiMajorAxisM:number; parentSpinAngularVelocityRadPerSecond:number;
 meanMotionRadPerSecond:number; tidalTorqueNm:number; orbitalAngularMomentumKgM2PerSecond:number;
 parentSpinAngularMomentumKgM2PerSecond:number; totalAngularMomentumKgM2PerSecond:number; totalMechanicalEnergyJ:number;
}
export interface RustSatelliteTidalEvolutionSnapshot {
 id:string; initialSemiMajorAxisM:number; finalSemiMajorAxisM:number;
 initialParentSpinAngularVelocityRadPerSecond:number; finalParentSpinAngularVelocityRadPerSecond:number;
 initialOrbitalAngularMomentumKgM2PerSecond:number; finalOrbitalAngularMomentumKgM2PerSecond:number;
 initialTotalAngularMomentumKgM2PerSecond:number; finalTotalAngularMomentumKgM2PerSecond:number;
 angularMomentumConservationErrorKgM2PerSecond:number; initialMechanicalEnergyJ:number; finalMechanicalEnergyJ:number;
 dissipatedMechanicalEnergyJ:number; fluidRocheLimitM:number; stableOuterRadiusM:number;
 finalOrbitalPeriodSeconds:number; terminalEvent:"synchronized"|"roche-limit"|"hill-stability-limit"|"completed";
 integrationStepCount:number; history:RustSatelliteTidalHistoryFrame[]; caveats:string[];
}
export function runRustSatelliteTidalEvolution(input:RustSatelliteTidalEvolutionInput):RustSatelliteTidalEvolutionSnapshot {
 return JSON.parse(evolve_satellite_tides_json(JSON.stringify(input))) as RustSatelliteTidalEvolutionSnapshot;
}
export function runRustSatelliteTidalEvolutionInWorker(input:RustSatelliteTidalEvolutionInput):Promise<RustSatelliteTidalEvolutionSnapshot>{
 if(typeof Worker==="undefined")return Promise.reject(new Error("Web Workers are unavailable in this environment."));
 const worker=new Worker(new URL("./psfe-satellite-tides.worker.ts",import.meta.url),{type:"module"});
 return new Promise((resolve,reject)=>{let settled=false;const finish=(fn:()=>void)=>{if(settled)return;settled=true;worker.terminate();fn();};
 worker.onmessage=(event:MessageEvent<{ok:true;result:RustSatelliteTidalEvolutionSnapshot}|{ok:false;error:string}>)=>{const r=event.data;if(r.ok)finish(()=>resolve(r.result));else finish(()=>reject(new Error(r.error)));};
 worker.onerror=e=>finish(()=>reject(new Error(e.message||"PSFE Rust satellite-tides worker failed.")));worker.postMessage(input);});
}
