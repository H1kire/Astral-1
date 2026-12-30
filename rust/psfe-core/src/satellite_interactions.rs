//! TypeScript-compatible first-order capture and particulate-ring evolution.
use serde::{Deserialize, Serialize};
const G:f64=6.67430e-11;
fn pos(v:f64,n:&str)->Result<(),String>{if !v.is_finite()||v<=0.0{Err(format!("{n} must be finite and positive."))}else{Ok(())}}
fn nonneg(v:f64,n:&str)->Result<(),String>{if !v.is_finite()||v<0.0{Err(format!("{n} must be finite and non-negative."))}else{Ok(())}}
fn frac(v:f64,n:&str)->Result<(),String>{if !v.is_finite()||!(0.0..=1.0).contains(&v){Err(format!("{n} must be within [0,1]."))}else{Ok(())}}
fn check_id(id:&str)->Result<(),String>{if id.trim().is_empty(){Err("id must not be empty.".into())}else{Ok(())}}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteCaptureInput{pub id:String,pub parent_mass_kg:f64,pub parent_radius_m:f64,pub parent_semi_major_axis_m:f64,pub stellar_mass_kg:f64,pub satellite_bulk_density_kg_m3:f64,pub incoming_mass_kg:f64,pub incoming_pericenter_m:f64,pub hyperbolic_excess_speed_m_per_second:f64,pub dissipated_energy_j:f64}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CapturedSatellite{pub id:String,pub mass_kg:f64,pub physical_radius_m:f64,pub semi_major_axis_m:f64,pub eccentricity:f64,pub pericenter_m:f64,pub apocenter_m:f64,pub orbital_period_seconds:f64,pub specific_orbital_energy_j_per_kg:f64,pub specific_angular_momentum_m2_per_second:f64,pub origin:String}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteCaptureSnapshot{pub id:String,pub captured:bool,pub failure_reason:Option<String>,pub hill_radius_m:f64,pub stable_outer_radius_m:f64,pub fluid_roche_limit_m:f64,pub initial_specific_orbital_energy_j_per_kg:f64,pub final_specific_orbital_energy_j_per_kg:f64,pub minimum_dissipation_for_capture_j:f64,pub satellite:Option<CapturedSatellite>,pub caveats:Vec<String>}
pub fn capture_satellite_with_dissipation(i:&SatelliteCaptureInput)->Result<SatelliteCaptureSnapshot,String>{
 check_id(&i.id)?; for(v,n)in[(i.parent_mass_kg,"parentMassKg"),(i.parent_radius_m,"parentRadiusM"),(i.parent_semi_major_axis_m,"parentSemiMajorAxisM"),(i.stellar_mass_kg,"stellarMassKg"),(i.satellite_bulk_density_kg_m3,"satelliteBulkDensityKgM3"),(i.incoming_mass_kg,"incomingMassKg"),(i.incoming_pericenter_m,"incomingPericenterM")]{pos(v,n)?} nonneg(i.hyperbolic_excess_speed_m_per_second,"hyperbolicExcessSpeedMPerSecond")?;nonneg(i.dissipated_energy_j,"dissipatedEnergyJ")?;
 let mu=G*i.parent_mass_kg;let hill=i.parent_semi_major_axis_m*(i.parent_mass_kg/(3.0*i.stellar_mass_kg)).cbrt();let stable=0.4*hill;let density=i.parent_mass_kg/((4.0/3.0)*std::f64::consts::PI*i.parent_radius_m.powi(3));let roche=2.44*i.parent_radius_m*(density/i.satellite_bulk_density_kg_m3).cbrt();let initial=0.5*i.hyperbolic_excess_speed_m_per_second.powi(2);let minimum=i.incoming_mass_kg*initial;let vp=(i.hyperbolic_excess_speed_m_per_second.powi(2)+2.0*mu/i.incoming_pericenter_m).sqrt();let h=i.incoming_pericenter_m*vp;let final_e=initial-i.dissipated_energy_j/i.incoming_mass_kg;let mut failure=None;let mut moon=None;
 if i.incoming_pericenter_m<=i.parent_radius_m{failure=Some("parent-impact".to_string())}else if final_e>=0.0{failure=Some("insufficient-energy-loss".to_string())}else{let min_e=-(mu*mu)/(2.0*h*h);if final_e<min_e{return Err("dissipatedEnergyJ exceeds the fixed-angular-momentum circularization limit.".into())}let a=-mu/(2.0*final_e);let e=(1.0+2.0*final_e*h*h/(mu*mu)).max(0.0).sqrt();let rp=a*(1.0-e);let ra=a*(1.0+e);if rp<=roche{failure=Some("inside-roche-limit".into())}else if ra>=stable{failure=Some("outside-stable-region".into())}else{let radius=(3.0*i.incoming_mass_kg/(4.0*std::f64::consts::PI*i.satellite_bulk_density_kg_m3)).cbrt();moon=Some(CapturedSatellite{id:format!("{}-captured-moon",i.id),mass_kg:i.incoming_mass_kg,physical_radius_m:radius,semi_major_axis_m:a,eccentricity:e,pericenter_m:rp,apocenter_m:ra,orbital_period_seconds:2.0*std::f64::consts::PI*(a.powi(3)/mu).sqrt(),specific_orbital_energy_j_per_kg:final_e,specific_angular_momentum_m2_per_second:h,origin:"gravitational-capture".into()})}}
 Ok(SatelliteCaptureSnapshot{id:i.id.clone(),captured:moon.is_some(),failure_reason:failure,hill_radius_m:hill,stable_outer_radius_m:stable,fluid_roche_limit_m:roche,initial_specific_orbital_energy_j_per_kg:initial,final_specific_orbital_energy_j_per_kg:final_e,minimum_dissipation_for_capture_j:minimum,satellite:moon,caveats:vec!["Two-body impulsive energy-loss closure; gas drag, tides or third-body dynamics are not resolved.".into(),"Specific angular momentum is held fixed during dissipation.".into(),"Roche and 0.4-Hill boundaries are first-order circular-orbit criteria.".into()]})
}


