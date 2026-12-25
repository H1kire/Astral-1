use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const G:f64=6.67430e-11;
const K_B:f64=1.380649e-23;
const M_P:f64=1.67262192369e-27;
const SIGMA:f64=5.670374419e-8;
const YEAR:f64=31_557_600.0;
const M_EARTH:f64=5.9722e24;
const SPECIES:[f64;4]=[2.3*M_P,18.0*M_P,44.0*M_P,28.0*M_P];

#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct AtmosphericSpeciesFractions { pub hydrogen_helium:f64,pub water_vapour:f64,pub carbon_dioxide:f64,pub nitrogen:f64 }
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct VolatileSpeciesFractions { pub water_vapour:f64,pub carbon_dioxide:f64,pub nitrogen:f64 }
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct AtmosphereEvolutionInput {
 pub id:String,pub solid_mass_kg:f64,pub solid_radius_m:f64,pub semi_major_axis_m:f64,pub stellar_luminosity_w:f64,
 pub stellar_age_at_start_seconds:f64,pub evolution_duration_seconds:f64,pub initial_atmosphere_mass_kg:f64,
 pub initial_atmosphere_composition:AtmosphericSpeciesFractions,pub disk_gas_available_kg:f64,pub disk_gas_lifetime_seconds:f64,
 pub gas_accretion_rate_limit_kg_per_second:Option<f64>,pub kelvin_helmholtz_timescale_seconds:Option<f64>,
 pub maximum_envelope_to_core_mass_ratio:Option<f64>,pub solid_volatile_reservoir_kg:f64,pub outgassing_fraction:f64,
 pub outgassed_volatile_composition:VolatileSpeciesFractions,pub xuv_saturated_luminosity_w:f64,
 pub xuv_saturation_duration_seconds:Option<f64>,pub xuv_decay_exponent:Option<f64>,pub escape_efficiency:Option<f64>,
 pub xuv_radius_factor:Option<f64>,pub impact_energy_j:Option<f64>,pub impact_elapsed_time_seconds:Option<f64>,
 pub impact_coupling_efficiency:Option<f64>,pub bond_albedo:Option<f64>,pub integration_steps:Option<usize>
}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq,Default)]
#[serde(rename_all="camelCase")]
pub struct AtmosphericMassInventory { pub hydrogen_helium_kg:f64,pub water_vapour_kg:f64,pub carbon_dioxide_kg:f64,pub nitrogen_kg:f64 }
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct AtmosphericHistoryFrame { pub elapsed_time_seconds:f64,pub atmospheric_mass_kg:f64,pub surface_pressure_pa:f64,pub xuv_luminosity_w:f64,pub gas_captured_kg:f64,pub mass_escaped_kg:f64,pub mass_stripped_by_impact_kg:f64 }
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct AtmosphereEvolutionSnapshot {
 pub id:String,pub final_age_seconds:f64,pub solid_mass_kg:f64,pub final_planet_mass_kg:f64,pub atmospheric_mass_kg:f64,
 pub gas_envelope_mass_kg:f64,pub secondary_atmosphere_mass_kg:f64,pub species_mass_kg:AtmosphericMassInventory,
 pub gas_captured_kg:f64,pub outgassed_volatile_mass_kg:f64,pub mass_escaped_kg:f64,pub mass_stripped_by_impact_kg:f64,
 pub mass_conservation_error_kg:f64,pub equilibrium_temperature_k:f64,pub surface_pressure_pa:f64,
 pub atmospheric_scale_height_m:f64,pub mean_molecular_mass_kg:f64,pub jeans_parameter:AtmosphericSpeciesFractions,
 pub history:Vec<AtmosphericHistoryFrame>,pub integration_step_count:usize,pub caveats:Vec<String>
}
fn positive(x:f64,n:&str)->Result<(),String>{if !x.is_finite()||x<=0.0{Err(format!("{n} must be finite and positive."))}else{Ok(())}}
fn nonneg(x:f64,n:&str)->Result<(),String>{if !x.is_finite()||x<0.0{Err(format!("{n} must be finite and non-negative."))}else{Ok(())}}
fn frac(x:f64,n:&str)->Result<(),String>{if !x.is_finite()||!(0.0..=1.0).contains(&x){Err(format!("{n} must be between 0 and 1."))}else{Ok(())}}
fn total(a:&AtmosphericMassInventory)->f64{a.hydrogen_helium_kg+a.water_vapour_kg+a.carbon_dioxide_kg+a.nitrogen_kg}
fn normalize(v:&[f64],name:&str)->Result<(),String>{let mut s=0.0;for (i,x) in v.iter().enumerate(){frac(*x,&format!("{name}[{i}]"))?;s+=x;}if (s-1.0).abs()>1e-6{Err(format!("{name} fractions must sum to 1."))}else{Ok(())}}
fn remove(a:&mut AtmosphericMassInventory,amount:f64)->f64{let before=total(a);if before<=0.0||amount<=0.0{return 0.0}let r=amount.min(before);let f=(before-r)/before;a.hydrogen_helium_kg*=f;a.water_vapour_kg*=f;a.carbon_dioxide_kg*=f;a.nitrogen_kg*=f;r}
fn xuv(l:f64,age:f64,sat:f64,exp:f64)->f64{if age<=sat{l}else{l*(age/sat).powf(-exp)}}
pub fn evolve_planetary_atmosphere(i:&AtmosphereEvolutionInput)->Result<AtmosphereEvolutionSnapshot,String>{
 if i.id.trim().is_empty(){return Err("id must not be empty.".into())}
 for (v,n) in [(i.solid_mass_kg,"solidMassKg"),(i.solid_radius_m,"solidRadiusM"),(i.semi_major_axis_m,"semiMajorAxisM"),(i.stellar_luminosity_w,"stellarLuminosityW"),(i.evolution_duration_seconds,"evolutionDurationSeconds")]{positive(v,n)?}
 for (v,n) in [(i.stellar_age_at_start_seconds,"stellarAgeAtStartSeconds"),(i.initial_atmosphere_mass_kg,"initialAtmosphereMassKg"),(i.disk_gas_available_kg,"diskGasAvailableKg"),(i.disk_gas_lifetime_seconds,"diskGasLifetimeSeconds"),(i.solid_volatile_reservoir_kg,"solidVolatileReservoirKg"),(i.xuv_saturated_luminosity_w,"xuvSaturatedLuminosityW")]{nonneg(v,n)?}
 if let Some(v)=i.gas_accretion_rate_limit_kg_per_second{nonneg(v,"gasAccretionRateLimitKgPerSecond")?}
 frac(i.outgassing_fraction,"outgassingFraction")?;
 normalize(&[i.initial_atmosphere_composition.hydrogen_helium,i.initial_atmosphere_composition.water_vapour,i.initial_atmosphere_composition.carbon_dioxide,i.initial_atmosphere_composition.nitrogen],"initialAtmosphereComposition")?;
 normalize(&[i.outgassed_volatile_composition.water_vapour,i.outgassed_volatile_composition.carbon_dioxide,i.outgassed_volatile_composition.nitrogen],"outgassedVolatileComposition")?;
 if i.disk_gas_lifetime_seconds>i.evolution_duration_seconds{return Err("diskGasLifetimeSeconds must not exceed evolutionDurationSeconds.".into())}
 if i.solid_volatile_reservoir_kg>i.solid_mass_kg{return Err("solidVolatileReservoirKg cannot exceed solidMassKg.".into())}
 let kh=i.kelvin_helmholtz_timescale_seconds.unwrap_or(1e7*YEAR*(i.solid_mass_kg/(5.0*M_EARTH)).powf(-3.0));
 let maxratio=i.maximum_envelope_to_core_mass_ratio.unwrap_or(10.0);
 let sat=i.xuv_saturation_duration_seconds.unwrap_or(100e6*YEAR);let decay=i.xuv_decay_exponent.unwrap_or(1.3);
 let efficiency=i.escape_efficiency.unwrap_or(0.15);let xuv_factor=i.xuv_radius_factor.unwrap_or(1.1);
 let impact_eff=i.impact_coupling_efficiency.unwrap_or(0.1);let albedo=i.bond_albedo.unwrap_or(0.3);
 let steps=i.integration_steps.unwrap_or(512);let impact_time=i.impact_elapsed_time_seconds.unwrap_or(0.0);
 for (v,n) in [(kh,"kelvinHelmholtzTimescaleSeconds"),(maxratio,"maximumEnvelopeToCoreMassRatio"),(sat,"xuvSaturationDurationSeconds"),(decay,"xuvDecayExponent")]{positive(v,n)?}
 for (v,n) in [(efficiency,"escapeEfficiency"),(impact_eff,"impactCouplingEfficiency"),(albedo,"bondAlbedo")]{frac(v,n)?}
 positive(xuv_factor,"xuvRadiusFactor")?;nonneg(i.impact_energy_j.unwrap_or(0.0),"impactEnergyJ")?;nonneg(impact_time,"impactElapsedTimeSeconds")?;
 if xuv_factor>5.0{return Err("xuvRadiusFactor must not exceed 5.".into())}if maxratio>100.0{return Err("maximumEnvelopeToCoreMassRatio must not exceed 100.".into())}
 if !(32..=4096).contains(&steps){return Err("integrationSteps must be an integer from 32 to 4096.".into())}
 if impact_time>i.evolution_duration_seconds{return Err("impactElapsedTimeSeconds must lie within the modeled interval.".into())}
 let outgas=i.solid_volatile_reservoir_kg*i.outgassing_fraction;let solid=i.solid_mass_kg-outgas;
 let c=&i.initial_atmosphere_composition;let v=&i.outgassed_volatile_composition;
 let mut a=AtmosphericMassInventory{hydrogen_helium_kg:i.initial_atmosphere_mass_kg*c.hydrogen_helium,water_vapour_kg:i.initial_atmosphere_mass_kg*c.water_vapour+outgas*v.water_vapour,carbon_dioxide_kg:i.initial_atmosphere_mass_kg*c.carbon_dioxide+outgas*v.carbon_dioxide,nitrogen_kg:i.initial_atmosphere_mass_kg*c.nitrogen+outgas*v.nitrogen};
 let maxenv=solid*maxratio;let mut disk=i.disk_gas_available_kg.min((maxenv-a.hydrogen_helium_kg).max(0.0));
 let eq=(i.stellar_luminosity_w*(1.0-albedo)/(16.0*PI*SIGMA*i.semi_major_axis_m.powi(2))).powf(0.25);
 let area=4.0*PI*i.solid_radius_m.powi(2);let dt=i.evolution_duration_seconds/steps as f64;
 let mut captured=0.0;let mut escaped=0.0;let mut stripped=0.0;let mut impacted=false;let mut hist=Vec::with_capacity(steps+1);
 let record=|t:f64,l:f64,a:&AtmosphericMassInventory,g:f64,e:f64,s:f64,h:&mut Vec<AtmosphericHistoryFrame>|{let m=total(a);let p=G*(solid+m)/(i.solid_radius_m*i.solid_radius_m);h.push(AtmosphericHistoryFrame{elapsed_time_seconds:t,atmospheric_mass_kg:m,surface_pressure_pa:m*p/area,xuv_luminosity_w:l,gas_captured_kg:g,mass_escaped_kg:e,mass_stripped_by_impact_kg:s});};
 record(0.0,xuv(i.xuv_saturated_luminosity_w,i.stellar_age_at_start_seconds,sat,decay),&a,captured,escaped,stripped,&mut hist);
 for step in 0..steps{let t=step as f64*dt;let next=t+dt;
  if t<i.disk_gas_lifetime_seconds&&disk>0.0{let active=dt.min(i.disk_gas_lifetime_seconds-t);let request=disk*(1.0-(-active/kh).exp());let supply=i.gas_accretion_rate_limit_kg_per_second.map(|r|r*active).unwrap_or(f64::INFINITY);let accepted=request.min(disk).min(supply).min((maxenv-total(&a)).max(0.0));a.hydrogen_helium_kg+=accepted;disk-=accepted;captured+=accepted;}
  if !impacted&&i.impact_energy_j.is_some()&&next>=impact_time{let am=total(&a);let pm=solid+am;let binding=if am>0.0{G*pm*am/i.solid_radius_m}else{0.0};if binding>0.0{stripped+=remove(&mut a,am*(impact_eff*i.impact_energy_j.unwrap()/binding).min(1.0));}impacted=true;}
  let lx=xuv(i.xuv_saturated_luminosity_w,i.stellar_age_at_start_seconds+t+dt/2.0,sat,decay);let am=total(&a);
  if am>0.0&&lx>0.0{let pm=solid+am;let flux=lx/(4.0*PI*i.semi_major_axis_m.powi(2));let rate=efficiency*PI*(i.solid_radius_m*xuv_factor).powi(3)*flux/(G*pm);escaped+=remove(&mut a,rate*dt);}
  record(next,lx,&a,captured,escaped,stripped,&mut hist);
 }
 let am=total(&a);let pm=solid+am;let gravity=G*pm/i.solid_radius_m.powi(2);
 let mean=if am>0.0{am/(a.hydrogen_helium_kg/SPECIES[0]+a.water_vapour_kg/SPECIES[1]+a.carbon_dioxide_kg/SPECIES[2]+a.nitrogen_kg/SPECIES[3])}else{0.0};
 let scale=if am>0.0{K_B*eq/(mean*gravity)}else{0.0};let pressure=am*gravity/area;
 let jeans=AtmosphericSpeciesFractions{hydrogen_helium:G*pm*SPECIES[0]/(K_B*eq*i.solid_radius_m),water_vapour:G*pm*SPECIES[1]/(K_B*eq*i.solid_radius_m),carbon_dioxide:G*pm*SPECIES[2]/(K_B*eq*i.solid_radius_m),nitrogen:G*pm*SPECIES[3]/(K_B*eq*i.solid_radius_m)};
 let accounted=i.solid_mass_kg+i.initial_atmosphere_mass_kg+captured-escaped-stripped;
 let secondary=a.water_vapour_kg+a.carbon_dioxide_kg+a.nitrogen_kg;
 Ok(AtmosphereEvolutionSnapshot{id:i.id.clone(),final_age_seconds:i.stellar_age_at_start_seconds+i.evolution_duration_seconds,solid_mass_kg:solid,final_planet_mass_kg:pm,atmospheric_mass_kg:am,gas_envelope_mass_kg:a.hydrogen_helium_kg,secondary_atmosphere_mass_kg:secondary,species_mass_kg:a.clone(),gas_captured_kg:captured,outgassed_volatile_mass_kg:outgas,mass_escaped_kg:escaped,mass_stripped_by_impact_kg:stripped,mass_conservation_error_kg:accounted-(solid+am),equilibrium_temperature_k:eq,surface_pressure_pa:pressure,atmospheric_scale_height_m:scale,mean_molecular_mass_kg:mean,jeans_parameter:jeans,history:hist,integration_step_count:steps,caveats:vec![
 "Gas capture uses a Kelvin–Helmholtz timescale parameterization and a finite supplied disk-gas reservoir; it is not a radiation-hydrodynamic envelope solver.".into(),
 "Atmospheric escape is energy-limited with prescribed saturated XUV luminosity and power-law decay; recombination-limited and diffusion-limited regimes are omitted.".into(),
 "Escape removes the mixed atmosphere proportionally. Jeans parameters are diagnostics, not a species-resolved kinetic escape calculation.".into(),
 "Outgassing is a bulk volatile fraction with an explicit species split; mantle melting, tectonics and time-dependent volcanic chemistry are not modeled.".into(),
 "Impact stripping is a single energy-coupling estimate; impact geometry, ejecta hydrodynamics, reaccretion and volatile chemistry are omitted.".into(),
 "Equilibrium temperature assumes global redistribution and supplied Bond albedo; greenhouse feedback, clouds and radiative transfer are omitted.".into()
 ]})
}

