import init,{evolve_planetary_atmosphere_json,classify_planet_json} from "./wasm/pkg/psfe_core.js";
import type {RustAtmosphereInput,RustPlanetClassificationInput} from "./wasm-planetary-evolution";
type Request={operation:"atmosphere";input:RustAtmosphereInput}|{operation:"classification";input:RustPlanetClassificationInput};
type Response={ok:true;operation:Request["operation"];result:unknown}|{ok:false;error:string};
const scope=self as unknown as {onmessage:((event:MessageEvent<Request>)=>void)|null;postMessage(message:Response):void};
let ready:Promise<unknown>|undefined;
scope.onmessage=async event=>{try{ready??=init();await ready;const {operation,input}=event.data;const json=operation==="atmosphere"?evolve_planetary_atmosphere_json(JSON.stringify(input)):classify_planet_json(JSON.stringify(input));scope.postMessage({ok:true,operation,result:JSON.parse(json)});}catch(error){scope.postMessage({ok:false,error:error instanceof Error?error.message:String(error)});}};
