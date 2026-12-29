use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const G:f64=6.67430e-11;
/// Provisional fraction of equilibrium condensate retained in the optically active
/// cloud column after rapid sedimentation/rainout.
pub const CLOUD_SUSPENDED_CONDENSATE_FRACTION: f64 = 1.0e-3;
/// Effective grey-cloud particle radius used by the static atmospheric calibration.
pub const EFFECTIVE_CLOUD_PARTICLE_RADIUS_M: f64 = 1.0e-4;
pub const EFFECTIVE_CLOUD_PARTICLE_DENSITY_KG_M3: f64 = 1_000.0;
const K_B:f64=1.380649e-23;
const M_P:f64=1.67262192369e-27;
const SIGMA:f64=5.670374419e-8;
const YEAR:f64=31_557_600.0;
const M_EARTH:f64=5.9722e24;
const M_SUN:f64=1.98847e30;

/// Approximate XUV saturation lifetime from observed stellar-mass activity bins.
/// Solar-like stars: 100 Myr; early M dwarfs: ~470-500 Myr; mid/late M dwarfs: ~2.3 Gyr.
/// M-dwarf anchors follow the broad X-UV activity-age relation in Engle,
/// "Living with a Red Dwarf" (doi:10.3847/1538-4357/ad0840).
/// The mid/late-M value is a population-level nominal timescale, not a per-star
/// prediction: fully convective late-M stars can remain active substantially longer.
/// Initial rotation dispersion, activity cycles and flares are not resolved.
pub fn estimate_xuv_saturation_duration_seconds(stellar_mass_kg:f64)->f64{
 let mass_solar=(stellar_mass_kg/M_SUN).clamp(0.01,3.0);
 let log_interpolate=|mass:f64,mass_low:f64,mass_high:f64,years_low:f64,years_high:f64|{
  let t=(mass/mass_low).ln()/(mass_high/mass_low).ln();
  years_low*(years_high/years_low).powf(t.clamp(0.0,1.0))*1.0e6*YEAR
 };
 if mass_solar>=1.0{100.0e6*YEAR}
 else if mass_solar>=0.6{log_interpolate(mass_solar,0.6,1.0,470.0,100.0)}
 else if mass_solar>=0.35{log_interpolate(mass_solar,0.35,0.6,2300.0,470.0)}
 else{2300.0e6*YEAR}
}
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
pub struct AtmosphericHistoryFrame { pub elapsed_time_seconds:f64,pub atmospheric_mass_kg:f64,pub surface_pressure_pa:f64,pub xuv_luminosity_w:f64,pub gas_captured_kg:f64,pub mass_escaped_kg:f64,pub mass_stripped_by_impact_kg:f64,pub envelope_to_core_mass_ratio:f64,pub runaway_active:bool }
fn default_xuv_saturation_duration_seconds()->f64{100.0e6*YEAR}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct AtmosphereEvolutionSnapshot {
 pub id:String,pub final_age_seconds:f64,pub solid_mass_kg:f64,pub final_planet_mass_kg:f64,pub atmospheric_mass_kg:f64,
 pub gas_envelope_mass_kg:f64,pub secondary_atmosphere_mass_kg:f64,pub species_mass_kg:AtmosphericMassInventory,
 pub gas_captured_kg:f64,pub runaway_gas_captured_kg:f64,pub runaway_accretion_started:bool,pub critical_core_mass_kg:f64,pub runaway_start_time_seconds:Option<f64>,pub final_envelope_opacity_factor:f64,pub outgassing_fraction:f64,pub outgassed_volatile_mass_kg:f64,pub mass_escaped_kg:f64,pub mass_stripped_by_impact_kg:f64,
 pub mass_conservation_error_kg:f64,pub equilibrium_temperature_k:f64,pub surface_pressure_pa:f64,
 pub atmospheric_scale_height_m:f64,pub mean_molecular_mass_kg:f64,
 #[serde(default = "default_xuv_saturation_duration_seconds")]
 pub xuv_saturation_duration_seconds:f64,
 pub jeans_parameter:AtmosphericSpeciesFractions,
 pub history:Vec<AtmosphericHistoryFrame>,pub integration_step_count:usize,pub caveats:Vec<String>
}
fn positive(x:f64,n:&str)->Result<(),String>{if !x.is_finite()||x<=0.0{Err(format!("{n} must be finite and positive."))}else{Ok(())}}

