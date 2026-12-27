import { evolve_planetary_atmosphere_json, classify_planet_json } from "./wasm/pkg/psfe_core.js";
export interface RustAtmosphereInput {
 id:string;solidMassKg:number;solidRadiusM:number;semiMajorAxisM:number;stellarLuminosityW:number;
 stellarAgeAtStartSeconds:number;evolutionDurationSeconds:number;initialAtmosphereMassKg:number;
 initialAtmosphereComposition:{hydrogenHelium:number;waterVapour:number;carbonDioxide:number;nitrogen:number};
 diskGasAvailableKg:number;diskGasLifetimeSeconds:number;gasAccretionRateLimitKgPerSecond?:number;
 kelvinHelmholtzTimescaleSeconds?:number;maximumEnvelopeToCoreMassRatio?:number;solidVolatileReservoirKg:number;
 outgassingFraction:number;outgassedVolatileComposition:{waterVapour:number;carbonDioxide:number;nitrogen:number};
 xuvSaturatedLuminosityW:number;xuvSaturationDurationSeconds?:number;xuvDecayExponent?:number;escapeEfficiency?:number;
 xuvRadiusFactor?:number;impactEnergyJ?:number;impactElapsedTimeSeconds?:number;impactCouplingEfficiency?:number;
 bondAlbedo?:number;integrationSteps?:number;
}
export interface RustPlanetClassificationInput {
 id:string;massKg:number;physicalRadiusM:number;semiMajorAxisM:number;equilibriumTemperatureK:number;
 gasEnvelopeMassFraction:number;solidComposition:{iron:number;silicates:number;waterIce:number;carbonaceous:number};
 hydrostaticEquilibriumLikely?:boolean;
}
export function runRustAtmosphereEvolution(input:RustAtmosphereInput):unknown{return JSON.parse(evolve_planetary_atmosphere_json(JSON.stringify(input)));}
export function classifyPlanetInRust(input:RustPlanetClassificationInput):unknown{return JSON.parse(classify_planet_json(JSON.stringify(input)));}