#[cfg(test)]
mod tests{
 use super::*;
 fn input()->AtmosphereEvolutionInput{AtmosphereEvolutionInput{id:"earthlike".into(),solid_mass_kg:M_EARTH,solid_radius_m:6.371e6,semi_major_axis_m:1.496e11,stellar_luminosity_w:3.828e26,stellar_age_at_start_seconds:1e9*YEAR,evolution_duration_seconds:1e8*YEAR,initial_atmosphere_mass_kg:5e18,initial_atmosphere_composition:AtmosphericSpeciesFractions{hydrogen_helium:0.0,water_vapour:0.1,carbon_dioxide:0.2,nitrogen:0.7},disk_gas_available_kg:1e20,disk_gas_lifetime_seconds:1e7*YEAR,gas_accretion_rate_limit_kg_per_second:None,kelvin_helmholtz_timescale_seconds:Some(1e12),maximum_envelope_to_core_mass_ratio:None,solid_volatile_reservoir_kg:1e20,outgassing_fraction:0.1,outgassed_volatile_composition:VolatileSpeciesFractions{water_vapour:0.5,carbon_dioxide:0.3,nitrogen:0.2},xuv_saturated_luminosity_w:1e22,xuv_saturation_duration_seconds:None,xuv_decay_exponent:None,escape_efficiency:None,xuv_radius_factor:None,impact_energy_j:None,impact_elapsed_time_seconds:None,impact_coupling_efficiency:None,bond_albedo:None,integration_steps:Some(64)}}
 #[test]fn atmosphere_mass_ledger_closes(){let x=evolve_planetary_atmosphere(&input()).unwrap();assert!(x.mass_conservation_error_kg.abs()/x.final_planet_mass_kg<1e-12);assert_eq!(x.history.len(),65);}
 #[test]fn finite_disk_gas_and_envelope_cap_are_respected(){let mut i=input();i.disk_gas_available_kg=1e22;i.maximum_envelope_to_core_mass_ratio=Some(0.01);let x=evolve_planetary_atmosphere(&i).unwrap();assert!(x.gas_captured_kg<=i.solid_mass_kg*0.01+1e-6);}
 #[test]fn impact_presence_is_distinct_from_zero_energy(){let mut i=input();i.impact_energy_j=Some(0.0);let x=evolve_planetary_atmosphere(&i).unwrap();assert_eq!(x.mass_stripped_by_impact_kg,0.0);}
 