fn atmospheric_history_mass_at(history: &[AtmosphericHistoryFrame], elapsed_time_seconds: f64) -> f64 {
    if history.is_empty() { return 0.0; }
    let right = history.partition_point(|frame| frame.elapsed_time_seconds < elapsed_time_seconds);
    if right == 0 { return history[0].atmospheric_mass_kg.max(0.0); }
    if right >= history.len() { return history[history.len() - 1].atmospheric_mass_kg.max(0.0); }
    let left_frame = &history[right - 1];
    let right_frame = &history[right];
    let span = right_frame.elapsed_time_seconds - left_frame.elapsed_time_seconds;
    if span <= 0.0 { return right_frame.atmospheric_mass_kg.max(0.0); }
    let fraction = ((elapsed_time_seconds - left_frame.elapsed_time_seconds) / span).clamp(0.0, 1.0);
    (left_frame.atmospheric_mass_kg
        + fraction * (right_frame.atmospheric_mass_kg - left_frame.atmospheric_mass_kg))
        .max(0.0)
}
fn nonneg(x:f64,n:&str)->Result<(),String>{if !x.is_finite()||x<0.0{Err(format!("{n} must be finite and non-negative."))}else{Ok(())}}
fn frac(x:f64,n:&str)->Result<(),String>{if !x.is_finite()||!(0.0..=1.0).contains(&x){Err(format!("{n} must be between 0 and 1."))}else{Ok(())}}
fn total(a:&AtmosphericMassInventory)->f64{a.hydrogen_helium_kg+a.water_vapour_kg+a.carbon_dioxide_kg+a.nitrogen_kg}
pub fn estimate_critical_core_mass_kg(equilibrium_temperature_k:f64,opacity_factor:f64)->f64{
 (8.0*M_EARTH*(equilibrium_temperature_k.max(1.0)/150.0).powf(0.25)*opacity_factor.max(1.0).powf(0.2)).clamp(5.0*M_EARTH,20.0*M_EARTH)
}
pub fn pre_runaway_envelope_to_core_ratio(core_mass_kg:f64,critical_core_mass_kg:f64,maximum_ratio:f64)->f64{
 if core_mass_kg<=0.0||critical_core_mass_kg<=0.0{return 0.0;}
 let normalized=(core_mass_kg/critical_core_mass_kg).clamp(0.0,1.0);
 maximum_ratio.max(0.0)*normalized.powi(3)
}
fn envelope_gap_feedback_factor(envelope_to_core_ratio:f64)->f64{
 let total_to_core=(1.0+envelope_to_core_ratio.max(0.0)).max(1.0);
 1.0/(1.0+0.02*(total_to_core.powi(2)-1.0))
}
fn envelope_opacity_factor(a:&AtmosphericMassInventory)->f64{let mass=total(a);if mass<=0.0{1.0}else{1.0+4.0*((a.water_vapour_kg+a.carbon_dioxide_kg+a.nitrogen_kg)/mass).clamp(0.0,1.0)}}
fn normalize(v:&[f64],name:&str)->Result<(),String>{let mut s=0.0;for (i,x) in v.iter().enumerate(){frac(*x,&format!("{name}[{i}]"))?;s+=x;}if (s-1.0).abs()>1e-6{Err(format!("{name} fractions must sum to 1."))}else{Ok(())}}
fn remove(a:&mut AtmosphericMassInventory,amount:f64)->f64{let before=total(a);if before<=0.0||amount<=0.0{return 0.0}let r=amount.min(before);let f=(before-r)/before;a.hydrogen_helium_kg*=f;a.water_vapour_kg*=f;a.carbon_dioxide_kg*=f;a.nitrogen_kg*=f;r}
fn escape_susceptibilities(jeans:[f64;4])->[f64;4]{
 // Relative Jeans particle flux at a shared exobase number density:
 // Phi_i/Phi_ref = sqrt(m_ref/m_i) * (1 + lambda_i)/(1 + lambda_ref)
 // * exp(-(lambda_i-lambda_ref)). The energy-limited rate still sets the
 // total escape ceiling; this ratio only apportions escape among species.
 let relative_flux=|index:usize|{
  let delta=(jeans[index]-jeans[0]).max(0.0);
  (SPECIES[0]/SPECIES[index]).sqrt()
   *((1.0+jeans[index].max(0.0))/(1.0+jeans[0].max(0.0)))
   *(-delta).exp()
 };
 [1.0,relative_flux(1),relative_flux(2),relative_flux(3)]
}
fn effective_escape_fraction(a:&AtmosphericMassInventory,jeans:[f64;4])->f64{
 let mass=total(a);if mass<=0.0{return 0.0;}
 let susceptibility=escape_susceptibilities(jeans);
 ((a.hydrogen_helium_kg*susceptibility[0]
  +a.water_vapour_kg*susceptibility[1]
  +a.carbon_dioxide_kg*susceptibility[2]
  +a.nitrogen_kg*susceptibility[3])/mass).clamp(0.0,1.0)
}
fn remove_escaped(a:&mut AtmosphericMassInventory,amount:f64,jeans:[f64;4])->f64{
 let before=total(a);let mut remaining=amount.min(before);if remaining<=0.0{return 0.0;}
 let susceptibility=escape_susceptibilities(jeans);
 for _ in 0..4{
  if remaining<=before*1.0e-14{break;}
  let weights=[a.hydrogen_helium_kg*susceptibility[0],a.water_vapour_kg*susceptibility[1],a.carbon_dioxide_kg*susceptibility[2],a.nitrogen_kg*susceptibility[3]];
  let sum=weights.iter().sum::<f64>();if sum<=0.0{break;}
  let target=remaining;let take=[(target*weights[0]/sum).min(a.hydrogen_helium_kg),(target*weights[1]/sum).min(a.water_vapour_kg),(target*weights[2]/sum).min(a.carbon_dioxide_kg),(target*weights[3]/sum).min(a.nitrogen_kg)];
  a.hydrogen_helium_kg-=take[0];a.water_vapour_kg-=take[1];a.carbon_dioxide_kg-=take[2];a.nitrogen_kg-=take[3];
  remaining=(remaining-take.iter().sum::<f64>()).max(0.0);
 }
 // Do not force-remove the residual: if all remaining species have negligible
 // Jeans susceptibility, that mass is retained rather than silently stripped.
 before-total(a)
}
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
 let eq=(i.stellar_luminosity_w*(1.0-albedo)/(16.0*PI*SIGMA*i.semi_major_axis_m.powi(2))).powf(0.25);
 // The configured 0.1 ratio is the pre-runaway transition threshold, not a hard final-mass cap.
 // Colder disks lower the approximate critical core mass; hot inner disks raise it.
 let initial_opacity_factor=envelope_opacity_factor(&a);
 let critical_core_mass_kg=estimate_critical_core_mass_kg(eq,initial_opacity_factor);
 let can_runaway=solid>=critical_core_mass_kg;
 let pre_runaway_ratio=pre_runaway_envelope_to_core_ratio(solid,critical_core_mass_kg,maxratio);
 let maxenv=solid*pre_runaway_ratio;
 let mut disk=i.disk_gas_available_kg;
 let area=4.0*PI*i.solid_radius_m.powi(2);let dt=i.evolution_duration_seconds/steps as f64;
 let mut captured=0.0;let mut runaway_captured=0.0;let mut runaway_start=None;let mut escaped=0.0;let mut stripped=0.0;let mut impacted=false;let mut hist=Vec::with_capacity(steps+1);
 let record=|t:f64,l:f64,a:&AtmosphericMassInventory,g:f64,e:f64,s:f64,runaway:bool,h:&mut Vec<AtmosphericHistoryFrame>|{let m=total(a);let p=G*(solid+m)/(i.solid_radius_m*i.solid_radius_m);h.push(AtmosphericHistoryFrame{elapsed_time_seconds:t,atmospheric_mass_kg:m,surface_pressure_pa:m*p/area,xuv_luminosity_w:l,gas_captured_kg:g,mass_escaped_kg:e,mass_stripped_by_impact_kg:s,envelope_to_core_mass_ratio:if solid>0.0{a.hydrogen_helium_kg/solid}else{0.0},runaway_active:runaway});};
 record(0.0,xuv(i.xuv_saturated_luminosity_w,i.stellar_age_at_start_seconds,sat,decay),&a,captured,escaped,stripped,false,&mut hist);
 for step in 0..steps{let t=step as f64*dt;let next=t+dt;
  let mut runaway_active=false;
  if t<i.disk_gas_lifetime_seconds&&disk>0.0{
   let active=dt.min(i.disk_gas_lifetime_seconds-t);
   let base_gas_supply_rate=i.gas_accretion_rate_limit_kg_per_second.unwrap_or(f64::INFINITY);
   // Resolve the short-lived disk-accretion epoch independently of the much longer
   // planetary thermal/escape integration interval. This keeps gap feedback active
   // even when the planet's stellar-age timestep is larger than the disk lifetime.
   let accretion_substeps=64usize;
   let accretion_dt=active/accretion_substeps as f64;
   for substep in 0..accretion_substeps{
    if disk<=0.0{break;}
    let substep_time=t+substep as f64*accretion_dt;
    let current_ratio=if solid>0.0{a.hydrogen_helium_kg/solid}else{0.0};
    let current_gap_feedback=envelope_gap_feedback_factor(current_ratio);
    let supply_total=base_gas_supply_rate*current_gap_feedback*accretion_dt;
    let trigger_ratio=maxratio*0.999;
    let mut runaway_active_time=0.0;
    if can_runaway&&current_ratio>=trigger_ratio{
     runaway_active=true;
     runaway_active_time=accretion_dt;
     if runaway_start.is_none(){runaway_start=Some(substep_time);}
    }else{
     let pre_runaway_kh=kh*envelope_opacity_factor(&a);
     let remaining_to_cap=(maxenv-a.hydrogen_helium_kg).max(0.0);
     let pre_runaway_request=remaining_to_cap*(1.0-(-accretion_dt/pre_runaway_kh).exp());
     let target_mass=if can_runaway{solid*trigger_ratio}else{maxenv};
     let needed_to_crossover=(target_mass-a.hydrogen_helium_kg).max(0.0);
     let can_reach_crossover=can_runaway&&needed_to_crossover>0.0
        &&needed_to_crossover<=pre_runaway_request
        &&needed_to_crossover<=disk
        &&needed_to_crossover<=supply_total;
     let mut crossed_during_substep=false;
     if can_reach_crossover&&remaining_to_cap>needed_to_crossover{
      let remaining_fraction=(remaining_to_cap-needed_to_crossover)/remaining_to_cap;
      let kelvin_helmholtz_time=-pre_runaway_kh*remaining_fraction.ln();
      let supply_time=if base_gas_supply_rate.is_finite()&&base_gas_supply_rate>0.0{
       needed_to_crossover/(base_gas_supply_rate*current_gap_feedback)
      }else if base_gas_supply_rate.is_infinite(){0.0}else{f64::INFINITY};
      let crossover_time=kelvin_helmholtz_time.max(supply_time);
      if crossover_time<=accretion_dt{
       a.hydrogen_helium_kg+=needed_to_crossover;
       disk-=needed_to_crossover;
       captured+=needed_to_crossover;
       runaway_active=true;
       runaway_active_time=(accretion_dt-crossover_time).max(0.0);
       if runaway_start.is_none(){runaway_start=Some(substep_time+crossover_time);}
       crossed_during_substep=true;
      }
     }
     if !crossed_during_substep{
      let accepted=pre_runaway_request.min(disk).min(supply_total).min(remaining_to_cap);
      a.hydrogen_helium_kg+=accepted;
      disk-=accepted;
      captured+=accepted;
     }
    }
    if runaway_active_time>0.0{
     // Envelope self-gravity accelerates cooling; the growing planet simultaneously
     // opens a deeper gap and receives less gas from the finite disk supply.
     let growth_ratio=(a.hydrogen_helium_kg/(solid*maxratio)).max(1.0);
     let runaway_kh=(kh*envelope_opacity_factor(&a)*growth_ratio.powf(-2.0)).max(1.0);
     let exponent=(runaway_active_time/runaway_kh).min(50.0);
     let request=a.hydrogen_helium_kg*exponent.exp_m1();
     let current_ratio=if solid>0.0{a.hydrogen_helium_kg/solid}else{0.0};
     let runaway_supply=base_gas_supply_rate*envelope_gap_feedback_factor(current_ratio)*runaway_active_time;
     let accepted=request.min(disk).min(runaway_supply);
     a.hydrogen_helium_kg+=accepted;
     disk-=accepted;
     captured+=accepted;
     runaway_captured+=accepted;
    }
   }
  }
  if !impacted&&i.impact_energy_j.is_some()&&next>=impact_time{let am=total(&a);let pm=solid+am;let binding=if am>0.0{G*pm*am/i.solid_radius_m}else{0.0};if binding>0.0{stripped+=remove(&mut a,am*(impact_eff*i.impact_energy_j.unwrap()/binding).min(1.0));}impacted=true;}
  let lx=xuv(i.xuv_saturated_luminosity_w,i.stellar_age_at_start_seconds+t+dt/2.0,sat,decay);let am=total(&a);
  if am>0.0&&lx>0.0{let pm=solid+am;let flux=lx/(4.0*PI*i.semi_major_axis_m.powi(2));let rate=efficiency*PI*(i.solid_radius_m*xuv_factor).powi(3)*flux/(G*pm);let jeans_now=SPECIES.map(|molecular_mass|G*pm*molecular_mass/(K_B*eq*i.solid_radius_m));let retained_fraction=effective_escape_fraction(&a,jeans_now);escaped+=remove_escaped(&mut a,rate*dt*retained_fraction,jeans_now);}
  record(next,lx,&a,captured,escaped,stripped,runaway_active,&mut hist);
 }
 let am=total(&a);let pm=solid+am;let gravity=G*pm/i.solid_radius_m.powi(2);
 let mean=if am>0.0{am/(a.hydrogen_helium_kg/SPECIES[0]+a.water_vapour_kg/SPECIES[1]+a.carbon_dioxide_kg/SPECIES[2]+a.nitrogen_kg/SPECIES[3])}else{0.0};
 let scale=if am>0.0{K_B*eq/(mean*gravity)}else{0.0};let pressure=am*gravity/area;
 let jeans=AtmosphericSpeciesFractions{hydrogen_helium:G*pm*SPECIES[0]/(K_B*eq*i.solid_radius_m),water_vapour:G*pm*SPECIES[1]/(K_B*eq*i.solid_radius_m),carbon_dioxide:G*pm*SPECIES[2]/(K_B*eq*i.solid_radius_m),nitrogen:G*pm*SPECIES[3]/(K_B*eq*i.solid_radius_m)};
 let final_opacity_factor=envelope_opacity_factor(&a);
 let accounted=i.solid_mass_kg+i.initial_atmosphere_mass_kg+captured-escaped-stripped;
 let secondary=a.water_vapour_kg+a.carbon_dioxide_kg+a.nitrogen_kg;
 Ok(AtmosphereEvolutionSnapshot{id:i.id.clone(),final_age_seconds:i.stellar_age_at_start_seconds+i.evolution_duration_seconds,solid_mass_kg:solid,final_planet_mass_kg:pm,atmospheric_mass_kg:am,gas_envelope_mass_kg:a.hydrogen_helium_kg,secondary_atmosphere_mass_kg:secondary,species_mass_kg:a.clone(),gas_captured_kg:captured,runaway_gas_captured_kg:runaway_captured,runaway_accretion_started:runaway_start.is_some(),critical_core_mass_kg,runaway_start_time_seconds:runaway_start,final_envelope_opacity_factor:final_opacity_factor,outgassing_fraction:i.outgassing_fraction,outgassed_volatile_mass_kg:outgas,mass_escaped_kg:escaped,mass_stripped_by_impact_kg:stripped,mass_conservation_error_kg:accounted-(solid+am),equilibrium_temperature_k:eq,surface_pressure_pa:pressure,atmospheric_scale_height_m:scale,mean_molecular_mass_kg:mean,xuv_saturation_duration_seconds:sat,jeans_parameter:jeans,history:hist,integration_step_count:steps,caveats:vec![
 "The configured envelope/core ratio is the pre-runaway crossover threshold. Cores above the temperature-dependent critical mass may enter self-gravitating runaway growth, limited by local disk supply and the finite allocated gas reservoir.".into(),
 "Runaway cooling uses envelope-mass and volatile-opacity feedback; gas supply is additionally reduced as the growing planet deepens its disk gap. These are reduced-order closures, not a radiation-hydrodynamic or wavelength-resolved opacity solver.".into(),
 "XUV luminosity uses a saturated bolometric fraction and a coarse stellar-mass-dependent saturation lifetime calibrated primarily to cool-star activity. The ~2.3 Gyr mid/late-M value is a population-level nominal timescale; some fully convective late-M stars may remain active substantially longer. Radiative-envelope early-type stars are not calibrated by this prescription: wind-shock X-rays and photospheric EUV spectra are not resolved separately. Initial rotation dispersion, activity cycles and flares are not resolved. The post-saturation decline remains a power-law approximation.".into(),
 "The energy-limited rate sets the total escape ceiling, while species selectivity uses relative Jeans particle fluxes at the equilibrium temperature as an exobase proxy. Hydrodynamic crossover, diffusion-limited escape and an independently resolved upper-atmosphere temperature are not modeled; heavy-species retention is therefore a reduced-order screen.".into(),
 "Outgassing is a bulk volatile fraction with an explicit species split; mantle melting, tectonics and time-dependent volcanic chemistry are not modeled.".into(),
 "Impact stripping is a single energy-coupling estimate; impact geometry, ejecta hydrodynamics, reaccretion and volatile chemistry are omitted.".into(),
 "Етап акреції дискового газу та дегазації використовує початкову болометричну світність як базову; наступний прохід застосовує часову зміну світності зоряного треку, нормовану до цієї бази. Глобальний перерозподіл енергії задається альбедо Бонда; детальна спектральна передача, кліматичний зворотний зв'язок і погода не моделюються.".into()
 ]})
}



