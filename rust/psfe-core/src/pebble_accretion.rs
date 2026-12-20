//! Deterministic pebble-accretion demand planner (PSFE Stage 10D-1).
//! This operator creates simultaneous annular requests; the live disk solver
//! remains the authority that performs finite-reservoir allocation.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const G: f64 = 6.67430e-11;
const BOLTZMANN: f64 = 1.380649e-23;
const PROTON_MASS: f64 = 1.67262192369e-27;
const EARTH_MASS_KG: f64 = 5.9722e24;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PebbleCouplingBodyState { pub id: String, pub semi_major_axis_m: f64, pub core_mass_kg: f64 }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PebbleAccretionRequestInput {
    pub stellar_mass_kg: f64,
    pub mean_molecular_weight: f64,
    pub alpha_viscosity: f64,
    pub radial_edges_m: Vec<f64>,
    pub dust_surface_density_kg_m2: Vec<f64>,
    pub temperature_k: Vec<f64>,
    pub pressure_gradient: Vec<f64>,
    pub particle_stokes_number: Vec<f64>,
    pub bodies: Vec<PebbleCouplingBodyState>,
    pub duration_seconds: f64,
    pub feeding_zone_hill_radii: Option<f64>,
    pub minimum_stokes_number: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiskDustAccretionRequest { pub id: String, pub cell_index: usize, pub requested_mass_kg: f64 }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PebbleRequestOwner { pub request_id: String, pub body_id: String }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PebbleBodyDiagnostic { pub body_id: String, pub pebble_isolation_mass_kg: f64, pub stokes_number: f64, pub accretion_rate_kg_per_second: f64 }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PebbleAccretionStepPlan { pub requests: Vec<DiskDustAccretionRequest>, pub request_owners: Vec<PebbleRequestOwner>, pub diagnostics: Vec<PebbleBodyDiagnostic> }

fn positive(v:f64,n:&str)->Result<(),String>{if !v.is_finite()||v<=0.0{Err(format!("{n} must be finite and positive."))}else{Ok(())}}
fn cell_for_radius(edges:&[f64], radius:f64)->Result<usize,String>{
    if edges.len()<2 || radius<edges[0] || radius>edges[edges.len()-1] {return Err("Embryo orbit must lie inside the modeled disk.".into());}
    for i in 0..edges.len()-1 {if radius>=edges[i] && radius<edges[i+1]{return Ok(i);}}
    Ok(edges.len()-2)
}
fn annular_area(inner:f64,outer:f64)->f64{std::f64::consts::PI*(outer*outer-inner*inner)}
fn isolation_mass(aspect:f64,alpha:f64,gradient:f64)->f64{
    let alpha_fit=alpha.clamp(1e-4,1e-2);
    let alpha_log_ratio=1e-3_f64.log10()/alpha_fit.log10();
    let alpha_factor=0.34*alpha_log_ratio.powi(4)+0.66;
    let pressure_factor=(1.0-(gradient+2.5)/6.0).clamp(0.05,1.5);
    25.0*alpha_factor*pressure_factor*(aspect/0.05).powi(3)*EARTH_MASS_KG
}
fn rate(mass:f64,a:f64,stokes:f64,sigma:f64,temp:f64,gradient:f64,input:&PebbleAccretionRequestInput)->(f64,f64,f64){
    let sound=(BOLTZMANN*temp/(input.mean_molecular_weight*PROTON_MASS)).sqrt();
    let omega=(G*input.stellar_mass_kg/a.powi(3)).sqrt();
    let height=sound/omega;
    let aspect=height/a;
    let iso=isolation_mass(aspect,input.alpha_viscosity,gradient);
    let hill=a*(mass/(3.0*input.stellar_mass_kg)).cbrt();
    if sigma<=0.0||mass>=iso||stokes<=0.0{return(0.0,iso,hill);}
    let pebble_height=height*(input.alpha_viscosity/(input.alpha_viscosity+stokes)).sqrt();
    let rate_2d=2.0*(stokes/0.1).powf(2.0/3.0)*omega*hill.powi(2)*sigma;
    let factor=(hill/( (2.0*std::f64::consts::PI).sqrt()*pebble_height)).min(1.0);
    (rate_2d*factor,iso,hill)
}

/// Build deterministic, simultaneous per-annulus pebble demands for one interval.
pub fn create_pebble_accretion_requests(input:&PebbleAccretionRequestInput)->Result<PebbleAccretionStepPlan,String>{
    positive(input.duration_seconds,"durationSeconds")?;
    positive(input.stellar_mass_kg,"stellarMassKg")?;
    positive(input.mean_molecular_weight,"meanMolecularWeight")?;
    positive(input.alpha_viscosity,"alphaViscosity")?;
    let feeding=input.feeding_zone_hill_radii.unwrap_or(2.5);
    let minimum_stokes=input.minimum_stokes_number.unwrap_or(1e-5);
    positive(feeding,"feedingZoneHillRadii")?; positive(minimum_stokes,"minimumStokesNumber")?;
    let n=input.radial_edges_m.len().checked_sub(1).ok_or("Disk radial grid must contain at least one cell.")?;
    if input.dust_surface_density_kg_m2.len()!=n||input.temperature_k.len()!=n||input.pressure_gradient.len()!=n||input.particle_stokes_number.len()!=n{
        return Err("Pebble-coupling inputs must match the disk radial grid.".into());
    }
    for i in 0..input.radial_edges_m.len(){positive(input.radial_edges_m[i],&format!("radialEdgesM[{i}]"))?;if i>0&&input.radial_edges_m[i]<=input.radial_edges_m[i-1]{return Err("Radial edges must be strictly increasing.".into());}}
    for i in 0..n {
        let sigma=input.dust_surface_density_kg_m2[i]; let temp=input.temperature_k[i]; let stokes=input.particle_stokes_number[i];
        if !sigma.is_finite()||sigma<0.0{return Err(format!("dustSurfaceDensityKgM2[{i}] must be finite and non-negative."));}
        positive(temp,&format!("temperatureK[{i}]"))?;
        if !stokes.is_finite()||stokes<0.0{return Err(format!("particleStokesNumber[{i}] must be finite and non-negative."));}
        if !input.pressure_gradient[i].is_finite(){return Err(format!("pressureGradient[{i}] must be finite."));}
    }
    let mut ids=HashSet::new(); let mut requests=Vec::new(); let mut owners=Vec::new(); let mut diagnostics=Vec::new();
    for body in &input.bodies {
        if body.id.trim().is_empty()||!ids.insert(body.id.as_str()){return Err("Pebble-coupling body IDs must be non-empty and unique.".into());}
        positive(body.core_mass_kg,&format!("{}.coreMassKg",body.id))?;
        positive(body.semi_major_axis_m,&format!("{}.semiMajorAxisM",body.id))?;
        let cell=cell_for_radius(&input.radial_edges_m,body.semi_major_axis_m)?;
        let stokes=input.particle_stokes_number[cell];
        let (raw_rate,iso,hill)=rate(body.core_mass_kg,body.semi_major_axis_m,stokes,input.dust_surface_density_kg_m2[cell],input.temperature_k[cell],input.pressure_gradient[cell],input);
        let accretion_rate=if stokes>=minimum_stokes{raw_rate}else{0.0};
        diagnostics.push(PebbleBodyDiagnostic{body_id:body.id.clone(),pebble_isolation_mass_kg:iso,stokes_number:stokes,accretion_rate_kg_per_second:accretion_rate});
        let demand=((iso-body.core_mass_kg).max(0.0)).min(accretion_rate*input.duration_seconds);
        if demand<=0.0||hill<=0.0{continue;}
        let half_width=(feeding*hill).max(0.5*(input.radial_edges_m[cell+1]-input.radial_edges_m[cell]));
        let mut weights:Vec<(usize,f64)>=Vec::new(); let mut sum=0.0;
        for i in 0..n{
            let center=(input.radial_edges_m[i]*input.radial_edges_m[i+1]).sqrt();
            let distance=(center-body.semi_major_axis_m).abs();
            if distance>half_width{continue;}
            let sigma=(half_width*0.5).max(1.0);
            let weight=(-0.5*(distance/sigma).powi(2)).exp()*annular_area(input.radial_edges_m[i],input.radial_edges_m[i+1]);
            if weight>0.0{weights.push((i,weight));sum+=weight;}
        }
        if weights.is_empty()||sum<=0.0{weights.push((cell,1.0));sum=1.0;}
        for (i,w) in weights{
            let id=format!("pebble:{}:{i}",body.id);
            requests.push(DiskDustAccretionRequest{id:id.clone(),cell_index:i,requested_mass_kg:demand*w/sum});
            owners.push(PebbleRequestOwner{request_id:id,body_id:body.id.clone()});
        }
    }
    Ok(PebbleAccretionStepPlan{requests,request_owners:owners,diagnostics})
}

#[cfg(test)]
mod tests{
 use super::*;
 fn input()->PebbleAccretionRequestInput{PebbleAccretionRequestInput{
  stellar_mass_kg:1.98847e30,mean_molecular_weight:2.34,alpha_viscosity:1e-3,
  radial_edges_m:vec![1.0e10,2.0e10,3.0e10,4.0e10],
  dust_surface_density_kg_m2:vec![100.0,120.0,80.0],temperature_k:vec![200.0,150.0,100.0],
  pressure_gradient:vec![-2.5,-2.5,-2.5],particle_stokes_number:vec![0.01,0.01,0.01],
  bodies:vec![PebbleCouplingBodyState{id:"p1".into(),semi_major_axis_m:2.5e10,core_mass_kg:1e25}],
  duration_seconds:1e8,feeding_zone_hill_radii:None,minimum_stokes_number:None}}
 #[test] fn creates_finite_annular_demands_with_diagnostics(){let p=create_pebble_accretion_requests(&input()).unwrap();assert_eq!(p.diagnostics.len(),1);assert!(!p.requests.is_empty());let d:f64=p.requests.iter().map(|r|r.requested_mass_kg).sum();assert!(d.is_finite()&&d>=0.0);assert_eq!(p.requests.len(),p.request_owners.len());}
 #[test] fn rejects_duplicate_ids_and_grid_mismatch(){let mut x=input();x.bodies.push(x.bodies[0].clone());assert!(create_pebble_accretion_requests(&x).is_err());let mut y=input();y.temperature_k.pop();assert!(create_pebble_accretion_requests(&y).is_err());}
 #[test] fn isolation_barrier_suppresses_demand(){let mut x=input();x.bodies[0].core_mass_kg=1e30;let p=create_pebble_accretion_requests(&x).unwrap();assert!(p.requests.is_empty());assert_eq!(p.diagnostics[0].accretion_rate_kg_per_second,0.0);}
}
