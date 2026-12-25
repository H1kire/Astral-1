import init, {
  create_body_material_inventory_json,
  build_celestial_body_structure_json,
  model_planetary_interior_json,
  evolve_planetary_thermal_state_json
} from "./wasm/pkg/psfe_core.js";
import type { RustMaterialInventoryInput, RustCelestialStructureInput, RustInteriorInput, RustThermalInput } from "./wasm-planetary-physics";

type Request =
 | { operation:"material-inventory"; input:RustMaterialInventoryInput }
 | { operation:"body-structure"; input:RustCelestialStructureInput }
 | { operation:"planetary-interior"; input:RustInteriorInput }
 | { operation:"thermal-evolution"; input:RustThermalInput };
type Response = {ok:true;operation:Request["operation"];result:unknown}|{ok:false;error:string};
const scope=self as unknown as {onmessage:((event:MessageEvent<Request>)=>void)|null;postMessage(message:Response):void};
let ready:Promise<unknown>|undefined;
scope.onmessage=async(event)=>{
 try{
  ready??=init();await ready;
  const {operation,input}=event.data;let json:string;
  switch(operation){
   case "material-inventory":json=create_body_material_inventory_json(JSON.stringify(input));break;
   case "body-structure":json=build_celestial_body_structure_json(JSON.stringify(input));break;
   case "planetary-interior":json=model_planetary_interior_json(JSON.stringify(input));break;
   case "thermal-evolution":json=evolve_planetary_thermal_state_json(JSON.stringify(input));break;
  }
  scope.postMessage({ok:true,operation,result:JSON.parse(json)});
 }catch(error){scope.postMessage({ok:false,error:error instanceof Error?error.message:String(error)});}
};