/// Застосовує часову історію XUV-випромінювання та зоряного вітру до вже сформованої
/// атмосфери. Акреція дискового газу враховується окремо; цей прохід один раз
/// застосовує зоряний трек і зберігає наявний баланс атмосферної маси.
pub fn apply_stellar_track_atmospheric_evolution(
    atmosphere: &mut AtmosphereEvolutionSnapshot,
    stellar_initial_mass_kg: f64,
    stellar_initial_luminosity_w: f64,
    semi_major_axis_m: f64,
    solid_radius_m: f64,
    start_age_seconds: f64,
    end_age_seconds: f64,
    metallicity_solar: f64,
    integration_steps: usize,
) -> Result<(), String> {
    positive(stellar_initial_mass_kg, "stellarInitialMassKg")?;
    positive(stellar_initial_luminosity_w, "stellarInitialLuminosityW")?;
    positive(semi_major_axis_m, "semiMajorAxisM")?;
    positive(solid_radius_m, "solidRadiusM")?;
    if !start_age_seconds.is_finite() || start_age_seconds < 0.0
        || !end_age_seconds.is_finite() || end_age_seconds <= start_age_seconds {
        return Err("Stellar atmosphere interval must have finite increasing non-negative ages.".into());
    }
    positive(metallicity_solar, "metallicitySolar")?;
    if !(32..=4096).contains(&integration_steps) {
        return Err("stellarAtmosphereIntegrationSteps must be in 32..=4096.".into());
    }

    use crate::stellar_tracks::{evolve_stellar_track, StellarTrackInput, StellarTrackStage};
    let track_id = format!("{}-stellar-atmosphere", atmosphere.id);
    let track_at = |age_seconds: f64| evolve_stellar_track(&StellarTrackInput {
        id: track_id.clone(),
        initial_mass_kg: stellar_initial_mass_kg,
        age_seconds,
        metallicity_solar: Some(metallicity_solar),
        neutron_star_birth_period_seconds: None,
        neutron_star_surface_field_tesla: None,
    });
    let initial_track = track_at(start_age_seconds)?;
    // Зберігаємо калібровану світність зорі на початку планетної еволюції,
// а надалі застосовуємо відносну зміну, задану зоряним треком.
    let luminosity_scale = stellar_initial_luminosity_w / initial_track.luminosity_w;
    let saturation_seconds = estimate_xuv_saturation_duration_seconds(stellar_initial_mass_kg);
    let duration_seconds = end_age_seconds - start_age_seconds;
    let dt = duration_seconds / integration_steps as f64;
    let area = 4.0 * PI * solid_radius_m.powi(2);
    let mut escaped_total = 0.0_f64;
    let mut stellar_escape_by_step = vec![0.0_f64; integration_steps];
    let mut stellar_xuv_by_step = vec![0.0_f64; integration_steps];
    let mut condensed_temperature_capped = false;
    let mut endpoint_track = initial_track;

    for step in 0..integration_steps {
        let age = start_age_seconds + (step as f64 + 0.5) * dt;
        let track = track_at(age)?;
        endpoint_track = track.clone();
        let stage_xuv_factor = match track.stage {
            StellarTrackStage::PreMainSequence | StellarTrackStage::MainSequence => 1.0,
            StellarTrackStage::Subgiant | StellarTrackStage::HorizontalBranch
                | StellarTrackStage::RedClump => 0.35,
            StellarTrackStage::RedGiantBranch | StellarTrackStage::BlueSupergiant => 0.15,
            StellarTrackStage::RedSupergiant | StellarTrackStage::AsymptoticGiantBranch => 0.03,
            StellarTrackStage::WolfRayet => 0.25,
            StellarTrackStage::CoreCollapse | StellarTrackStage::CompactRemnantExcluded => 0.0,
            StellarTrackStage::WhiteDwarf | StellarTrackStage::NeutronStar
                | StellarTrackStage::Pulsar | StellarTrackStage::Magnetar => 0.01,
        };
        let age_decay = if age <= saturation_seconds { 1.0 }
            else { (age / saturation_seconds).powf(-1.3) };
        // XUV tracks the star's instantaneous bolometric luminosity rather than
        // freezing the entire post-disk history at its initial/average luminosity.
        let xuv_luminosity = track.luminosity_w * luminosity_scale
            * 1.0e-3 * age_decay * stage_xuv_factor;
        stellar_xuv_by_step[step] = xuv_luminosity;
        // The base atmospheric solver already contains the time of nebular
        // capture/outgassing. Limit each stellar-escape step to the atmosphere
        // that actually exists at this epoch, not the final endpoint inventory.
        let elapsed_midpoint = (step as f64 + 0.5) * dt;
        let historical_atmosphere_mass = atmospheric_history_mass_at(
            &atmosphere.history, elapsed_midpoint,
        );
        let available_atmosphere_mass = (historical_atmosphere_mass - escaped_total)
            .max(0.0).min(atmosphere.atmospheric_mass_kg);
        let planet_mass = atmosphere.solid_mass_kg + available_atmosphere_mass;
        if available_atmosphere_mass <= 0.0 || planet_mass <= 0.0 { continue; }
        let radiative_equilibrium_temperature_k = (
            track.luminosity_w * luminosity_scale * 0.7
                / (16.0 * PI * SIGMA * semi_major_axis_m.powi(2))
        ).max(0.0).powf(0.25);
        // Рівняння стану конденсованої речовини не описує режим випаровування порід.
// Радіаційну температуру зберігаємо для оцінки втечі, а температуру межі
// твердої оболонки обмежуємо каліброваною областю застосовності цього EOS.
        let escape_temperature_k = radiative_equilibrium_temperature_k.max(1.0);
        let equilibrium_temperature = radiative_equilibrium_temperature_k.clamp(1.0, 6_000.0);
        condensed_temperature_capped |= radiative_equilibrium_temperature_k > 6_000.0;
        let xuv_flux = xuv_luminosity / (4.0 * PI * semi_major_axis_m.powi(2));
        let xuv_radius = solid_radius_m * 1.1;
        let xuv_rate = if xuv_flux > 0.0 {
            0.15 * PI * xuv_radius.powi(3) * xuv_flux / (G * planet_mass)
        } else { 0.0 };

        let wind_speed_m_s: f64 = match track.stage {
            StellarTrackStage::MainSequence | StellarTrackStage::Subgiant
                | StellarTrackStage::HorizontalBranch | StellarTrackStage::RedClump => 4.0e5,
            StellarTrackStage::RedGiantBranch | StellarTrackStage::RedSupergiant
                | StellarTrackStage::AsymptoticGiantBranch => 2.0e4,
            StellarTrackStage::BlueSupergiant => 8.0e5,
            StellarTrackStage::WolfRayet => 1.5e6,
            _ => 0.0,
        };
        // Only a small fraction of intercepted wind kinetic power couples to escape.
        let intercepted_wind_power = 0.5 * track.wind_mass_loss_rate_kg_per_second
            * wind_speed_m_s.powi(2)
            * (xuv_radius.powi(2) / (4.0 * semi_major_axis_m.powi(2)));
        let wind_rate = 0.01 * intercepted_wind_power * solid_radius_m
            / (G * planet_mass);
        let jeans = SPECIES.map(|molecular_mass| {
            G * planet_mass * molecular_mass
                / (K_B * escape_temperature_k * solid_radius_m)
        });
        let requested_escape = ((xuv_rate + wind_rate).max(0.0) * dt)
            .min(available_atmosphere_mass);
        let effective_fraction = effective_escape_fraction(&atmosphere.species_mass_kg, jeans);
        let removed = remove_escaped(
            &mut atmosphere.species_mass_kg, requested_escape * effective_fraction, jeans,
        );
        stellar_escape_by_step[step] = removed;
        atmosphere.atmospheric_mass_kg = total(&atmosphere.species_mass_kg);
        atmosphere.gas_envelope_mass_kg = atmosphere.species_mass_kg.hydrogen_helium_kg;
        atmosphere.secondary_atmosphere_mass_kg =
            atmosphere.species_mass_kg.water_vapour_kg
            + atmosphere.species_mass_kg.carbon_dioxide_kg
            + atmosphere.species_mass_kg.nitrogen_kg;
        atmosphere.final_planet_mass_kg = atmosphere.solid_mass_kg + atmosphere.atmospheric_mass_kg;
        atmosphere.mass_escaped_kg += removed;
        escaped_total += removed;

        let gravity = G * atmosphere.final_planet_mass_kg / solid_radius_m.powi(2);
        atmosphere.surface_pressure_pa = atmosphere.atmospheric_mass_kg * gravity / area;
        let species = &atmosphere.species_mass_kg;
        let particles = species.hydrogen_helium_kg / SPECIES[0]
            + species.water_vapour_kg / SPECIES[1]
            + species.carbon_dioxide_kg / SPECIES[2]
            + species.nitrogen_kg / SPECIES[3];
        atmosphere.mean_molecular_mass_kg = if particles > 0.0 {
            atmosphere.atmospheric_mass_kg / particles
        } else { 0.0 };
        atmosphere.atmospheric_scale_height_m =
            if atmosphere.mean_molecular_mass_kg > 0.0 && gravity > 0.0 {
                K_B * equilibrium_temperature / (atmosphere.mean_molecular_mass_kg * gravity)
            } else { 0.0 };
        atmosphere.equilibrium_temperature_k = equilibrium_temperature;
        atmosphere.jeans_parameter = AtmosphericSpeciesFractions {
            hydrogen_helium: jeans[0], water_vapour: jeans[1],
            carbon_dioxide: jeans[2], nitrogen: jeans[3],
        };
    }

    atmosphere.final_age_seconds = end_age_seconds;

    // Project the stellar-track erosion back onto the atmosphere's existing
    // time series. CPD gas parcels use this cumulative curve to count only the
    // stellar escape that occurred after each parcel crossed the CPD boundary.
    let mut previous_elapsed = -1.0_f64;
    for frame in &atmosphere.history {
        if !frame.elapsed_time_seconds.is_finite()
            || frame.elapsed_time_seconds < 0.0
            || frame.elapsed_time_seconds > duration_seconds * (1.0 + 1.0e-9)
            || frame.elapsed_time_seconds < previous_elapsed {
            return Err("Atmospheric history must be finite, monotonic, and lie inside the stellar-evolution interval.".into());
        }
        previous_elapsed = frame.elapsed_time_seconds;
    }
    let mut cumulative_stellar_escape = 0.0_f64;
    let mut completed_steps = 0usize;
    for frame in &mut atmosphere.history {
        let elapsed_fraction = (frame.elapsed_time_seconds / duration_seconds).clamp(0.0, 1.0);
        let target_steps = ((elapsed_fraction * integration_steps as f64).floor() as usize)
            .min(integration_steps);
        while completed_steps < target_steps {
            cumulative_stellar_escape += stellar_escape_by_step[completed_steps];
            completed_steps += 1;
        }
        let old_atmospheric_mass = frame.atmospheric_mass_kg.max(0.0);
        let new_atmospheric_mass = (old_atmospheric_mass - cumulative_stellar_escape).max(0.0);
        let old_planet_mass = atmosphere.solid_mass_kg + old_atmospheric_mass;
        let new_planet_mass = atmosphere.solid_mass_kg + new_atmospheric_mass;
        if old_atmospheric_mass > 0.0 && old_planet_mass > 0.0 {
            frame.surface_pressure_pa *= (new_atmospheric_mass / old_atmospheric_mass)
                * (new_planet_mass / old_planet_mass);
        } else {
            frame.surface_pressure_pa = 0.0;
        }
        frame.atmospheric_mass_kg = new_atmospheric_mass;
        frame.mass_escaped_kg += cumulative_stellar_escape;
        let xuv_index = target_steps.min(integration_steps.saturating_sub(1));
        frame.xuv_luminosity_w = stellar_xuv_by_step[xuv_index];
    }
    if let Some(last) = atmosphere.history.last_mut() {
        last.atmospheric_mass_kg = atmosphere.atmospheric_mass_kg;
        last.surface_pressure_pa = atmosphere.surface_pressure_pa;
        last.mass_escaped_kg = atmosphere.mass_escaped_kg;
        last.xuv_luminosity_w = stellar_xuv_by_step[integration_steps - 1];
    }
    atmosphere.caveats.push(format!(
        "Time-dependent stellar-track XUV/wind erosion applied over {:.6e} s with {} substeps; additional escaped mass {:.6e} kg. The cumulative escape and XUV luminosity are mapped onto the atmospheric history for time-aware CPD parcel survival. Wind coupling is a reduced-order energy budget, not an MHD or hydrodynamic escape calculation.",
        duration_seconds, integration_steps, escaped_total
    ));
    if condensed_temperature_capped {
        atmosphere.caveats.push(
            "At least one stellar-irradiation sample exceeded 6000 K; radiative temperature was retained for escape, while the condensed/interior boundary was capped at 6000 K because the condensed EOS does not represent rock-vapor regimes.".into()
        );
    }
    atmosphere.caveats.push(format!(
        "Stellar-atmosphere endpoint sample: {:?}, luminosity {:.6e} W, wind rate {:.6e} kg/s.",
        endpoint_track.stage, endpoint_track.luminosity_w * luminosity_scale,
        endpoint_track.wind_mass_loss_rate_kg_per_second
    ));
    Ok(())
}

