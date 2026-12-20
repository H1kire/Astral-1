//! Planetary material, differentiated interior, bulk structure and thermal evolution.
//! Ported from the TypeScript PSFE reference stages. SI units throughout.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const G: f64 = 6.6743e-11;
const PI4_3: f64 = 4.0 * std::f64::consts::PI / 3.0;

fn positive(v: f64, n: &str) -> Result<(), String> {
    if !v.is_finite() || v <= 0.0 { Err(format!("{n} must be finite and positive.")) } else { Ok(()) }
}
fn non_negative(v: f64, n: &str) -> Result<(), String> {
    if !v.is_finite() || v < 0.0 { Err(format!("{n} must be finite and non-negative.")) } else { Ok(()) }
}
fn tolerance(v: Option<f64>) -> Result<f64, String> {
    let t = v.unwrap_or(1e-9);
    if !t.is_finite() || !(0.0..=1e-3).contains(&t) { return Err("relativeMassTolerance must be between 0 and 1e-3.".into()); }
    Ok(t)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all="kebab-case")]
pub enum MaterialPhase { Solid, Liquid, Gas, Plasma, Mixed, Unknown }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all="kebab-case")]
pub enum MaterialReservoirKind { StellarInterior, StellarAtmosphere, SolidInterior, GasEnvelope, Atmosphere, Surface, Ring, Debris, Other }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct MaterialComponentMass { pub id:String, pub mass_kg:f64, pub phase:MaterialPhase }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct MaterialReservoirInput { pub id:String, pub kind:MaterialReservoirKind, pub mass_kg:f64, pub components:Vec<MaterialComponentMass> }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct BodyMaterialInventoryInput { pub body_id:String, pub total_mass_kg:f64, pub reservoirs:Vec<MaterialReservoirInput>, pub relative_mass_tolerance:Option<f64> }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct BodyMaterialInventory { pub body_id:String, pub total_mass_kg:f64, pub accounted_mass_kg:f64, pub mass_conservation_error_kg:f64, pub reservoirs:Vec<MaterialReservoirInput>, pub component_masses_kg:BTreeMap<String,f64>, pub caveats:Vec<String> }

