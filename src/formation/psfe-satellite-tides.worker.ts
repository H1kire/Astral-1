import init,{evolve_satellite_tides_json} from "./wasm/pkg/psfe_core.js";
import type {RustSatelliteTidalEvolutionInput,RustSatelliteTidalEvolutionSnapshot} from "./wasm-satellite-tides";
type Response={ok:true;result:RustSatelliteTidalEvolutionSnapshot}|{ok:false;error:string};
const scope=self as unknown as {onmessage:((event:MessageEvent<RustSatelliteTidalEvolutionInput>)=>void)|null;postMessage(message:Response):void};
let ready:Promise<unknown>|undefined;
scope.onmessage=async event=>{try{ready??=init();await ready;const result=JSON.parse(evolve_satellite_tides_json(JSON.stringify(event.data))) as RustSatelliteTidalEvolutionSnapshot;scope.postMessage({ok:true,result});}catch(error){scope.postMessage({ok:false,error:error instanceof Error?error.message:String(error)});}};