#[cfg(test)]
mod stellar_track_atmosphere_tests {
    use super::*;

    #[test]
    fn evolving_solar_xuv_removes_hydrogen_and_closes_mass_ledger() {
        let mut input = super::tests::input();
        input.initial_atmosphere_mass_kg = 1.0e20;
        input.initial_atmosphere_composition = AtmosphericSpeciesFractions {
            hydrogen_helium: 1.0, water_vapour: 0.0, carbon_dioxide: 0.0, nitrogen: 0.0,
        };
        input.solid_volatile_reservoir_kg = 0.0;
        input.outgassing_fraction = 0.0;
        input.disk_gas_available_kg = 0.0;
        input.xuv_saturated_luminosity_w = 0.0;
        input.stellar_age_at_start_seconds = 1.0e6 * YEAR;
        input.evolution_duration_seconds = 99.0e6 * YEAR;
        let mut atmosphere = evolve_planetary_atmosphere(&input).unwrap();
        let initial_mass = atmosphere.atmospheric_mass_kg;
        apply_stellar_track_atmospheric_evolution(
            &mut atmosphere, M_SUN, 3.828e26, 0.1 * 1.496e11, 6.371e6,
            input.stellar_age_at_start_seconds,
            input.stellar_age_at_start_seconds + input.evolution_duration_seconds,
            1.0, 64,
        ).unwrap();
        assert!(atmosphere.mass_escaped_kg > 0.0);
        assert!(atmosphere.atmospheric_mass_kg < initial_mass);
        assert!(atmosphere.history.len() > 2);
        assert!(atmosphere.history[0].xuv_luminosity_w > 0.0);
        assert!(atmosphere.history.windows(2).all(|pair|
            pair[1].mass_escaped_kg + 1.0e-12 >= pair[0].mass_escaped_kg));
        assert!(atmosphere.history.windows(2).all(|pair|
            pair[1].atmospheric_mass_kg <= pair[0].atmospheric_mass_kg + 1.0e-6));
        assert!((atmosphere.history.last().unwrap().atmospheric_mass_kg
            - atmosphere.atmospheric_mass_kg).abs() / atmosphere.atmospheric_mass_kg.max(1.0) < 1.0e-12);
        let accounted_mass = input.solid_mass_kg + input.initial_atmosphere_mass_kg
            + atmosphere.gas_captured_kg - atmosphere.mass_escaped_kg
            - atmosphere.mass_stripped_by_impact_kg;
        assert!((accounted_mass - atmosphere.final_planet_mass_kg).abs()
            / atmosphere.final_planet_mass_kg.max(1.0) < 1.0e-10);
        assert!(atmosphere.mass_conservation_error_kg.abs()
            / atmosphere.final_planet_mass_kg < 1.0e-10);
        assert_eq!(atmosphere.final_age_seconds,
            input.stellar_age_at_start_seconds + input.evolution_duration_seconds);
    }