pub fn create_body_material_inventory(input:&BodyMaterialInventoryInput)->Result<BodyMaterialInventory,String>{
    if input.body_id.trim().is_empty(){return Err("bodyId must not be empty.".into())}
    positive(input.total_mass_kg,"totalMassKg")?;
    let tol=tolerance(input.relative_mass_tolerance)?;
    let mut ids=BTreeSet::new(); let mut components=BTreeMap::new(); let mut accounted=0.0;
    for r in &input.reservoirs {
        if r.id.trim().is_empty() || !ids.insert(r.id.clone()){return Err("Reservoir IDs must be non-empty and unique.".into())}
        positive(r.mass_kg,&format!("{}.massKg",r.id))?;
        if r.components.is_empty(){return Err(format!("{} must contain at least one material component.",r.id))}
        let mut cids=BTreeSet::new(); let mut sum=0.0;
        for c in &r.components {
            if c.id.trim().is_empty() || !cids.insert(c.id.clone()){return Err(format!("{} component IDs must be non-empty and unique.",r.id))}
            non_negative(c.mass_kg,&format!("{}.{}.massKg",r.id,c.id))?;
            sum+=c.mass_kg; *components.entry(c.id.clone()).or_insert(0.0)+=c.mass_kg;
        }
        if (sum-r.mass_kg).abs()>tol*r.mass_kg.max(1.0){return Err(format!("{} component masses do not close the reservoir mass.",r.id))}
        accounted+=r.mass_kg;
    }
    let error=accounted-input.total_mass_kg;
    if error.abs()>tol*input.total_mass_kg.max(1.0){return Err("Material reservoirs do not close the body's total mass.".into())}
    Ok(BodyMaterialInventory{body_id:input.body_id.clone(),total_mass_kg:input.total_mass_kg,accounted_mass_kg:accounted,mass_conservation_error_kg:error,reservoirs:input.reservoirs.clone(),component_masses_kg:components,caveats:vec![
        "This is a conserved material ledger, not by itself a mineral-physics, chemical-equilibrium or equation-of-state model.".into(),
        "Component names are bookkeeping categories; elemental and isotopic abundances must be supplied by a physically resolved source model.".into()
    ]})
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all="kebab-case")]
pub enum CelestialBodyKind { Star, StellarRemnant, Planet, DwarfPlanet, Moon, Asteroid, Comet, RingSystem, DebrisCloud, Disk }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all="kebab-case")]
pub enum StructureGeometry { Spherical, Annular, Irregular, Unresolved }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CelestialMaterialFraction { pub material_id:String, pub mass_fraction:f64 }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CelestialStructureLayerInput {
    pub id:String, pub mass_kg:f64, pub phase:MaterialPhase, pub bulk_density_kg_m3:Option<f64>,
    pub temperature_k:Option<f64>, pub pressure_pa:Option<f64>, pub composition:Vec<CelestialMaterialFraction>
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CelestialBodyStructureInput {
    pub body_id:String, pub body_kind:CelestialBodyKind, pub geometry:StructureGeometry, pub total_mass_kg:f64,
    pub layers:Vec<CelestialStructureLayerInput>, pub relative_mass_tolerance:Option<f64>
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CelestialStructureLayerSnapshot {
    pub id:String, pub mass_kg:f64, pub phase:MaterialPhase, pub bulk_density_kg_m3:Option<f64>,
    pub temperature_k:Option<f64>, pub pressure_pa:Option<f64>, pub composition:Vec<CelestialMaterialFraction>,
    pub inner_radius_m:Option<f64>, pub outer_radius_m:Option<f64>, pub volume_m3:Option<f64>
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CelestialBodyStructureSnapshot {
    pub body_id:String, pub body_kind:CelestialBodyKind, pub geometry:StructureGeometry, pub total_mass_kg:f64,
    pub accounted_mass_kg:f64, pub mass_conservation_error_kg:f64, pub volume_m3:Option<f64>,
    pub equivalent_radius_m:Option<f64>, pub layers:Vec<CelestialStructureLayerSnapshot>, pub caveats:Vec<String>
}
pub fn build_celestial_body_structure(i:&CelestialBodyStructureInput)->Result<CelestialBodyStructureSnapshot,String>{
    if i.body_id.trim().is_empty(){return Err("bodyId must not be empty.".into())}
    positive(i.total_mass_kg,"totalMassKg")?; if i.layers.is_empty(){return Err("At least one structure layer is required.".into())}
    let tol=tolerance(i.relative_mass_tolerance)?; let spherical=i.geometry==StructureGeometry::Spherical;
    let mut ids=BTreeSet::new(); let mut mass=0.0; let mut volume=0.0; let mut layers=Vec::new();
    for l in &i.layers {
        if l.id.trim().is_empty() || !ids.insert(l.id.clone()){return Err("Layer IDs must be non-empty and unique.".into())}
        positive(l.mass_kg,&format!("{}.massKg",l.id))?;
        if let Some(t)=l.temperature_k{positive(t,&format!("{}.temperatureK",l.id))?}
        if let Some(p)=l.pressure_pa{non_negative(p,&format!("{}.pressurePa",l.id))?}
        if l.composition.is_empty(){return Err(format!("{} requires explicit composition fractions.",l.id))}
        let mut mids=BTreeSet::new(); let mut fs=0.0;
        for c in &l.composition {
            if c.material_id.trim().is_empty() || !mids.insert(c.material_id.clone()){return Err(format!("{} material IDs must be non-empty and unique.",l.id))}
            non_negative(c.mass_fraction,&format!("{}.{}.massFraction",l.id,c.material_id))?; fs+=c.mass_fraction;
        }
        if (fs-1.0).abs()>1e-8{return Err(format!("{} composition fractions must sum to one.",l.id))}
        let v=if let Some(d)=l.bulk_density_kg_m3{positive(d,&format!("{}.bulkDensityKgM3",l.id))?;Some(l.mass_kg/d)}else if spherical{return Err(format!("Spherical layer {} requires bulkDensityKgM3.",l.id))}else{None};
        let inner=if spherical{Some((volume/PI4_3).cbrt())}else{None};
        if let Some(x)=v{volume+=x}
        let outer=if spherical{Some((volume/PI4_3).cbrt())}else{None};
        mass+=l.mass_kg;
        layers.push(CelestialStructureLayerSnapshot{id:l.id.clone(),mass_kg:l.mass_kg,phase:l.phase.clone(),bulk_density_kg_m3:l.bulk_density_kg_m3,temperature_k:l.temperature_k,pressure_pa:l.pressure_pa,composition:l.composition.clone(),inner_radius_m:inner,outer_radius_m:outer,volume_m3:v});
    }
    let err=mass-i.total_mass_kg;
    if err.abs()>tol*i.total_mass_kg.max(1.0){return Err("Structure layers do not close the body's total mass.".into())}
    let vol=if spherical{Some(volume)}else{None};
    Ok(CelestialBodyStructureSnapshot{body_id:i.body_id.clone(),body_kind:i.body_kind.clone(),geometry:i.geometry.clone(),total_mass_kg:i.total_mass_kg,accounted_mass_kg:mass,mass_conservation_error_kg:err,volume_m3:vol,equivalent_radius_m:vol.map(|v|(v/PI4_3).cbrt()),layers,caveats:vec![
        "Layer chemistry and state are only as detailed as the explicitly supplied upstream model; no elemental abundances are inferred.".into(),
        "Spherical radii are volume-equivalent concentric shells, not a rotating or tidally distorted hydrostatic solution.".into(),
        "Non-spherical and unresolved geometries intentionally do not receive a fabricated equivalent physical radius.".into()
    ]})
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SolidCompositionFractions { pub iron:f64, pub silicates:f64, pub water_ice:f64, pub carbonaceous:f64 }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct InteriorModelInput {
    pub id:String, pub total_mass_kg:f64, pub gas_envelope_mass_fraction:f64, pub solid_composition:SolidCompositionFractions,
    pub surface_temperature_k:f64, pub mean_geothermal_gradient_k_per_m:Option<f64>,
    pub radial_shell_count_per_layer:Option<usize>, pub maximum_compression_iterations:Option<usize>
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="kebab-case")]
pub enum InteriorLayerKind { IronCore, SilicateMantle, VolatileRichLayer }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct InteriorLayerResult { pub kind:InteriorLayerKind, pub mass_kg:f64, pub mass_fraction_of_solid:f64, pub inner_radius_m:f64, pub outer_radius_m:f64, pub mean_density_kg_m3:f64, pub reference_bulk_modulus_pa:f64 }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct InteriorRadialSample { pub radius_m:f64, pub enclosed_mass_kg:f64, pub density_kg_m3:f64, pub pressure_pa:f64, pub temperature_k:f64, pub layer:InteriorLayerKind }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct InteriorModelSnapshot {
    pub id:String, pub total_mass_kg:f64, pub solid_mass_kg:f64, pub gas_envelope_mass_kg:f64, pub physical_radius_m:f64,
    pub bulk_density_kg_m3:f64, pub central_pressure_pa:f64, pub central_temperature_k:f64, pub layers:Vec<InteriorLayerResult>,
    pub radial_profile:Vec<InteriorRadialSample>, pub mass_conservation_error_kg:f64, pub compression_iterations:usize, pub caveats:Vec<String>
}
#[derive(Clone)] struct LayerDef{kind:InteriorLayerKind,mass:f64,rho0:f64,k:f64}
#[derive(Clone)] struct Shell{layer:usize,mass:f64,rho:f64,ri:f64,ro:f64,enclosed:f64,p:f64}
fn build_shells(ls:&[LayerDef],rhos:&[f64],n:usize)->Vec<Shell>{
    let mut s=Vec::new();
    for (idx,l) in ls.iter().enumerate(){let sm=l.mass/n as f64;for j in 0..n{s.push(Shell{layer:idx,mass:if j+1==n{l.mass-sm*(n-1) as f64}else{sm},rho:rhos[idx],ri:0.0,ro:0.0,enclosed:0.0,p:0.0})}}
    let(mut em,mut ev)=(0.0,0.0);for x in &mut s{let v=x.mass/x.rho;x.ri=(ev/PI4_3).cbrt();ev+=v;x.ro=(ev/PI4_3).cbrt();em+=x.mass;x.enclosed=em;}
    let mut p=0.0;for x in s.iter_mut().rev(){let r=((x.ri+x.ro)/2.0).max(1.0);let m=x.enclosed-x.mass/2.0;let dp=G*m*x.mass/(4.0*std::f64::consts::PI*r.powi(4));x.p=p+dp/2.0;p+=dp;}s
}
pub fn model_planetary_interior(i:&InteriorModelInput)->Result<InteriorModelSnapshot,String>{
    if i.id.trim().is_empty(){return Err("id must not be empty.".into())}
    positive(i.total_mass_kg,"totalMassKg")?;positive(i.surface_temperature_k,"surfaceTemperatureK")?;
    let f=i.gas_envelope_mass_fraction;if !f.is_finite()||!(0.0..=1.0).contains(&f){return Err("gasEnvelopeMassFraction must be between 0 and 1.".into())}
    let c=&i.solid_composition;let fs=[c.iron,c.silicates,c.water_ice,c.carbonaceous];if fs.iter().any(|x|!x.is_finite()||*x<0.0||*x>1.0)||(fs.iter().sum::<f64>()-1.0).abs()>1e-6{return Err("Solid composition fractions must be between 0 and 1 and sum to 1.".into())}
    let grad=i.mean_geothermal_gradient_k_per_m.unwrap_or(5e-4);positive(grad,"meanGeothermalGradientKPerM")?;
    let n=i.radial_shell_count_per_layer.unwrap_or(32);if !(8..=128).contains(&n){return Err("radialShellCountPerLayer must be an integer from 8 to 128.".into())}
    let maxit=i.maximum_compression_iterations.unwrap_or(12);if maxit==0||maxit>40{return Err("maximumCompressionIterations must be an integer from 1 to 40.".into())}
    let solid=i.total_mass_kg*(1.0-f);if solid<=0.0{return Err("A solid interior requires a non-zero solid mass.".into())}
    let im=solid*c.iron;let sm=solid*c.silicates;let wm=solid*c.water_ice;let cm=solid*c.carbonaceous;let vm=wm+cm;
    let mut ls=Vec::new();if im>0.0{ls.push(LayerDef{kind:InteriorLayerKind::IronCore,mass:im,rho0:7800.0,k:160e9})}
    if sm>0.0{ls.push(LayerDef{kind:InteriorLayerKind::SilicateMantle,mass:sm,rho0:3500.0,k:250e9})}
    if vm>0.0{let v=wm/1200.0+cm/1600.0;ls.push(LayerDef{kind:InteriorLayerKind::VolatileRichLayer,mass:vm,rho0:vm/v,k:15e9})}
    if ls.is_empty(){return Err("At least one solid material component is required.".into())}
    let mut rho:Vec<f64>=ls.iter().map(|x|x.rho0).collect();let mut iterations=0;
    for _ in 0..maxit{let shells=build_shells(&ls,&rho,n);let mut change:f64=0.0;for (idx,l) in ls.iter().enumerate(){let vals:Vec<&Shell>=shells.iter().filter(|s|s.layer==idx).collect();let mean=vals.iter().map(|s|s.p).sum::<f64>()/vals.len() as f64;let next=l.rho0*(1.0+(mean/l.k).min(2.0));change=change.max((next-rho[idx]).abs()/rho[idx]);rho[idx]=next;}iterations+=1;if change<1e-7{break}}
    let shells=build_shells(&ls,&rho,n);let last=shells.last().unwrap();let radius=last.ro;
    let central=shells[0].p+G*shells[0].enclosed*shells[0].mass/(8.0*std::f64::consts::PI*(shells[0].ri+shells[0].ro/2.0).max(1.0).powi(4));
    let mut layers=Vec::new();for (idx,l) in ls.iter().enumerate(){let a=shells.iter().find(|s|s.layer==idx).unwrap();let b=shells.iter().rev().find(|s|s.layer==idx).unwrap();layers.push(InteriorLayerResult{kind:l.kind.clone(),mass_kg:l.mass,mass_fraction_of_solid:l.mass/solid,inner_radius_m:a.ri,outer_radius_m:b.ro,mean_density_kg_m3:rho[idx],reference_bulk_modulus_pa:l.k})}
    let profile=shells.iter().map(|s|{let r=(s.ri+s.ro)/2.0;InteriorRadialSample{radius_m:r,enclosed_mass_kg:s.enclosed,density_kg_m3:s.rho,pressure_pa:s.p,temperature_k:i.surface_temperature_k+grad*(radius-r),layer:ls[s.layer].kind.clone()}}).collect();
    let accounted=ls.iter().map(|l|l.mass).sum::<f64>();
    Ok(InteriorModelSnapshot{id:i.id.clone(),total_mass_kg:i.total_mass_kg,solid_mass_kg:solid,gas_envelope_mass_kg:i.total_mass_kg-solid,physical_radius_m:radius,bulk_density_kg_m3:solid/(PI4_3*radius.powi(3)),central_pressure_pa:central.max(shells[0].p),central_temperature_k:i.surface_temperature_k+grad*radius,layers,radial_profile:profile,mass_conservation_error_kg:accounted-solid,compression_iterations:iterations,caveats:vec![
        "Spherical hydrostatic structure; rotation, tides, nonsphericity and lateral mantle convection are omitted.".into(),
        "Three bulk reservoirs are used: iron, silicates, and a combined water/carbonaceous volatile-rich layer.".into(),
        "Pressure compression uses a capped linearized bulk-modulus closure; high-pressure phase transitions and mineral-specific equations of state are not resolved.".into(),
        "Temperature is a prescribed mean radial geothermal gradient; this is not a time-dependent thermal-convection solver.".into(),
        "The gas envelope is accounted for in the mass budget but its radial structure is modeled separately by Stage 7B.".into()
    ]})
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct PlanetaryThermalEvolutionInput {
    pub id:String,pub solid_mass_kg:f64,pub physical_radius_m:f64,pub initial_interior_temperature_k:f64,
    pub equilibrium_temperature_k:f64,pub initial_radiogenic_power_w:f64,pub radiogenic_half_life_seconds:f64,
    pub thermal_relaxation_time_seconds:f64,pub evolution_duration_seconds:f64,
    pub specific_heat_capacity_j_per_kg_k:Option<f64>,pub integration_steps:Option<usize>
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct ThermalHistoryFrame {pub elapsed_time_seconds:f64,pub interior_temperature_k:f64,pub radiogenic_power_w:f64,pub cooling_power_w:f64,pub surface_heat_flux_wm2:f64}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct PlanetaryThermalEvolutionSnapshot {
    pub id:String,pub final_age_interval_seconds:f64,pub initial_interior_temperature_k:f64,pub final_interior_temperature_k:f64,
    pub equilibrium_temperature_k:f64,pub initial_radiogenic_power_w:f64,pub final_radiogenic_power_w:f64,
    pub radiogenic_energy_added_j:f64,pub energy_radiated_j:f64,pub thermal_energy_change_j:f64,pub energy_conservation_error_j:f64,
    pub final_surface_heat_flux_wm2:f64,pub history:Vec<ThermalHistoryFrame>,pub integration_step_count:usize,pub caveats:Vec<String>
}
pub fn evolve_planetary_thermal_state(i:&PlanetaryThermalEvolutionInput)->Result<PlanetaryThermalEvolutionSnapshot,String>{
    if i.id.trim().is_empty(){return Err("id must not be empty.".into())}
    positive(i.solid_mass_kg,"solidMassKg")?;positive(i.physical_radius_m,"physicalRadiusM")?;
    positive(i.initial_interior_temperature_k,"initialInteriorTemperatureK")?;positive(i.equilibrium_temperature_k,"equilibriumTemperatureK")?;
    non_negative(i.initial_radiogenic_power_w,"initialRadiogenicPowerW")?;positive(i.radiogenic_half_life_seconds,"radiogenicHalfLifeSeconds")?;
    positive(i.thermal_relaxation_time_seconds,"thermalRelaxationTimeSeconds")?;positive(i.evolution_duration_seconds,"evolutionDurationSeconds")?;
    if i.initial_interior_temperature_k<i.equilibrium_temperature_k{return Err("initialInteriorTemperatureK must be at least equilibriumTemperatureK.".into())}
    let cp=i.specific_heat_capacity_j_per_kg_k.unwrap_or(1000.0);positive(cp,"specificHeatCapacityJPerKgK")?;
    let n=i.integration_steps.unwrap_or(256);if !(32..=4096).contains(&n){return Err("integrationSteps must be an integer from 32 to 4096.".into())}
    let heat=i.solid_mass_kg*cp;let area=4.0*std::f64::consts::PI*i.physical_radius_m.powi(2);
    let decay=std::f64::consts::LN_2/i.radiogenic_half_life_seconds;let dt=i.evolution_duration_seconds/n as f64;
    let relax=(-dt/i.thermal_relaxation_time_seconds).exp();let response=i.thermal_relaxation_time_seconds*(1.0-relax);
    let rad_at=|t:f64|i.initial_radiogenic_power_w*(-decay*t).exp();
    let mut temp=i.initial_interior_temperature_k;let mut added=0.0;let mut radiated=0.0;let mut hist=Vec::with_capacity(n+1);
    let record=|elapsed:f64,temp:f64,h:&mut Vec<ThermalHistoryFrame>|{let p=rad_at(elapsed);let cool=heat*(temp-i.equilibrium_temperature_k)/i.thermal_relaxation_time_seconds;h.push(ThermalHistoryFrame{elapsed_time_seconds:elapsed,interior_temperature_k:temp,radiogenic_power_w:p,cooling_power_w:cool,surface_heat_flux_wm2:cool.max(0.0)/area})};
    record(0.0,temp,&mut hist);
    for step in 0..n{let elapsed=step as f64*dt;let avg=i.initial_radiogenic_power_w*(-decay*elapsed).exp()*(1.0-(-decay*dt).exp())/(decay*dt);let e=avg*dt;let next=i.equilibrium_temperature_k+(temp-i.equilibrium_temperature_k)*relax+(avg/heat)*response;let change=heat*(next-temp);added+=e;radiated+=e-change;temp=temp.max(i.equilibrium_temperature_k).max(next);record((step+1) as f64*dt,temp,&mut hist);}
    let change=heat*(temp-i.initial_interior_temperature_k);let error=added-radiated-change;let last=hist.last().unwrap();
    Ok(PlanetaryThermalEvolutionSnapshot{id:i.id.clone(),final_age_interval_seconds:i.evolution_duration_seconds,initial_interior_temperature_k:i.initial_interior_temperature_k,final_interior_temperature_k:temp,equilibrium_temperature_k:i.equilibrium_temperature_k,initial_radiogenic_power_w:i.initial_radiogenic_power_w,final_radiogenic_power_w:last.radiogenic_power_w,radiogenic_energy_added_j:added,energy_radiated_j:radiated,thermal_energy_change_j:change,energy_conservation_error_j:error,final_surface_heat_flux_wm2:last.surface_heat_flux_wm2,history:hist,integration_step_count:n,caveats:vec![
        "The interior is represented as one bulk thermal reservoir; core and mantle temperatures are not independently evolved.".into(),
        "Cooling is a calibrated first-order relaxation term, not resolved mantle convection, conduction or boundary-layer physics.".into(),
        "Radiogenic heating is represented by one effective exponentially decaying power source, not isotope-by-isotope abundances.".into(),
        "Tidal heating, latent heat, differentiation energy, impacts during the interval and phase transitions are omitted.".into(),
        "The equilibrium temperature is an external lower-bound forcing; atmospheric greenhouse feedback is not coupled in this stage.".into()
    ]})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn material_ledger_closes_and_rejects_missing_mass(){
        let i=BodyMaterialInventoryInput{body_id:"p".into(),total_mass_kg:10.0,relative_mass_tolerance:None,reservoirs:vec![MaterialReservoirInput{id:"solid".into(),kind:MaterialReservoirKind::SolidInterior,mass_kg:7.0,components:vec![MaterialComponentMass{id:"iron".into(),mass_kg:7.0,phase:MaterialPhase::Solid}]},MaterialReservoirInput{id:"gas".into(),kind:MaterialReservoirKind::GasEnvelope,mass_kg:3.0,components:vec![MaterialComponentMass{id:"h2".into(),mass_kg:3.0,phase:MaterialPhase::Gas}]}]};
        assert!(create_body_material_inventory(&i).is_ok());let mut bad=i.clone();bad.total_mass_kg=11.0;assert!(create_body_material_inventory(&bad).is_err());
    }
    #[test] fn structure_uses_explicit_density_and_no_fake_non_spherical_radius(){
        let i=CelestialBodyStructureInput{body_id:"p".into(),body_kind:CelestialBodyKind::Planet,geometry:StructureGeometry::Spherical,total_mass_kg:10.0,relative_mass_tolerance:None,layers:vec![CelestialStructureLayerInput{id:"core".into(),mass_kg:10.0,phase:MaterialPhase::Solid,bulk_density_kg_m3:Some(5000.0),temperature_k:None,pressure_pa:None,composition:vec![CelestialMaterialFraction{material_id:"iron".into(),mass_fraction:1.0}]}]};
        assert!(build_celestial_body_structure(&i).unwrap().equivalent_radius_m.unwrap()>0.0);
        let mut ann=i.clone();ann.geometry=StructureGeometry::Annular;assert!(build_celestial_body_structure(&ann).unwrap().equivalent_radius_m.is_none());
    }
    #[test] fn interior_preserves_solid_mass_and_radial_order(){
        let i=InteriorModelInput{id:"earthlike".into(),total_mass_kg:5.9722e24,gas_envelope_mass_fraction:0.0,solid_composition:SolidCompositionFractions{iron:0.32,silicates:0.48,water_ice:0.15,carbonaceous:0.05},surface_temperature_k:288.0,mean_geothermal_gradient_k_per_m:None,radial_shell_count_per_layer:Some(8),maximum_compression_iterations:None};
        let x=model_planetary_interior(&i).unwrap();assert!((x.solid_mass_kg-i.total_mass_kg).abs()/i.total_mass_kg<1e-12);assert!(x.radial_profile.windows(2).all(|w|w[0].radius_m<w[1].radius_m));assert!(x.physical_radius_m>0.0);
    }
    #[test] fn thermal_energy_ledger_closes(){
        let i=PlanetaryThermalEvolutionInput{id:"p".into(),solid_mass_kg:5e24,physical_radius_m:6e6,initial_interior_temperature_k:2000.0,equilibrium_temperature_k:300.0,initial_radiogenic_power_w:1e13,radiogenic_half_life_seconds:1e17,thermal_relaxation_time_seconds:1e16,evolution_duration_seconds:1e15,specific_heat_capacity_j_per_kg_k:None,integration_steps:Some(64)};
        let x=evolve_planetary_thermal_state(&i).unwrap();assert!(x.energy_conservation_error_j.abs()<1e-8*x.radiogenic_energy_added_j.max(1.0));assert_eq!(x.history.len(),65);
    }
}