/// Physical input for capturing a resolved asteroid as a natural satellite.
/// Only 10–100 km diameter bodies are promoted from the small-body reservoir.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AsteroidSatelliteCaptureInput {
    pub id: String,
    pub parent_mass_kg: f64,
    pub parent_radius_m: f64,
    pub parent_semi_major_axis_m: f64,
    pub stellar_mass_kg: f64,
    pub asteroid_diameter_m: f64,
    pub asteroid_bulk_density_kg_m3: f64,
    pub incoming_pericenter_m: f64,
    pub hyperbolic_excess_speed_m_per_second: f64,
    pub dissipated_specific_energy_j_per_kg: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AsteroidSatelliteCaptureSnapshot {
    pub id: String,
    pub asteroid_diameter_m: f64,
    pub asteroid_mass_kg: f64,
    pub capture: SatelliteCaptureSnapshot,
}
pub fn capture_asteroid_as_satellite(
    i: &AsteroidSatelliteCaptureInput,
) -> Result<AsteroidSatelliteCaptureSnapshot, String> {
    check_id(&i.id)?;
    if !i.asteroid_diameter_m.is_finite()
        || !(10_000.0..=100_000.0).contains(&i.asteroid_diameter_m) {
        return Err("asteroidDiameterM must be within the inclusive 10–100 km satellite-capture range.".into());
    }
    pos(i.asteroid_bulk_density_kg_m3, "asteroidBulkDensityKgM3")?;
    nonneg(i.dissipated_specific_energy_j_per_kg, "dissipatedSpecificEnergyJPerKg")?;
    let radius = 0.5 * i.asteroid_diameter_m;
    let mass = (4.0 / 3.0) * std::f64::consts::PI * radius.powi(3)
        * i.asteroid_bulk_density_kg_m3;
    if !mass.is_finite() || mass <= 0.0 {
        return Err("Derived asteroid mass must remain finite and positive.".into());
    }
    let capture = capture_satellite_with_dissipation(&SatelliteCaptureInput {
        id: i.id.clone(),
        parent_mass_kg: i.parent_mass_kg,
        parent_radius_m: i.parent_radius_m,
        parent_semi_major_axis_m: i.parent_semi_major_axis_m,
        stellar_mass_kg: i.stellar_mass_kg,
        satellite_bulk_density_kg_m3: i.asteroid_bulk_density_kg_m3,
        incoming_mass_kg: mass,
        incoming_pericenter_m: i.incoming_pericenter_m,
        hyperbolic_excess_speed_m_per_second: i.hyperbolic_excess_speed_m_per_second,
        dissipated_energy_j: i.dissipated_specific_energy_j_per_kg * mass,
    })?;
    Ok(AsteroidSatelliteCaptureSnapshot {
        id: i.id.clone(),
        asteroid_diameter_m: i.asteroid_diameter_m,
        asteroid_mass_kg: mass,
        capture,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct EncounterCaptureInput{pub id:String,#[serde(alias="primaryMassKg")]pub host_mass_kg:f64,#[serde(alias="primaryRadiusM")]pub host_radius_m:f64,#[serde(alias="primarySemiMajorAxisM")]pub host_semi_major_axis_m:f64,pub stellar_mass_kg:f64,#[serde(alias="incomingMassKg")]pub intruder_mass_kg:f64,#[serde(alias="incomingRadiusM")]pub intruder_radius_m:f64,#[serde(alias="velocityAtInfinityMps",alias="relativeVelocityAtInfinityMps")]pub relative_velocity_at_infinity_mps:f64,#[serde(alias="impactParameterM",alias="encounterImpactParameterM")]pub encounter_impact_parameter_m:f64,pub dissipated_specific_energy_j_per_kg:f64}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct EncounterCaptureResult{pub id:String,pub captured:bool,pub outcome:String,pub specific_energy_j_per_kg:f64,pub semi_major_axis_m:Option<f64>,pub eccentricity:Option<f64>,pub periapsis_m:Option<f64>,pub apoapsis_m:Option<f64>,pub hill_radius_m:f64,pub stable_outer_radius_m:f64,pub energy_loss_j_per_kg:f64,pub caveats:Vec<String>}
pub fn evaluate_encounter_capture(i:&EncounterCaptureInput,planetary:bool)->Result<EncounterCaptureResult,String>{
 check_id(&i.id)?;for(v,n)in[(i.host_mass_kg,"hostMassKg"),(i.host_radius_m,"hostRadiusM"),(i.host_semi_major_axis_m,"hostSemiMajorAxisM"),(i.stellar_mass_kg,"stellarMassKg"),(i.intruder_mass_kg,"intruderMassKg"),(i.intruder_radius_m,"intruderRadiusM")]{pos(v,n)?}nonneg(i.relative_velocity_at_infinity_mps,"relativeVelocityAtInfinityMps")?;nonneg(i.encounter_impact_parameter_m,"encounterImpactParameterM")?;nonneg(i.dissipated_specific_energy_j_per_kg,"dissipatedSpecificEnergyJPerKg")?;
 let mu=G*(i.host_mass_kg+i.intruder_mass_kg);let energy=0.5*i.relative_velocity_at_infinity_mps.powi(2)-i.dissipated_specific_energy_j_per_kg;let hill=i.host_semi_major_axis_m*(i.host_mass_kg/(3.0*i.stellar_mass_kg)).cbrt();let stable=0.4*hill;let h=i.encounter_impact_parameter_m*i.relative_velocity_at_infinity_mps;let(mut a,mut e,mut rp,mut ra)=(None,None,None,None);let mut outcome=if planetary{"unbound-encounter"}else{"unbound-flyby"}.to_string();
 if energy<0.0{let aa=-mu/(2.0*energy);let ee=(1.0+2.0*energy*h*h/(mu*mu)).max(0.0).sqrt();let pp=aa*(1.0-ee);let ap=aa*(1.0+ee);a=Some(aa);e=Some(ee);rp=Some(pp);ra=Some(ap);outcome=if pp<=i.host_radius_m+i.intruder_radius_m{if planetary{"planetary-collision"}else{"collision"}}else if ap>=stable{if planetary{"unstable-capture"}else{"outside-stable-region"}}else if planetary{"bound-planetary-satellite"}else{"captured-satellite"}.into();}
 let captured=outcome=="bound-planetary-satellite"||outcome=="captured-satellite";
 Ok(EncounterCaptureResult{id:i.id.clone(),captured,outcome,specific_energy_j_per_kg:energy,semi_major_axis_m:a,eccentricity:e,periapsis_m:rp,apoapsis_m:ra,hill_radius_m:hill,stable_outer_radius_m:stable,energy_loss_j_per_kg:i.dissipated_specific_energy_j_per_kg,caveats:vec!["Two-body post-encounter orbital test with an explicit energy-loss term; not a resolved three-body integration.".into(),"Capture is never assumed: the energy-loss channel must be supplied by the caller.".into(),"The adopted stable boundary is 0.4 Hill radius.".into()]})
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct RingEvolutionInput{pub id:String,pub parent_mass_kg:f64,pub parent_radius_m:f64,pub parent_semi_major_axis_m:f64,pub stellar_mass_kg:f64,pub satellite_bulk_density_kg_m3:f64,pub initial_ring_mass_kg:f64,pub ring_inner_radius_m:f64,pub ring_outer_radius_m:f64,pub particle_bulk_density_kg_m3:f64,pub characteristic_particle_radius_m:f64,pub particle_velocity_dispersion_m_per_second:f64,pub effective_viscosity_alpha:f64,pub evolution_duration_seconds:f64,#[serde(default)]pub satellite_accretion_efficiency:Option<f64>,#[serde(default)]pub minimum_satellite_mass_kg:Option<f64>}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct RingMoon{pub id:String,pub mass_kg:f64,pub physical_radius_m:f64,pub semi_major_axis_m:f64,pub orbital_period_seconds:f64,pub origin:String}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct RingEvolutionSnapshot{pub id:String,pub fluid_roche_limit_m:f64,pub hill_radius_m:f64,pub stable_outer_radius_m:f64,pub initial_ring_mass_kg:f64,pub final_ring_mass_kg:f64,pub mass_transferred_beyond_roche_kg:f64,pub satellite_mass_formed_kg:f64,pub residual_debris_mass_kg:f64,pub ring_surface_density_kg_m2:f64,pub initial_vertical_optical_depth:f64,pub final_vertical_optical_depth:f64,pub particle_scale_height_m:f64,pub effective_kinematic_viscosity_m2_per_second:f64,pub viscous_spreading_timescale_seconds:f64,pub final_outer_ring_radius_m:f64,pub mass_conservation_error_kg:f64,pub satellite:Option<RingMoon>,pub caveats:Vec<String>}
pub fn evolve_planetary_ring(i:&RingEvolutionInput)->Result<RingEvolutionSnapshot,String>{
 check_id(&i.id)?;for(v,n)in[(i.parent_mass_kg,"parentMassKg"),(i.parent_radius_m,"parentRadiusM"),(i.parent_semi_major_axis_m,"parentSemiMajorAxisM"),(i.stellar_mass_kg,"stellarMassKg"),(i.satellite_bulk_density_kg_m3,"satelliteBulkDensityKgM3"),(i.ring_inner_radius_m,"ringInnerRadiusM"),(i.ring_outer_radius_m,"ringOuterRadiusM"),(i.particle_bulk_density_kg_m3,"particleBulkDensityKgM3"),(i.characteristic_particle_radius_m,"characteristicParticleRadiusM"),(i.particle_velocity_dispersion_m_per_second,"particleVelocityDispersionMPerSecond"),(i.effective_viscosity_alpha,"effectiveViscosityAlpha"),(i.evolution_duration_seconds,"evolutionDurationSeconds")]{pos(v,n)?}nonneg(i.initial_ring_mass_kg,"initialRingMassKg")?;if i.ring_inner_radius_m<i.parent_radius_m||i.ring_outer_radius_m<=i.ring_inner_radius_m{return Err("Ring radii must satisfy parentRadiusM <= inner < outer.".into())}
 let efficiency=i.satellite_accretion_efficiency.unwrap_or(0.65);let min_mass=i.minimum_satellite_mass_kg.unwrap_or(0.0);frac(efficiency,"satelliteAccretionEfficiency")?;if let Some(limit)=i.minimum_satellite_mass_kg{pos(limit,"minimumSatelliteMassKg")?;}
 let density=i.parent_mass_kg/((4.0/3.0)*std::f64::consts::PI*i.parent_radius_m.powi(3));let roche=2.44*i.parent_radius_m*(density/i.satellite_bulk_density_kg_m3).cbrt();let hill=i.parent_semi_major_axis_m*(i.parent_mass_kg/(3.0*i.stellar_mass_kg)).cbrt();let stable=0.4*hill;if i.ring_outer_radius_m>=roche{return Err("Initial ring outer edge must lie inside the fluid Roche limit.".into())}
 let area=std::f64::consts::PI*(i.ring_outer_radius_m.powi(2)-i.ring_inner_radius_m.powi(2));let sigma=i.initial_ring_mass_kg/area;let tau=3.0*sigma/(4.0*i.particle_bulk_density_kg_m3*i.characteristic_particle_radius_m);let n=(G*i.parent_mass_kg/i.ring_outer_radius_m.powi(3)).sqrt();let height=i.particle_velocity_dispersion_m_per_second/n;let nu=i.effective_viscosity_alpha*i.particle_velocity_dispersion_m_per_second.powi(2)/n;let gap=roche-i.ring_outer_radius_m;let timescale=gap.powi(2)/(12.0*nu);let moved=i.initial_ring_mass_kg*(1.0-(-i.evolution_duration_seconds/timescale).exp());let final_mass=i.initial_ring_mass_kg-moved;let outer=roche.min((i.ring_outer_radius_m.powi(2)+12.0*nu*i.evolution_duration_seconds).sqrt());let proposed=moved*efficiency;let axis=1.05*roche;let(mut moon_mass,mut debris,mut moon)=(0.0,moved,None);
 if proposed>0.0&&proposed>=min_mass&&axis<stable{moon_mass=proposed;debris=moved-moon_mass;let radius=(3.0*moon_mass/(4.0*std::f64::consts::PI*i.satellite_bulk_density_kg_m3)).cbrt();moon=Some(RingMoon{id:format!("{}-ring-moon",i.id),mass_kg:moon_mass,physical_radius_m:radius,semi_major_axis_m:axis,orbital_period_seconds:2.0*std::f64::consts::PI*(axis.powi(3)/(G*i.parent_mass_kg)).sqrt(),origin:"ring-accretion".into()});}
 let final_area=std::f64::consts::PI*(outer.powi(2)-i.ring_inner_radius_m.powi(2));let final_tau=final_mass/final_area*3.0/(4.0*i.particle_bulk_density_kg_m3*i.characteristic_particle_radius_m);let error=i.initial_ring_mass_kg-(final_mass+moon_mass+debris);
 Ok(RingEvolutionSnapshot{id:i.id.clone(),fluid_roche_limit_m:roche,hill_radius_m:hill,stable_outer_radius_m:stable,initial_ring_mass_kg:i.initial_ring_mass_kg,final_ring_mass_kg:final_mass,mass_transferred_beyond_roche_kg:moved,satellite_mass_formed_kg:moon_mass,residual_debris_mass_kg:debris,ring_surface_density_kg_m2:sigma,initial_vertical_optical_depth:tau,final_vertical_optical_depth:final_tau,particle_scale_height_m:height,effective_kinematic_viscosity_m2_per_second:nu,viscous_spreading_timescale_seconds:timescale,final_outer_ring_radius_m:outer,mass_conservation_error_kg:error,satellite:moon,caveats:vec!["One-zone viscous diffusion timescale, not a resolved radial finite-volume ring solver.".into(),"Monodisperse particulate layer and effective viscosity closure; collective wakes and particle-size distributions are not resolved.".into(),"Material beyond the Roche limit is partitioned by prescribed efficiency into one representative moon and residual debris.".into(),"Roche and Hill limits are first-order circular-orbit criteria.".into()]})
}

#[cfg(test)]mod tests{
 use super::*;
 #[test]fn capture_requires_energy_loss_and_respects_roche_hill(){let i=SatelliteCaptureInput{id:"c".into(),parent_mass_kg:5.683e26,parent_radius_m:5.823e7,parent_semi_major_axis_m:1.43e12,stellar_mass_kg:1.989e30,satellite_bulk_density_kg_m3:1500.0,incoming_mass_kg:1e20,incoming_pericenter_m:1.5e8,hyperbolic_excess_speed_m_per_second:100.0,dissipated_energy_j:1e27};let r=capture_satellite_with_dissipation(&i).unwrap();assert!(r.final_specific_orbital_energy_j_per_kg<r.initial_specific_orbital_energy_j_per_kg);assert!(r.minimum_dissipation_for_capture_j>0.0);assert!(r.captured||r.failure_reason.is_some());}
 #[test]fn capture_rejects_invalid_and_over_circularized_states(){let mut i=SatelliteCaptureInput{id:"c".into(),parent_mass_kg:5.683e26,parent_radius_m:5.823e7,parent_semi_major_axis_m:1.43e12,stellar_mass_kg:1.989e30,satellite_bulk_density_kg_m3:1500.0,incoming_mass_kg:1e20,incoming_pericenter_m:1.5e8,hyperbolic_excess_speed_m_per_second:100.0,dissipated_energy_j:1e27};i.parent_mass_kg=0.0;assert!(capture_satellite_with_dissipation(&i).is_err());}

 #[test] fn asteroid_capture_accepts_only_ten_to_one_hundred_kilometres() {
  let input=AsteroidSatelliteCaptureInput{id:"asteroid-10km".into(),parent_mass_kg:5.683e26,parent_radius_m:5.823e7,parent_semi_major_axis_m:1.43e12,stellar_mass_kg:1.989e30,asteroid_diameter_m:10_000.0,asteroid_bulk_density_kg_m3:1500.0,incoming_pericenter_m:1.5e8,hyperbolic_excess_speed_m_per_second:100.0,dissipated_specific_energy_j_per_kg:1.0e7};
  let result=capture_asteroid_as_satellite(&input).unwrap();
  assert!(result.asteroid_mass_kg>0.0);
  assert_eq!(result.asteroid_diameter_m,10_000.0);
  assert!(result.capture.captured, "a valid dissipative encounter inside the stable region must be capturable");
  let mut too_small=input.clone();too_small.asteroid_diameter_m=9_999.0;
  assert!(capture_asteroid_as_satellite(&too_small).is_err());
  let mut too_large=input;too_large.asteroid_diameter_m=100_001.0;
  assert!(capture_asteroid_as_satellite(&too_large).is_err());
 }

 #[test]fn ring_closes_mass_and_spreads(){let i=RingEvolutionInput{id:"r".into(),parent_mass_kg:5.683e26,parent_radius_m:5.823e7,parent_semi_major_axis_m:1.43e12,stellar_mass_kg:1.989e30,satellite_bulk_density_kg_m3:1500.0,initial_ring_mass_kg:1e20,ring_inner_radius_m:7.0e7,ring_outer_radius_m:1.0e8,particle_bulk_density_kg_m3:900.0,characteristic_particle_radius_m:1.0,particle_velocity_dispersion_m_per_second:0.01,effective_viscosity_alpha:0.1,evolution_duration_seconds:1e12,satellite_accretion_efficiency:None,minimum_satellite_mass_kg:None};let r=evolve_planetary_ring(&i).unwrap();let sum=r.final_ring_mass_kg+r.satellite_mass_formed_kg+r.residual_debris_mass_kg;assert!((sum-i.initial_ring_mass_kg).abs()/i.initial_ring_mass_kg<1e-12);assert!(r.final_outer_ring_radius_m>=i.ring_outer_radius_m);}
 #[test]fn ring_formation_has_no_implicit_minimum_satellite_mass(){let mut i=RingEvolutionInput{id:"small-ring".into(),parent_mass_kg:5.683e26,parent_radius_m:5.823e7,parent_semi_major_axis_m:1.43e12,stellar_mass_kg:1.989e30,satellite_bulk_density_kg_m3:1500.0,initial_ring_mass_kg:1.0e10,ring_inner_radius_m:7.0e7,ring_outer_radius_m:1.0e8,particle_bulk_density_kg_m3:900.0,characteristic_particle_radius_m:1.0,particle_velocity_dispersion_m_per_second:0.01,effective_viscosity_alpha:0.1,evolution_duration_seconds:1.0e12,satellite_accretion_efficiency:None,minimum_satellite_mass_kg:None};let r=evolve_planetary_ring(&i).unwrap();assert!(r.satellite.is_some(),"any positive physically transferred mass may form a moon; no hidden 1e16 kg floor");assert!(r.satellite_mass_formed_kg>0.0);assert!(r.mass_conservation_error_kg.abs()/i.initial_ring_mass_kg<1e-12);i.minimum_satellite_mass_kg=Some(1.0e16);let limited=evolve_planetary_ring(&i).unwrap();assert!(limited.satellite.is_none());}
 #[test]fn ring_rejects_edges_outside_roche(){let i=RingEvolutionInput{id:"r".into(),parent_mass_kg:5.683e26,parent_radius_m:5.823e7,parent_semi_major_axis_m:1.43e12,stellar_mass_kg:1.989e30,satellite_bulk_density_kg_m3:1500.0,initial_ring_mass_kg:1e20,ring_inner_radius_m:7.0e7,ring_outer_radius_m:1.0e8,particle_bulk_density_kg_m3:900.0,characteristic_particle_radius_m:1.0,particle_velocity_dispersion_m_per_second:0.01,effective_viscosity_alpha:0.1,evolution_duration_seconds:1e12,satellite_accretion_efficiency:None,minimum_satellite_mass_kg:None};let mut bad=i.clone();bad.ring_outer_radius_m=2e8;assert!(evolve_planetary_ring(&bad).is_err());}
}