    #[test]
    fn giant_phase_wind_is_coupled_to_atmospheric_escape() {
        let mut input = super::tests::input();
        input.initial_atmosphere_mass_kg = 1.0e22;
        input.initial_atmosphere_composition = AtmosphericSpeciesFractions {
            hydrogen_helium: 1.0, water_vapour: 0.0, carbon_dioxide: 0.0, nitrogen: 0.0,
        };
        input.solid_volatile_reservoir_kg = 0.0;
        input.outgassing_fraction = 0.0;
        input.disk_gas_available_kg = 0.0;
        input.xuv_saturated_luminosity_w = 0.0;
        input.stellar_age_at_start_seconds = 10.21e9 * YEAR;
        input.evolution_duration_seconds = 80.0e6 * YEAR;
        let mut atmosphere = evolve_planetary_atmosphere(&input).unwrap();
        let initial_mass = atmosphere.atmospheric_mass_kg;
        apply_stellar_track_atmospheric_evolution(
            &mut atmosphere, M_SUN, 3.828e26, 5.0 * 1.496e11, 6.371e6,
            input.stellar_age_at_start_seconds,
            input.stellar_age_at_start_seconds + input.evolution_duration_seconds,
            1.0, 64,
        ).unwrap();
        assert!(atmosphere.mass_escaped_kg > 0.0);
        assert!(atmosphere.atmospheric_mass_kg < initial_mass);
        assert!(atmosphere.mass_conservation_error_kg.abs()
            / atmosphere.final_planet_mass_kg < 1.0e-10);
    }
}