 #[test]fn weaker_xuv_retains_more_atmosphere(){
  let mut strong=input();strong.xuv_saturated_luminosity_w=1e26;
  let mut weak=input();weak.xuv_saturated_luminosity_w=1e20;
  assert!(evolve_planetary_atmosphere(&weak).unwrap().atmospheric_mass_kg>evolve_planetary_atmosphere(&strong).unwrap().atmospheric_mass_kg);
 }
 #[test]fn impact_stripping_is_bounded_and_conservative(){
  let mut i=input();i.impact_energy_j=Some(1e30);i.impact_coupling_efficiency=Some(0.5);
  let x=evolve_planetary_atmosphere(&i).unwrap();assert!(x.mass_stripped_by_impact_kg>0.0);
  assert!(x.mass_conservation_error_kg.abs()/x.final_planet_mass_kg<1e-12);
 }
 #[test]fn rejects_bad_composition(){let mut i=input();i.initial_atmosphere_composition.nitrogen=0.5;assert!(evolve_planetary_atmosphere(&i).is_err());}
}


// -----------------------------------------------------------------------------
// Reduced-order vertical atmosphere structure (pressure-coordinate layers).
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum AtmosphericConstituent {
    Hydrogen, Helium, WaterVapour, CarbonDioxide, Nitrogen, Oxygen,
    CarbonMonoxide, Methane, Ammonia, SulfurDioxide, Argon, Neon,
    Ozone, HydrogenSulfide, OrganicHazes, MineralAerosols,
}

