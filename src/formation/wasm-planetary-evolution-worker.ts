import type {RustAtmosphereInput,RustPlanetClassificationInput} from "./wasm-planetary-evolution";
type WorkerResponse={ok:true;operation:"atmosphere"|"classification";result:unknown}|{ok:false;error:string};
export function runPlanetaryEvolutionInRustWorker(operation:"atmosphere",input:RustAtmosphereInput):Promise<unknown>;
export function runPlanetaryEvolutionInRustWorker(operation:"classification",input:RustPlanetClassificationInput):Promise<unknown>;
export function runPlanetaryEvolutionInRustWorker(operation:"atmosphere"|"classification",input:RustAtmosphereInput|RustPlanetClassificationInput):Promise<unknown>{
 if(typeof Worker==="undefined")return Promise.reject(new Error("Web Workers are unavailable in this environment."));
 const worker=new Worker(new URL("./psfe-planetary-evolution.worker.ts",import.meta.url),{type:"module"});
 return new Promise((resolve,reject)=>{let settled=false;const finish=(fn:()=>void)=>{if(settled)return;settled=true;worker.terminate();fn();};
 worker.onmessage=(event:MessageEvent<WorkerResponse>)=>{const r=event.data;if(r.ok)finish(()=>resolve(r.result));else finish(()=>reject(new Error(r.error)));};
 worker.onerror=event=>finish(()=>reject(new Error(event.message||"PSFE planetary-evolution worker failed.")));
 worker.postMessage({operation,input} as never);});
}
