import {
  create_body_material_inventory_json,
  build_celestial_body_structure_json,
  model_planetary_interior_json,
  evolve_planetary_thermal_state_json
} from "./wasm/pkg/psfe_core.js";

export type RustMaterialInventoryInput = {
  bodyId: string; totalMassKg: number; relativeMassTolerance?: number;
  reservoirs: Array<{ id: string; kind: "stellar-interior"|"stellar-atmosphere"|"solid-interior"|"gas-envelope"|"atmosphere"|"surface"|"ring"|"debris"|"other"; massKg: number; components: Array<{id:string;massKg:number;phase:"solid"|"liquid"|"gas"|"plasma"|"mixed"|"unknown"}> }>;
};
export type RustCelestialStructureInput = {
  bodyId:string; bodyKind:"star"|"stellar-remnant"|"planet"|"dwarf-planet"|"moon"|"asteroid"|"comet"|"ring-system"|"debris-cloud"|"disk";
  geometry:"spherical"|"annular"|"irregular"|"unresolved"; totalMassKg:number; relativeMassTolerance?:number;
  layers:Array<{id:string;massKg:number;phase:"solid"|"liquid"|"gas"|"plasma"|"mixed"|"unknown";bulkDensityKgM3?:number;temperatureK?:number;pressurePa?:number;composition:Array<{materialId:string;massFraction:number}>}>;
};
export type RustInteriorInput = {
  id:string;totalMassKg:number;gasEnvelopeMassFraction:number;
  solidComposition:{iron:number;silicates:number;waterIce:number;carbonaceous:number};
  surfaceTemperatureK:number;meanGeothermalGradientKPerM?:number;radialShellCountPerLayer?:number;maximumCompressionIterations?:number;
};
export type RustThermalInput = {
  id:string;solidMassKg:number;physicalRadiusM:number;initialInteriorTemperatureK:number;equilibriumTemperatureK:number;
  initialRadiogenicPowerW:number;radiogenicHalfLifeSeconds:number;thermalRelaxationTimeSeconds:number;evolutionDurationSeconds:number;
  specificHeatCapacityJPerKgK?:number;integrationSteps?:number;
};
export function runRustMaterialInventory(input:RustMaterialInventoryInput):unknown{return JSON.parse(create_body_material_inventory_json(JSON.stringify(input)));}
export function runRustCelestialStructure(input:RustCelestialStructureInput):unknown{return JSON.parse(build_celestial_body_structure_json(JSON.stringify(input)));}
export function runRustPlanetaryInterior(input:RustInteriorInput):unknown{return JSON.parse(model_planetary_interior_json(JSON.stringify(input)));}
export function runRustPlanetaryThermalEvolution(input:RustThermalInput):unknown{return JSON.parse(evolve_planetary_thermal_state_json(JSON.stringify(input)));}