#[cfg(test)]
mod tests{
 use super::*;
 pub(super) fn input()->AtmosphereEvolutionInput{AtmosphereEvolutionInput{id:"earthlike".into(),solid_mass_kg:M_EARTH,solid_radius_m:6.371e6,semi_major_axis_m:1.496e11,stellar_luminosity_w:3.828e26,stellar_age_at_start_seconds:1e9*YEAR,evolution_duration_seconds:1e8*YEAR,initial_atmosphere_mass_kg:5e18,initial_atmosphere_composition:AtmosphericSpeciesFractions{hydrogen_helium:0.0,water_vapour:0.1,carbon_dioxide:0.2,nitrogen:0.7},disk_gas_available_kg:1e20,disk_gas_lifetime_seconds:1e7*YEAR,gas_accretion_rate_limit_kg_per_second:None,kelvin_helmholtz_timescale_seconds:Some(1e12),maximum_envelope_to_core_mass_ratio:None,solid_volatile_reservoir_kg:1e20,outgassing_fraction:0.1,outgassed_volatile_composition:VolatileSpeciesFractions{water_vapour:0.5,carbon_dioxide:0.3,nitrogen:0.2},xuv_saturated_luminosity_w:1e22,xuv_saturation_duration_seconds:None,xuv_decay_exponent:None,escape_efficiency:None,xuv_radius_factor:None,impact_energy_j:None,impact_elapsed_time_seconds:None,impact_coupling_efficiency:None,bond_albedo:None,integration_steps:Some(64)}}
 #[test]fn atmosphere_mass_ledger_closes(){let x=evolve_planetary_atmosphere(&input()).unwrap();assert!(x.mass_conservation_error_kg.abs()/x.final_planet_mass_kg<1e-12);assert_eq!(x.history.len(),65);}
 #[test]fn finite_disk_gas_and_pre_runaway_threshold_are_respected(){let mut i=input();i.disk_gas_available_kg=1e22;i.maximum_envelope_to_core_mass_ratio=Some(0.01);let x=evolve_planetary_atmosphere(&i).unwrap();assert!(x.gas_captured_kg<=i.solid_mass_kg*0.01+1e-6);assert!(!x.runaway_accretion_started);}
 #[test]fn massive_cold_core_can_grow_beyond_the_point_one_transition_threshold(){let mut i=input();i.solid_mass_kg=15.0*M_EARTH;i.solid_radius_m=1.15e7;i.semi_major_axis_m=5.0*1.496e11;i.stellar_age_at_start_seconds=1.0e6*YEAR;i.evolution_duration_seconds=10.0e6*YEAR;i.disk_gas_lifetime_seconds=2.7e6*YEAR;i.disk_gas_available_kg=100.0*M_EARTH;i.initial_atmosphere_mass_kg=0.0;i.initial_atmosphere_composition=AtmosphericSpeciesFractions{hydrogen_helium:1.0,water_vapour:0.0,carbon_dioxide:0.0,nitrogen:0.0};i.kelvin_helmholtz_timescale_seconds=None;i.maximum_envelope_to_core_mass_ratio=Some(0.1);i.gas_accretion_rate_limit_kg_per_second=None;i.solid_volatile_reservoir_kg=0.0;i.outgassing_fraction=0.0;i.integration_steps=Some(32);let x=evolve_planetary_atmosphere(&i).unwrap();assert!(x.runaway_accretion_started);assert!(x.runaway_gas_captured_kg>0.0);assert!(x.gas_envelope_mass_kg/i.solid_mass_kg>0.1);assert!(x.mass_conservation_error_kg.abs()/x.final_planet_mass_kg<1e-12);}
 #[test]fn low_mass_core_keeps_the_transition_threshold_without_runaway(){let mut i=input();i.solid_mass_kg=M_EARTH;i.disk_gas_available_kg=10.0*M_EARTH;i.kelvin_helmholtz_timescale_seconds=Some(1.0e10*YEAR);i.maximum_envelope_to_core_mass_ratio=Some(0.1);let x=evolve_planetary_atmosphere(&i).unwrap();assert!(!x.runaway_accretion_started);assert!(x.gas_envelope_mass_kg/i.solid_mass_kg<0.002);}
 #[test]fn secondary_atmosphere_does_not_consume_the_hhe_crossover_budget(){let mut i=input();i.solid_mass_kg=20.0*M_EARTH;i.solid_volatile_reservoir_kg=4.0*M_EARTH;i.outgassing_fraction=0.1;i.disk_gas_available_kg=10.0*M_EARTH;i.kelvin_helmholtz_timescale_seconds=Some(1.0e10);i.maximum_envelope_to_core_mass_ratio=Some(0.1);let x=evolve_planetary_atmosphere(&i).unwrap();assert!(x.gas_envelope_mass_kg>0.09*x.solid_mass_kg);assert!(x.secondary_atmosphere_mass_kg>0.0);}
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
 #[test]fn low_mass_cores_receive_a_smaller_pre_runaway_envelope_budget(){let critical=estimate_critical_core_mass_kg(150.0,2.0);let small=pre_runaway_envelope_to_core_ratio(M_EARTH,critical,0.1);let threshold=pre_runaway_envelope_to_core_ratio(critical,critical,0.1);assert!(small<0.002);assert!((threshold-0.1).abs()<1.0e-12);}
 #[test]fn disk_gap_feedback_reduces_supply_as_the_envelope_grows(){assert!(envelope_gap_feedback_factor(0.1)>envelope_gap_feedback_factor(1.0));assert!(envelope_gap_feedback_factor(1.0)>envelope_gap_feedback_factor(10.0));assert!(envelope_gap_feedback_factor(10.0)>envelope_gap_feedback_factor(50.0));}
 #[test]fn selective_escape_prefers_light_hydrogen_helium_over_heavy_secondary_gases(){let mut a=AtmosphericMassInventory{hydrogen_helium_kg:50.0,water_vapour_kg:20.0,carbon_dioxide_kg:20.0,nitrogen_kg:10.0};let before=a.clone();remove_escaped(&mut a,20.0,[5.0,40.0,80.0,60.0]);let hhe_removed=before.hydrogen_helium_kg-a.hydrogen_helium_kg;let co2_removed=before.carbon_dioxide_kg-a.carbon_dioxide_kg;assert!(hhe_removed/before.hydrogen_helium_kg>co2_removed/before.carbon_dioxide_kg);assert!((total(&before)-total(&a)-20.0).abs()<1.0e-10);}
 #[test]fn heavy_secondary_atmospheres_suppress_the_total_escape_flux(){let hhe=AtmosphericMassInventory{hydrogen_helium_kg:100.0,water_vapour_kg:0.0,carbon_dioxide_kg:0.0,nitrogen_kg:0.0};let co2=AtmosphericMassInventory{hydrogen_helium_kg:0.0,water_vapour_kg:0.0,carbon_dioxide_kg:100.0,nitrogen_kg:0.0};let jeans=[5.0,40.0,80.0,60.0];assert!(effective_escape_fraction(&co2,jeans)<effective_escape_fraction(&hhe,jeans)*0.01);}
 #[test]fn high_jeans_secondary_species_have_negligible_thermal_escape_susceptibility(){
  let susceptibility=escape_susceptibilities([4.1,31.8,77.8,49.5]);
  assert!(susceptibility[1]<1.0e-10,"water susceptibility: {}",susceptibility[1]);
  assert!(susceptibility[2]<1.0e-25,"CO2 susceptibility: {}",susceptibility[2]);
  assert!(susceptibility[3]<1.0e-18,"nitrogen susceptibility: {}",susceptibility[3]);
 }
 #[test]fn massive_cold_secondary_atmosphere_survives_the_reduced_escape_screen(){
  let mut i=input();
  i.solid_mass_kg=1.0e23;
  i.solid_radius_m=2.0e6;
  i.semi_major_axis_m=1.496e11;
  i.stellar_age_at_start_seconds=1.0e9*YEAR;
  i.evolution_duration_seconds=4.0e9*YEAR;
  i.initial_atmosphere_mass_kg=0.0;
  i.initial_atmosphere_composition=AtmosphericSpeciesFractions{hydrogen_helium:1.0,water_vapour:0.0,carbon_dioxide:0.0,nitrogen:0.0};
  i.disk_gas_available_kg=0.0;
  i.solid_volatile_reservoir_kg=1.0e20;
  i.outgassing_fraction=1.0e-5;
  i.outgassed_volatile_composition=VolatileSpeciesFractions{water_vapour:0.0,carbon_dioxide:1.0,nitrogen:0.0};
  i.xuv_saturated_luminosity_w=3.828e23;
  i.integration_steps=Some(64);
  let x=evolve_planetary_atmosphere(&i).unwrap();
  assert!(x.jeans_parameter.carbon_dioxide>60.0);
  assert!(x.atmospheric_mass_kg>0.99*x.outgassed_volatile_mass_kg,
   "retained {} of outgassed {}",x.atmospheric_mass_kg,x.outgassed_volatile_mass_kg);
  assert!(x.surface_pressure_pa>0.0);
 }
 #[test]fn exhausted_light_gas_does_not_force_remove_jeans_suppressed_heavy_gas(){
  let mut atmosphere=AtmosphericMassInventory{
   hydrogen_helium_kg:1.0,water_vapour_kg:0.0,carbon_dioxide_kg:99.0,nitrogen_kg:0.0
  };
  let removed=remove_escaped(&mut atmosphere,10.0,[1.0,1000.0,2000.0,3000.0]);
  assert!((removed-1.0).abs()<1.0e-12);
  assert_eq!(atmosphere.hydrogen_helium_kg,0.0);
  assert_eq!(atmosphere.carbon_dioxide_kg,99.0);
 }
 #[test]fn stellar_mass_controls_the_empirical_xuv_saturation_lifetime(){
  let solar=estimate_xuv_saturation_duration_seconds(M_SUN);
  let early_m=estimate_xuv_saturation_duration_seconds(0.6*M_SUN);
  let mid_late_m=estimate_xuv_saturation_duration_seconds(0.35*M_SUN);
  let late_m=estimate_xuv_saturation_duration_seconds(0.2*M_SUN);
  assert!((solar/(100.0e6*YEAR)-1.0).abs()<1.0e-12);
  assert!((early_m/(470.0e6*YEAR)-1.0).abs()<1.0e-12);
  assert!((mid_late_m/(2300.0e6*YEAR)-1.0).abs()<1.0e-12);
  assert_eq!(late_m,mid_late_m);
  assert!(solar<early_m&&early_m<mid_late_m);
  let mut evolution=input();
  evolution.xuv_saturation_duration_seconds=Some(mid_late_m);
  let snapshot=evolve_planetary_atmosphere(&evolution).unwrap();
  assert_eq!(snapshot.xuv_saturation_duration_seconds,mid_late_m);
 }
 #[test]fn xuv_saturation_lifetime_is_continuous_at_empirical_mass_bin_boundaries(){
  for boundary in [0.35*M_SUN,0.6*M_SUN]{
   let below=estimate_xuv_saturation_duration_seconds(boundary*(1.0-1.0e-9));
   let at=estimate_xuv_saturation_duration_seconds(boundary);
   let above=estimate_xuv_saturation_duration_seconds(boundary*(1.0+1.0e-9));
   assert!((below/at-1.0).abs()<1.0e-7,"below boundary {boundary}: {below} vs {at}");
   assert!((above/at-1.0).abs()<1.0e-7,"above boundary {boundary}: {above} vs {at}");
  }
 }
 #[test]fn mid_late_m_dwarf_remains_xuv_saturated_after_solar_like_activity_declines(){
  let age=500.0e6*YEAR;
  let luminosity=1.0e22;
  let solar_like=xuv(luminosity,age,estimate_xuv_saturation_duration_seconds(M_SUN),1.3);
  let mid_late_m=xuv(luminosity,age,estimate_xuv_saturation_duration_seconds(0.2*M_SUN),1.3);
  assert!(solar_like<luminosity);
  assert_eq!(mid_late_m,luminosity);
  assert!(mid_late_m>solar_like);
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

    pub(super) fn sample() -> AtmosphericVerticalProfileInput {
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


// -----------------------------------------------------------------------------
// Reduced-order equilibrium condensation and cloud-phase diagnostics.
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum CondensableSpecies {
    Water,
    CarbonDioxide,
    Methane,
    Ammonia,
    SulfurDioxide,
    HydrogenSulfide,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CondensatePhase {
    None,
    Solid,
    Liquid,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CondensableInventoryInput {
    pub species: CondensableSpecies,
    /// Total local inventory: vapour plus material available to condense.
    pub total_mass_kg: f64,
    /// Vapour mass before this equilibrium adjustment.
    pub initial_vapour_mass_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericCondensationLayerInput {
    pub id: String,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    /// Mass of the non-condensing background gas in this layer.
    pub dry_gas_mass_kg: f64,
    pub dry_gas_mean_molecular_mass_kg_per_mol: f64,
    pub condensables: Vec<CondensableInventoryInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericCondensationInput {
    pub body_id: String,
    pub layers: Vec<AtmosphericCondensationLayerInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CondensableSpeciesSnapshot {
    pub species: CondensableSpecies,
    pub saturation_vapour_pressure_pa: f64,
    pub initial_vapour_partial_pressure_pa: f64,
    pub saturation_ratio: f64,
    pub final_vapour_mass_kg: f64,
    pub condensate_mass_kg: f64,
    pub condensate_phase: CondensatePhase,
    /// Positive means latent heat is absorbed by evaporation; negative means released.
    pub latent_energy_change_j: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericCondensationLayerSnapshot {
    pub id: String,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub species: Vec<CondensableSpeciesSnapshot>,
    pub total_condensate_mass_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericCondensationSnapshot {
    pub body_id: String,
    pub layers: Vec<AtmosphericCondensationLayerSnapshot>,
    pub total_condensate_mass_kg: f64,
    pub total_latent_energy_change_j: f64,
    pub caveats: Vec<String>,
}

impl CondensableSpecies {
    fn thermodynamic_data(self) -> (f64, f64, f64, f64, f64, f64) {
        // (molar mass kg/mol, triple-point T K, triple-point P Pa,
        //  effective latent heat J/kg, critical T K, lower validity T K).
        match self {
            Self::Water => (18.01528e-3, 273.16, 611.657, 2.83e6, 647.096, 30.0),
            Self::CarbonDioxide => (44.0095e-3, 216.592, 517950.0, 5.90e5, 304.13, 10.0),
            Self::Methane => (16.043e-3, 90.694, 11696.0, 5.10e5, 190.56, 35.0),
            Self::Ammonia => (17.031e-3, 195.40, 6060.0, 1.37e6, 405.5, 80.0),
            Self::SulfurDioxide => (64.066e-3, 197.7, 1.67e5, 3.50e5, 430.7, 100.0),
            Self::HydrogenSulfide => (34.081e-3, 187.7, 2.30e5, 5.50e5, 373.2, 80.0),
        }
    }
}

/// Estimate local vapour saturation and equilibrium condensate using a
/// constant-latent-heat Clausius-Clapeyron approximation.
pub fn evaluate_atmospheric_condensation(
    input: &AtmosphericCondensationInput,
) -> Result<AtmosphericCondensationSnapshot, String> {
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    if input.layers.is_empty() {
        return Err("At least one atmospheric condensation layer is required.".into());
    }
    let mut layer_ids = std::collections::BTreeSet::new();
    let mut output_layers = Vec::with_capacity(input.layers.len());
    let mut total_condensate = 0.0;
    let mut total_latent = 0.0;
    let mut used_low_temperature_limit = false;

    for layer in &input.layers {
        if layer.id.trim().is_empty() || !layer_ids.insert(layer.id.clone()) {
            return Err("Condensation layer IDs must be non-empty and unique.".into());
        }
        positive(layer.pressure_pa, "pressurePa")?;
        positive(layer.temperature_k, "temperatureK")?;
        nonneg(layer.dry_gas_mass_kg, "dryGasMassKg")?;
        positive(layer.dry_gas_mean_molecular_mass_kg_per_mol, "dryGasMeanMolecularMassKgPerMol")?;
        if layer.condensables.is_empty() {
            return Err("Each layer must explicitly list its condensable inventories.".into());
        }

        let dry_moles = layer.dry_gas_mass_kg / layer.dry_gas_mean_molecular_mass_kg_per_mol;
        let mut species_ids = std::collections::BTreeSet::new();
        let mut species_output = Vec::with_capacity(layer.condensables.len());
        let mut layer_condensate = 0.0;

        for inventory in &layer.condensables {
            if !species_ids.insert(inventory.species) {
                return Err("A condensation layer contains a duplicate condensable species.".into());
            }
            nonneg(inventory.total_mass_kg, "totalMassKg")?;
            nonneg(inventory.initial_vapour_mass_kg, "initialVapourMassKg")?;
            if inventory.initial_vapour_mass_kg > inventory.total_mass_kg + 1.0e-12 {
                return Err("Initial vapour mass cannot exceed the total local volatile inventory.".into());
            }

            let (molar_mass, triple_t, triple_p, latent_heat, critical_t, minimum_t) =
                inventory.species.thermodynamic_data();
            let below_saturation_validity = layer.temperature_k < minimum_t;
            if below_saturation_validity {
                used_low_temperature_limit = true;
            }
            let gas_constant_specific = 8.314462618 / molar_mass;
            let saturation_pressure = if below_saturation_validity {
                // Below the validated fit range, use the cold-limit closure:
                // negligible vapour pressure and the local inventory condenses as ice.
                0.0
            } else if layer.temperature_k >= critical_t {
                layer.pressure_pa
            } else {
                let exponent = latent_heat / gas_constant_specific
                    * (1.0 / triple_t - 1.0 / layer.temperature_k);
                (triple_p.ln() + exponent).exp().min(layer.pressure_pa)
            };

            let initial_vapour_moles = inventory.initial_vapour_mass_kg / molar_mass;
            let initial_partial_pressure = if initial_vapour_moles > 0.0 {
                layer.pressure_pa * initial_vapour_moles / (dry_moles + initial_vapour_moles)
            } else {
                0.0
            };
            let saturation_ratio = if saturation_pressure > 0.0 {
                initial_partial_pressure / saturation_pressure
            } else {
                0.0
            };

            let can_condense = layer.temperature_k < critical_t
                && saturation_pressure < layer.pressure_pa;
            let saturation_capacity = if can_condense {
                dry_moles * saturation_pressure / (layer.pressure_pa - saturation_pressure)
                    * molar_mass
            } else {
                inventory.total_mass_kg
            };
            let final_vapour = inventory.total_mass_kg.min(saturation_capacity.max(0.0));
            let condensate = (inventory.total_mass_kg - final_vapour).max(0.0);
            let phase = if condensate <= inventory.total_mass_kg.max(1.0) * 1.0e-12 {
                CondensatePhase::None
            } else if layer.temperature_k < triple_t {
                CondensatePhase::Solid
            } else {
                CondensatePhase::Liquid
            };
            let latent_change = (final_vapour - inventory.initial_vapour_mass_kg) * latent_heat;

            layer_condensate += condensate;
            total_latent += latent_change;
            species_output.push(CondensableSpeciesSnapshot {
                species: inventory.species,
                saturation_vapour_pressure_pa: saturation_pressure,
                initial_vapour_partial_pressure_pa: initial_partial_pressure,
                saturation_ratio,
                final_vapour_mass_kg: final_vapour,
                condensate_mass_kg: condensate,
                condensate_phase: phase,
                latent_energy_change_j: latent_change,
            });
        }

        total_condensate += layer_condensate;
        output_layers.push(AtmosphericCondensationLayerSnapshot {
            id: layer.id.clone(),
            pressure_pa: layer.pressure_pa,
            temperature_k: layer.temperature_k,
            species: species_output,
            total_condensate_mass_kg: layer_condensate,
        });
    }

    Ok(AtmosphericCondensationSnapshot {
        body_id: input.body_id.clone(),
        layers: output_layers,
        total_condensate_mass_kg: total_condensate,
        total_latent_energy_change_j: total_latent,
        caveats: {
            let mut caveats = vec![
                "This is a local equilibrium closure, not a time-dependent cloud microphysics or nucleation model.".into(),
                "Saturation pressure uses a constant-latent-heat Clausius-Clapeyron approximation anchored at the triple point; validity is limited to the documented temperature interval for each species.".into(),
                "The caller supplies dry-gas mass and the total local volatile inventory per layer; no vertical transport, precipitation, sedimentation, droplet growth or resupply is inferred.".into(),
                "Liquid/solid selection uses the triple-point temperature as a simplified phase boundary; pressure-dependent phase diagrams and supercritical mixtures are not resolved.".into(),
                "Latent energy is reported as a diagnostic and is not fed back into the temperature profile in this stage.".into(),
            ];
            if used_low_temperature_limit {
                caveats.push("Below a species' lower saturation-fit validity bound, saturation pressure is set to zero and its local volatile inventory is placed in solid condensate; this is a conservative cold-limit closure, not an extrapolated saturation curve.".into());
            }
            caveats
        },
    })
}

#[cfg(test)]
mod atmospheric_condensation_tests {
    use super::*;

    fn water_layer(temperature_k: f64, total: f64, vapour: f64) -> AtmosphericCondensationInput {
        AtmosphericCondensationInput {
            body_id: "cloud-world".into(),
            layers: vec![AtmosphericCondensationLayerInput {
                id: "troposphere".into(),
                pressure_pa: 100_000.0,
                temperature_k,
                dry_gas_mass_kg: 1.0e6,
                dry_gas_mean_molecular_mass_kg_per_mol: 0.029,
                condensables: vec![CondensableInventoryInput {
                    species: CondensableSpecies::Water,
                    total_mass_kg: total,
                    initial_vapour_mass_kg: vapour,
                }],
            }],
        }
    }

    #[test]
    fn supersaturated_water_inventory_forms_liquid_condensate() {
        let result = evaluate_atmospheric_condensation(&water_layer(280.0, 1.0e5, 1.0e5)).unwrap();
        let water = &result.layers[0].species[0];
        assert!(water.condensate_mass_kg > 0.0);
        assert_eq!(water.condensate_phase, CondensatePhase::Liquid);
        assert!((water.final_vapour_mass_kg + water.condensate_mass_kg - 1.0e5).abs() < 1.0e-6);
        assert!(water.latent_energy_change_j < 0.0);
    }

    #[test]
    fn cold_water_condensate_is_ice() {
        let result = evaluate_atmospheric_condensation(&water_layer(240.0, 1.0e5, 1.0e5)).unwrap();
        assert_eq!(result.layers[0].species[0].condensate_phase, CondensatePhase::Solid);
    }

    #[test]
    fn cold_water_ice_condensation_remains_supported_for_outer_satellites() {
        let result = evaluate_atmospheric_condensation(&water_layer(90.0, 1.0e5, 1.0e5)).unwrap();
        assert_eq!(result.layers[0].species[0].condensate_phase, CondensatePhase::Solid);
        assert!(result.total_condensate_mass_kg > 0.0);
    }

    #[test]
    fn water_below_saturation_fit_range_uses_solid_cold_limit() {
        let result = evaluate_atmospheric_condensation(&water_layer(20.0, 1.0e5, 1.0e5)).unwrap();
        let water = &result.layers[0].species[0];
        assert_eq!(water.saturation_vapour_pressure_pa, 0.0);
        assert_eq!(water.final_vapour_mass_kg, 0.0);
        assert_eq!(water.condensate_mass_kg, 1.0e5);
        assert_eq!(water.condensate_phase, CondensatePhase::Solid);
        assert!(result.caveats.iter().any(|item| item.contains("conservative cold-limit closure")));
    }

    #[test]
    fn pure_condensable_vapour_does_not_require_a_dry_background_gas() {
        let mut input = water_layer(200.0, 1.0e5, 1.0e5);
        input.layers[0].dry_gas_mass_kg = 0.0;
        let result = evaluate_atmospheric_condensation(&input).unwrap();
        assert!((result.total_condensate_mass_kg - 1.0e5).abs() < 1.0e-6);
    }

    #[test]
    fn undersaturated_inventory_does_not_create_condensate() {
        let result = evaluate_atmospheric_condensation(&water_layer(300.0, 1.0, 1.0)).unwrap();
        assert_eq!(result.total_condensate_mass_kg, 0.0);
        assert_eq!(result.layers[0].species[0].condensate_phase, CondensatePhase::None);
    }

    #[test]
    fn volatile_inventory_caps_condensation_and_closes_mass() {
        let result = evaluate_atmospheric_condensation(&water_layer(250.0, 25.0, 25.0)).unwrap();
        let water = &result.layers[0].species[0];
        assert!((water.final_vapour_mass_kg + water.condensate_mass_kg - 25.0).abs() < 1.0e-9);
        assert!(water.final_vapour_mass_kg <= 25.0);
    }

    #[test]
    fn supercritical_temperature_does_not_make_clouds() {
        let result = evaluate_atmospheric_condensation(&water_layer(700.0, 1.0e5, 1.0e5)).unwrap();
        assert_eq!(result.total_condensate_mass_kg, 0.0);
    }

    #[test]
    fn rejects_duplicate_species_and_invalid_inventory() {
        let mut input = water_layer(250.0, 100.0, 100.0);
        let duplicate = input.layers[0].condensables[0].clone();
        input.layers[0].condensables.push(duplicate);
        assert!(evaluate_atmospheric_condensation(&input).is_err());
        let invalid = water_layer(250.0, 10.0, 11.0);
        assert!(evaluate_atmospheric_condensation(&invalid).is_err());
    }
}


// -----------------------------------------------------------------------------
// Static coupling of equilibrium cloud condensates into the vertical profile.
// -----------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericCloudProfileCouplingInput {
    pub profile: AtmosphericVerticalProfileInput,
    pub condensation: AtmosphericCondensationInput,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericCloudProfileCouplingSnapshot {
    pub profile: AtmosphericVerticalProfileSnapshot,
    pub condensation: AtmosphericCondensationSnapshot,
    pub caveats: Vec<String>,
}

/// Derive cloud mass fractions from the equilibrium condensate calculation and
/// place them into the static hydrostatic atmosphere profile exported to the game.
/// Compute the column-mean suspended cloud fraction using hydrostatic mass
/// weighting. Pressure interval is proportional to layer mass for a fixed body.
pub fn mass_weighted_cloud_condensate_fraction(
    profile: &AtmosphericVerticalProfileSnapshot,
) -> Result<f64, String> {
    if profile.layers.is_empty() {
        return Ok(0.0);
    }
    let mut weighted_fraction = 0.0;
    let mut total_pressure_span = 0.0;
    for layer in &profile.layers {
        let pressure_span = layer.bottom_pressure_pa - layer.top_pressure_pa;
        if !pressure_span.is_finite() || pressure_span <= 0.0 {
            return Err("Cloud-column weighting requires positive finite layer pressure spans.".into());
        }
        if !layer.cloud_condensate_mass_fraction.is_finite()
            || !(0.0..=1.0).contains(&layer.cloud_condensate_mass_fraction)
        {
            return Err("Cloud-column weighting requires layer cloud fractions in [0, 1].".into());
        }
        weighted_fraction += layer.cloud_condensate_mass_fraction * pressure_span;
        total_pressure_span += pressure_span;
    }
    Ok((weighted_fraction / total_pressure_span).clamp(0.0, 1.0))
}

pub fn build_atmospheric_cloud_profile_coupling(
    input: &AtmosphericCloudProfileCouplingInput,
) -> Result<AtmosphericCloudProfileCouplingSnapshot, String> {
    if input.profile.body_id != input.condensation.body_id {
        return Err("Atmosphere profile and condensation body IDs must match.".into());
    }
    if input.profile.layers.len() != input.condensation.layers.len() {
        return Err("Atmosphere profile and condensation layer counts must match.".into());
    }
    let gravity = G * input.profile.body_mass_kg / input.profile.body_radius_m.powi(2);
    let area = 4.0 * PI * input.profile.body_radius_m.powi(2);
    if !gravity.is_finite() || gravity <= 0.0 || !area.is_finite() || area <= 0.0 {
        return Err("Atmospheric cloud coupling requires valid planetary gravity and surface area.".into());
    }

    let mut profile_input = input.profile.clone();
    for (profile_layer, condensation_layer) in profile_input.layers.iter_mut()
        .zip(input.condensation.layers.iter())
    {
        if profile_layer.id != condensation_layer.id {
            return Err("Atmosphere and condensation layer IDs/order must match.".into());
        }
        let expected_pressure = (profile_layer.top_pressure_pa * profile_layer.bottom_pressure_pa).sqrt();
        let pressure_scale = expected_pressure.abs().max(condensation_layer.pressure_pa.abs()).max(1.0);
        if (expected_pressure - condensation_layer.pressure_pa).abs() > 1.0e-5 * pressure_scale {
            return Err("Condensation pressure must match the geometric-mean pressure of its profile layer.".into());
        }
        let expected_temperature = 0.5 * (profile_layer.top_temperature_k + profile_layer.bottom_temperature_k);
        let temperature_scale = expected_temperature.abs().max(condensation_layer.temperature_k.abs()).max(1.0);
        if (expected_temperature - condensation_layer.temperature_k).abs() > 1.0e-5 * temperature_scale {
            return Err("Condensation temperature must match the mean temperature of its profile layer.".into());
        }
        let hydrostatic_layer_mass = area
            * (profile_layer.bottom_pressure_pa - profile_layer.top_pressure_pa) / gravity;
        let supplied_layer_mass = condensation_layer.dry_gas_mass_kg
            + condensation_layer.condensables.iter().map(|x| x.total_mass_kg).sum::<f64>();
        let mass_scale = hydrostatic_layer_mass.abs().max(supplied_layer_mass.abs()).max(1.0);
        if !hydrostatic_layer_mass.is_finite()
            || !supplied_layer_mass.is_finite()
            || (hydrostatic_layer_mass - supplied_layer_mass).abs() > 5.0e-3 * mass_scale
        {
            return Err("Condensation-layer gas and volatile inventory must close to its hydrostatic pressure-column mass.".into());
        }
    }

    let condensation = evaluate_atmospheric_condensation(&input.condensation)?;
    for (profile_layer, condensation_layer) in profile_input.layers.iter_mut()
        .zip(condensation.layers.iter())
    {
        let layer_mass = (profile_layer.bottom_pressure_pa - profile_layer.top_pressure_pa) * area / gravity;
        if layer_mass <= 0.0 || !layer_mass.is_finite() {
            return Err("Atmospheric profile layer has invalid hydrostatic mass.".into());
        }
        profile_layer.cloud_condensate_mass_fraction =
            condensation_layer.total_condensate_mass_kg / layer_mass
                * CLOUD_SUSPENDED_CONDENSATE_FRACTION;
        if !profile_layer.cloud_condensate_mass_fraction.is_finite()
            || !(0.0..=1.0).contains(&profile_layer.cloud_condensate_mass_fraction)
        {
            return Err("Derived cloud condensate mass fraction must be in [0, 1].".into());
        }
    }
    let profile = build_atmospheric_vertical_profile(&profile_input)?;
    Ok(AtmosphericCloudProfileCouplingSnapshot {
        profile,
        condensation,
        caveats: vec![
            "Cloud condensate fractions are derived from equilibrium layer inventories; 0.1% is retained in the optically active suspended column and the remainder is treated as rapid sedimentation/rainout in this provisional static closure.".into(),
            "Gas composition fractions remain caller-supplied; the coupling does not perform atmospheric chemistry or vertical resupply after condensation.".into(),
            "Condensation remains a reduced-order equilibrium closure, not time-dependent cloud microphysics, precipitation or radiative feedback.".into(),
            "The resulting profile is generation data for rendering. Astral-1 does not evolve clouds or atmospheric layers at runtime.".into(),
        ],
    })
}

#[cfg(test)]
mod cloud_profile_coupling_tests {
    use super::*;

    fn sample_coupling() -> AtmosphericCloudProfileCouplingInput {
        let profile = super::vertical_profile_tests::sample();
        let gravity = G * profile.body_mass_kg / profile.body_radius_m.powi(2);
        let area = 4.0 * PI * profile.body_radius_m.powi(2);
        let layers = profile.layers.iter().map(|layer| {
            let layer_mass = area * (layer.bottom_pressure_pa - layer.top_pressure_pa) / gravity;
            let volatile_mass = layer_mass * 0.1;
            AtmosphericCondensationLayerInput {
                id: layer.id.clone(),
                pressure_pa: (layer.top_pressure_pa * layer.bottom_pressure_pa).sqrt(),
                temperature_k: 0.5 * (layer.top_temperature_k + layer.bottom_temperature_k),
                dry_gas_mass_kg: layer_mass - volatile_mass,
                dry_gas_mean_molecular_mass_kg_per_mol: 0.029,
                condensables: vec![CondensableInventoryInput {
                    species: CondensableSpecies::Water,
                    total_mass_kg: volatile_mass,
                    initial_vapour_mass_kg: volatile_mass,
                }],
            }
        }).collect();
        AtmosphericCloudProfileCouplingInput {
            profile,
            condensation: AtmosphericCondensationInput {
                body_id: "profile-world".into(),
                layers,
            },
        }
    }

    #[test]
    fn equilibrium_condensates_are_embedded_in_static_vertical_cloud_profile() {
        let result = build_atmospheric_cloud_profile_coupling(&sample_coupling()).unwrap();
        assert_eq!(result.profile.layers.len(), 2);
        assert_eq!(result.condensation.layers.len(), 2);
        for (profile_layer, condensation_layer) in result.profile.layers.iter()
            .zip(result.condensation.layers.iter())
        {
            let expected = condensation_layer.total_condensate_mass_kg
                / (profile_layer.bottom_pressure_pa - profile_layer.top_pressure_pa)
                * result.profile.surface_gravity_m_per_s2
                / (4.0 * PI * super::vertical_profile_tests::sample().body_radius_m.powi(2))
                * CLOUD_SUSPENDED_CONDENSATE_FRACTION;
            assert!((profile_layer.cloud_condensate_mass_fraction - expected).abs() < 1.0e-12);
        }
    }

    #[test]
    fn cloud_column_fraction_uses_hydrostatic_mass_weighting() {
        let mut profile = build_atmospheric_vertical_profile(
            &vertical_profile_tests::sample(),
        ).unwrap();
        profile.layers[0].cloud_condensate_mass_fraction = 0.1;
        profile.layers[1].cloud_condensate_mass_fraction = 0.9;
        for layer in profile.layers.iter_mut().skip(2) {
            layer.cloud_condensate_mass_fraction = 0.0;
        }
        let pressure_mass_sum = profile.layers.iter()
            .map(|layer| layer.bottom_pressure_pa - layer.top_pressure_pa)
            .sum::<f64>();
        let expected = profile.layers.iter()
            .map(|layer| layer.cloud_condensate_mass_fraction
                * (layer.bottom_pressure_pa - layer.top_pressure_pa))
            .sum::<f64>() / pressure_mass_sum;
        let actual = mass_weighted_cloud_condensate_fraction(&profile).unwrap();
        assert!((actual - expected).abs() < 1.0e-12);
        assert!((actual - 0.1).abs() > 1.0e-3,
            "unequal pressure bins must not be averaged as if they contained equal mass");
    }

    #[test]
    fn rejects_cloud_layers_that_do_not_match_hydrostatic_profile() {
        let mut input = sample_coupling();
        input.condensation.layers[0].pressure_pa *= 1.1;
        assert!(build_atmospheric_cloud_profile_coupling(&input).is_err());

        let mut input = sample_coupling();
        input.condensation.layers[0].dry_gas_mass_kg *= 0.5;
        assert!(build_atmospheric_cloud_profile_coupling(&input).is_err());
    }

    #[test]
    fn coupled_cloud_profile_and_condensate_are_exportable_as_static_planet_data() {
        let result = build_atmospheric_cloud_profile_coupling(&sample_coupling()).unwrap();
        let export = crate::planetary_generation_export::build_planetary_generation_export(
            &crate::planetary_generation_export::PlanetaryGenerationExportInput {
                body_id: result.profile.body_id.clone(),
                body_mass_kg: super::vertical_profile_tests::sample().body_mass_kg,
                body_radius_m: super::vertical_profile_tests::sample().body_radius_m,
                structure: None,
                giant_structure: None,
                atmosphere_profile: Some(result.profile.clone()),
                cloud_condensation: Some(result.condensation.clone()),
                thermal_column: None,
                volatile_inventory: None,
                volatile_geology: None,
            },
        ).unwrap();
        assert!(export.cloud_condensation.is_some());
        assert_eq!(export.atmosphere_profile.unwrap().layers[0].cloud_condensate_mass_fraction,
            result.profile.layers[0].cloud_condensate_mass_fraction);
    }
}