impl AtmosphericConstituent {
    pub fn molar_mass_kg_per_mol(self) -> f64 {
        match self {
            Self::Hydrogen => 2.016e-3, Self::Helium => 4.0026e-3,
            Self::WaterVapour => 18.01528e-3, Self::CarbonDioxide => 44.0095e-3,
            Self::Nitrogen => 28.0134e-3, Self::Oxygen => 31.998e-3,
            Self::CarbonMonoxide => 28.010e-3, Self::Methane => 16.043e-3,
            Self::Ammonia => 17.031e-3, Self::SulfurDioxide => 64.066e-3,
            Self::Argon => 39.948e-3, Self::Neon => 20.180e-3,
            Self::Ozone => 47.998e-3, Self::HydrogenSulfide => 34.081e-3,
            Self::OrganicHazes => 0.100, Self::MineralAerosols => 0.060,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericConstituentFraction {
    pub constituent: AtmosphericConstituent,
    pub mass_fraction: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericVerticalLayerInput {
    pub id: String,
    /// Pressure at the top of this layer, in Pa.
    pub top_pressure_pa: f64,
    /// Pressure at the bottom of this layer, in Pa.
    pub bottom_pressure_pa: f64,
    pub top_temperature_k: f64,
    pub bottom_temperature_k: f64,
    /// Gas and suspended aerosol fractions; condensate/cloud mass is separate.
    pub composition: Vec<AtmosphericConstituentFraction>,
    pub cloud_condensate_mass_fraction: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericVerticalProfileInput {
    pub body_id: String,
    pub body_mass_kg: f64,
    pub body_radius_m: f64,
    pub atmosphere_mass_kg: f64,
    pub surface_temperature_k: f64,
    pub layers: Vec<AtmosphericVerticalLayerInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericVerticalLayerSnapshot {
    pub id: String,
    pub top_pressure_pa: f64,
    pub bottom_pressure_pa: f64,
    pub top_temperature_k: f64,
    pub bottom_temperature_k: f64,
    pub top_altitude_m: f64,
    pub bottom_altitude_m: f64,
    pub mean_temperature_k: f64,
    pub mean_molecular_mass_kg_per_mol: f64,
    pub mean_density_kg_m3: f64,
    pub scale_height_m: f64,
    pub cloud_condensate_mass_fraction: f64,
    pub composition: Vec<AtmosphericConstituentFraction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericVerticalProfileSnapshot {
    pub body_id: String,
    pub atmosphere_regime: String,
    pub surface_pressure_pa: f64,
    pub atmospheric_mass_kg: f64,
    pub surface_gravity_m_per_s2: f64,
    pub mean_molecular_mass_kg_per_mol: f64,
    pub total_profile_thickness_m: f64,
    pub layers: Vec<AtmosphericVerticalLayerSnapshot>,
    pub caveats: Vec<String>,
}

/// Build a hydrostatic, ideal-gas vertical profile from explicit pressure/temperature
/// layers. Layers must be ordered from the surface upward.
pub fn build_atmospheric_vertical_profile(
    input: &AtmosphericVerticalProfileInput,
) -> Result<AtmosphericVerticalProfileSnapshot, String> {
    if input.body_id.trim().is_empty() { return Err("bodyId must not be empty.".into()); }
    positive(input.body_mass_kg, "bodyMassKg")?;
    positive(input.body_radius_m, "bodyRadiusM")?;
    nonneg(input.atmosphere_mass_kg, "atmosphereMassKg")?;
    positive(input.surface_temperature_k, "surfaceTemperatureK")?;
    let gravity = G * input.body_mass_kg / input.body_radius_m.powi(2);
    let area = 4.0 * PI * input.body_radius_m.powi(2);
    let surface_pressure = input.atmosphere_mass_kg * gravity / area;
    if input.atmosphere_mass_kg == 0.0 {
        if !input.layers.is_empty() { return Err("An airless body cannot contain atmospheric profile layers.".into()); }
        return Ok(AtmosphericVerticalProfileSnapshot {
            body_id: input.body_id.clone(), atmosphere_regime: "airless".into(),
            surface_pressure_pa: 0.0, atmospheric_mass_kg: 0.0,
            surface_gravity_m_per_s2: gravity, mean_molecular_mass_kg_per_mol: 0.0,
            total_profile_thickness_m: 0.0, layers: Vec::new(),
            caveats: vec!["No atmosphere was supplied; exosphere or transient particles require a separate tenuous-atmosphere model.".into()],
        });
    }
    if input.layers.is_empty() { return Err("A non-zero atmosphere requires at least one vertical layer.".into()); }
    let mut ids = std::collections::BTreeSet::new();
    let mut expected_bottom = surface_pressure;
    let mut altitude = 0.0;
    let mut weighted_mu = 0.0;
    let mut total_pressure_weight = 0.0;
    let mut output = Vec::with_capacity(input.layers.len());
    for layer in &input.layers {
        if layer.id.trim().is_empty() || !ids.insert(layer.id.clone()) {
            return Err("Atmospheric layer IDs must be non-empty and unique.".into());
        }
        positive(layer.top_pressure_pa, "topPressurePa")?;
        positive(layer.bottom_pressure_pa, "bottomPressurePa")?;
        positive(layer.top_temperature_k, "topTemperatureK")?;
        positive(layer.bottom_temperature_k, "bottomTemperatureK")?;
        if layer.top_pressure_pa >= layer.bottom_pressure_pa {
            return Err("Each atmospheric layer must have greater pressure at its bottom than at its top.".into());
        }
        if (layer.bottom_pressure_pa - expected_bottom).abs() > 1.0e-5 * expected_bottom.max(1.0) {
            return Err("Atmospheric pressure layers must be contiguous and begin at the derived surface pressure.".into());
        }
        if !layer.cloud_condensate_mass_fraction.is_finite()
            || !(0.0..=1.0).contains(&layer.cloud_condensate_mass_fraction) {
            return Err("Cloud condensate mass fraction must be in [0, 1].".into());
        }
        if layer.composition.is_empty() { return Err("Atmospheric layer composition must not be empty.".into()); }
        let mut species = std::collections::BTreeSet::new();
        let mut sum = 0.0;
        let mut inverse_mu = 0.0;
        for item in &layer.composition {
            if !species.insert(item.constituent) {
                return Err("Atmospheric layer contains duplicate constituents.".into());
            }
            if !item.mass_fraction.is_finite() || item.mass_fraction < 0.0 || item.mass_fraction > 1.0 {
                return Err("Atmospheric constituent fractions must be in [0, 1].".into());
            }
            sum += item.mass_fraction;
            inverse_mu += item.mass_fraction / item.constituent.molar_mass_kg_per_mol();
        }
        if (sum - 1.0).abs() > 1.0e-6 || inverse_mu <= 0.0 {
            return Err("Atmospheric constituent mass fractions must sum to one.".into());
        }
        let mu = 1.0 / inverse_mu;
        let mean_t = 0.5 * (layer.top_temperature_k + layer.bottom_temperature_k);
        let scale = 8.314462618 * mean_t / (mu * gravity);
        let thickness = scale * (layer.bottom_pressure_pa / layer.top_pressure_pa).ln();
        if !thickness.is_finite() || thickness <= 0.0 {
            return Err("Atmospheric layer produced an invalid hydrostatic thickness.".into());
        }
        let mean_pressure = (layer.bottom_pressure_pa - layer.top_pressure_pa)
            / (layer.bottom_pressure_pa / layer.top_pressure_pa).ln();
        let density = mean_pressure * mu / (8.314462618 * mean_t);
        let top_altitude = altitude + thickness;
        let pressure_weight = layer.bottom_pressure_pa - layer.top_pressure_pa;
        weighted_mu += mu * pressure_weight;
        total_pressure_weight += pressure_weight;
        output.push(AtmosphericVerticalLayerSnapshot {
            id: layer.id.clone(), top_pressure_pa: layer.top_pressure_pa,
            bottom_pressure_pa: layer.bottom_pressure_pa,
            top_temperature_k: layer.top_temperature_k,
            bottom_temperature_k: layer.bottom_temperature_k,
            top_altitude_m: top_altitude, bottom_altitude_m: altitude,
            mean_temperature_k: mean_t, mean_molecular_mass_kg_per_mol: mu,
            mean_density_kg_m3: density, scale_height_m: scale,
            cloud_condensate_mass_fraction: layer.cloud_condensate_mass_fraction,
            composition: layer.composition.clone(),
        });
        altitude = top_altitude;
        expected_bottom = layer.top_pressure_pa;
    }
    let regime = if surface_pressure < 1.0 { "tenuous" }
        else if surface_pressure < 1.0e5 { "thin" }
        else if surface_pressure < 1.0e7 { "substantial" }
        else { "deep" };
    Ok(AtmosphericVerticalProfileSnapshot {
        body_id: input.body_id.clone(), atmosphere_regime: regime.into(),
        surface_pressure_pa: surface_pressure, atmospheric_mass_kg: input.atmosphere_mass_kg,
        surface_gravity_m_per_s2: gravity,
        mean_molecular_mass_kg_per_mol: weighted_mu / total_pressure_weight,
        total_profile_thickness_m: altitude, layers: output,
        caveats: vec![
            "Vertical structure uses hydrostatic balance, ideal-gas behaviour and constant surface gravity; non-ideal high-pressure envelopes require a separate equation-of-state model.".into(),
            "Layer temperatures, pressure boundaries, cloud condensate and composition are explicit inputs; radiative-convective equilibrium and cloud microphysics are not solved here.".into(),
            "Aerosols are represented as suspended bulk constituents; particle-size distributions, sedimentation and wavelength-dependent opacity are not resolved.".into(),
            "The surface pressure is derived from total atmospheric mass and surface gravity; the supplied layer stack must close to this boundary.".into(),
            "Pressure-regime labels are descriptive game categories, not universal atmospheric classification thresholds.".into(),
        ],
    })
}

#[cfg(test)]
mod vertical_profile_tests {
    use super::*;

    fn sample() -> AtmosphericVerticalProfileInput {
        let mass: f64 = 5.15e18;
        let radius: f64 = 6.371e6;
        let body_mass: f64 = 5.9722e24;
        let pressure = mass * G * body_mass / radius.powi(2) / (4.0 * PI * radius.powi(2));
        let composition = vec![
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Nitrogen, mass_fraction: 0.755 },
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Oxygen, mass_fraction: 0.232 },
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Argon, mass_fraction: 0.013 },
        ];
        AtmosphericVerticalProfileInput {
            body_id: "profile-world".into(), body_mass_kg: body_mass,
            body_radius_m: radius, atmosphere_mass_kg: mass, surface_temperature_k: 288.0,
            layers: vec![
                AtmosphericVerticalLayerInput { id: "lower".into(), top_pressure_pa: pressure * 0.1,
                    bottom_pressure_pa: pressure, top_temperature_k: 220.0, bottom_temperature_k: 288.0,
                    composition: composition.clone(), cloud_condensate_mass_fraction: 0.001 },
                AtmosphericVerticalLayerInput { id: "upper".into(), top_pressure_pa: pressure * 0.001,
                    bottom_pressure_pa: pressure * 0.1, top_temperature_k: 200.0, bottom_temperature_k: 220.0,
                    composition, cloud_condensate_mass_fraction: 0.0001 },
            ],
        }
    }

    #[test]
    fn resolves_vertical_pressure_temperature_density_and_altitude() {
        let result = build_atmospheric_vertical_profile(&sample()).unwrap();
        assert_eq!(result.layers.len(), 2);
        assert!(result.layers[0].bottom_altitude_m < result.layers[0].top_altitude_m);
        assert!((result.layers[0].top_altitude_m - result.layers[1].bottom_altitude_m).abs() < 1e-8);
        assert!(result.layers.iter().all(|layer| layer.mean_density_kg_m3 > 0.0));
        assert!(result.surface_pressure_pa > result.layers[1].top_pressure_pa);
    }

    #[test]
    fn supports_airless_worlds_without_fake_exospheres() {
        let mut input = sample();
        input.atmosphere_mass_kg = 0.0;
        input.layers.clear();
        let result = build_atmospheric_vertical_profile(&input).unwrap();
        assert_eq!(result.atmosphere_regime, "airless");
        assert!(result.layers.is_empty());
    }

    #[test]
    fn rejects_non_contiguous_pressure_layers() {
        let mut input = sample();
        input.layers[1].bottom_pressure_pa *= 0.9;
        assert!(build_atmospheric_vertical_profile(&input).is_err());
    }

    #[test]
    fn rejects_invalid_species_fractions() {
        let mut input = sample();
        input.layers[0].composition[0].mass_fraction = 0.5;
        assert!(build_atmospheric_vertical_profile(&input).is_err());
    }

    #[test]
    fn rejects_duplicate_layer_ids() {
        let mut input = sample();
        input.layers[1].id = input.layers[0].id.clone();
        assert!(build_atmospheric_vertical_profile(&input).is_err());
    }
}
