//! 1D axisymmetric, vertically integrated circumplanetary gas-disk hydrodynamics.
use serde::{Deserialize,Serialize};
const G:f64=6.67430e-11; const KB:f64=1.380649e-23; const MP:f64=1.67262192369e-27;
const MAX_CELLS:usize=2048; const MAX_STEPS:usize=2_000_000;
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CircumplanetaryHydroInput {
 pub id:String,pub planet_mass_kg:f64,pub planet_radius_m:f64,pub radial_edges_m:Vec<f64>,
 pub initial_gas_surface_density_kg_m2:Vec<f64>,pub temperature_k:Vec<f64>,
 pub mean_molecular_weight:f64,pub alpha_viscosity:f64,pub duration_seconds:f64,
 pub photoevaporation_rate_kg_m2_s:Option<Vec<f64>>,pub planet_accretion_inner_boundary:Option<bool>,
 pub maximum_time_steps:Option<usize>,
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CircumplanetaryHydroResult {
 pub id:String,pub initial_gas_mass_kg:f64,pub final_gas_mass_kg:f64,
 pub accreted_by_planet_kg:f64,pub photoevaporated_mass_kg:f64,pub mass_conservation_error_kg:f64,
 pub completed_steps:usize,pub elapsed_time_seconds:f64,pub radial_edges_m:Vec<f64>,
 pub gas_surface_density_kg_m2:Vec<f64>,pub viscosity_m2_s:Vec<f64>,
 pub mass_flux_inward_kg_s:Vec<f64>,pub maximum_timestep_seconds:f64,pub status:String,pub caveats:Vec<String>,
}
fn pos(x:f64,n:&str)->Result<(),String>{if !x.is_finite()||x<=0.0{Err(format!("{n} must be finite and positive."))}else{Ok(())}}
fn nonneg(x:f64,n:&str)->Result<(),String>{if !x.is_finite()||x<0.0{Err(format!("{n} must be finite and non-negative."))}else{Ok(())}}
fn area(a:f64,b:f64)->f64{std::f64::consts::PI*(b*b-a*a)}
fn mass(edges:&[f64],s:&[f64])->f64{s.iter().enumerate().map(|(k,v)|v*area(edges[k],edges[k+1])).sum()}
pub fn evolve_circumplanetary_hydrodynamics(i:&CircumplanetaryHydroInput)->Result<CircumplanetaryHydroResult,String>{
 if i.id.trim().is_empty(){return Err("id must not be empty.".into())}
 for(v,n)in[(i.planet_mass_kg,"planetMassKg"),(i.planet_radius_m,"planetRadiusM"),(i.mean_molecular_weight,"meanMolecularWeight"),(i.duration_seconds,"durationSeconds")]{pos(v,n)?}
 if !i.alpha_viscosity.is_finite()||!(0.0..=1.0).contains(&i.alpha_viscosity){return Err("alphaViscosity must be within [0,1].".into())}
 let n=i.initial_gas_surface_density_kg_m2.len();
 if !(4..=MAX_CELLS).contains(&n)||i.radial_edges_m.len()!=n+1||i.temperature_k.len()!=n{return Err("Invalid CPD radial grid or profile lengths.".into())}
 if let Some(v)=&i.photoevaporation_rate_kg_m2_s{if v.len()!=n{return Err("Photoevaporation profile must match the radial grid.".into())}for(k,x)in v.iter().enumerate(){nonneg(*x,&format!("photoevaporationRate[{k}]"))?}}
 for k in 0..=n{pos(i.radial_edges_m[k],&format!("radialEdgesM[{k}]"))?;if k>0&&i.radial_edges_m[k]<=i.radial_edges_m[k-1]{return Err("radialEdgesM must be strictly increasing.".into())}}
 if i.radial_edges_m[0]<i.planet_radius_m{return Err("Inner disk edge lies inside the planet.".into())}
 let mut sigma=i.initial_gas_surface_density_kg_m2.clone();
 for(k,x)in sigma.iter().enumerate(){nonneg(*x,&format!("surfaceDensity[{k}]"))?}
 for(k,x)in i.temperature_k.iter().enumerate(){pos(*x,&format!("temperatureK[{k}]"))?}
 let r:Vec<f64>=(0..n).map(|k|0.5*(i.radial_edges_m[k]+i.radial_edges_m[k+1])).collect();
 let mut nu=vec![0.0;n];
 for k in 0..n{let omega=(G*i.planet_mass_kg/r[k].powi(3)).sqrt();let cs2=KB*i.temperature_k[k]/(i.mean_molecular_weight*MP);let h=cs2.sqrt()/omega;
  if h>=r[k]{return Err(format!("CPD cell {k} is not geometrically thin."))}
  nu[k]=i.alpha_viscosity*cs2/omega;
 }
 let initial=mass(&i.radial_edges_m,&sigma);let sink=i.photoevaporation_rate_kg_m2_s.clone().unwrap_or_else(||vec![0.0;n]);
 let inner=i.planet_accretion_inner_boundary.unwrap_or(true);let limit=i.maximum_time_steps.unwrap_or(500_000);
 if limit==0||limit>MAX_STEPS{return Err(format!("maximumTimeSteps must be 1..={MAX_STEPS}"))}
 let(mut t,mut steps,mut acc,mut photo,mut maxdt):(f64,usize,f64,f64,f64)=(0.0,0,0.0,0.0,0.0);let mut flux=vec![0.0;n+1];
 while t<i.duration_seconds{
  if steps>=limit{return Err(format!("CPD hydro exceeded maximumTimeSteps={limit}"))}
  let mut dt=i.duration_seconds-t;
  for k in 0..n{let dr=i.radial_edges_m[k+1]-i.radial_edges_m[k];if nu[k]>0.0{dt=dt.min(0.10*dr*dr/nu[k])}
   let a=area(i.radial_edges_m[k],i.radial_edges_m[k+1]);let m=sigma[k]*a;let loss=sink[k]*a;if loss>0.0&&m>0.0{dt=dt.min(0.2*m/loss)}}
  if inner&&nu[0]>0.0{let q=sigma[0]*nu[0]*r[0].sqrt();let f=6.0*std::f64::consts::PI*i.radial_edges_m[0].sqrt()*q/(r[0]-i.radial_edges_m[0]);if f>0.0{dt=dt.min(0.2*sigma[0]*area(i.radial_edges_m[0],i.radial_edges_m[1])/f)}}
  if !dt.is_finite()||dt<=0.0{return Err("Invalid adaptive CPD timestep.".into())}
  flux.fill(0.0);
  if inner{let q=sigma[0]*nu[0]*r[0].sqrt();flux[0]=6.0*std::f64::consts::PI*i.radial_edges_m[0].sqrt()*q/(r[0]-i.radial_edges_m[0])}
  for e in 1..n{let q0=sigma[e-1]*nu[e-1]*r[e-1].sqrt();let q1=sigma[e]*nu[e]*r[e].sqrt();flux[e]=6.0*std::f64::consts::PI*i.radial_edges_m[e].sqrt()*(q1-q0)/(r[e]-r[e-1])}
  let mut next=sigma.clone();
  for k in 0..n{let a=area(i.radial_edges_m[k],i.radial_edges_m[k+1]);let loss=(sink[k]*a).min(sigma[k]*a/dt);let m=sigma[k]*a+dt*(flux[k+1]-flux[k]-loss);
   if m < -initial.max(1.0)*1e-12{return Err(format!("Negative CPD cell mass at index {k}; reduce timestep."))}
   next[k]=m.max(0.0)/a;photo+=dt*loss}
  acc+=dt*flux[0];sigma=next;t+=dt;steps+=1;maxdt=maxdt.max(dt);
 }
 let final_mass=mass(&i.radial_edges_m,&sigma);let err=initial-final_mass-acc-photo;
 if err.abs()/initial.max(1.0)>5e-8{return Err(format!("CPD mass ledger residual {:.6e}",err/initial.max(1.0)))}
 flux.fill(0.0);
 if inner{flux[0]=6.0*std::f64::consts::PI*i.radial_edges_m[0].sqrt()*sigma[0]*nu[0]*r[0].sqrt()/(r[0]-i.radial_edges_m[0])}
 for e in 1..n{let a=sigma[e-1]*nu[e-1]*r[e-1].sqrt();let b=sigma[e]*nu[e]*r[e].sqrt();flux[e]=6.0*std::f64::consts::PI*i.radial_edges_m[e].sqrt()*(b-a)/(r[e]-r[e-1])}
 Ok(CircumplanetaryHydroResult{id:i.id.clone(),initial_gas_mass_kg:initial,final_gas_mass_kg:final_mass,accreted_by_planet_kg:acc,photoevaporated_mass_kg:photo,mass_conservation_error_kg:err,completed_steps:steps,elapsed_time_seconds:t,radial_edges_m:i.radial_edges_m.clone(),gas_surface_density_kg_m2:sigma,viscosity_m2_s:nu,mass_flux_inward_kg_s:flux,maximum_timestep_seconds:maxdt,status:if final_mass>0.0{"evolved"}else{"depleted"}.into(),caveats:vec![
 "1D axisymmetric vertically integrated alpha-viscous hydrodynamics; not a 2D/3D radiation-hydrodynamics solution.".into(),
 "Non-axisymmetric planetary spiral waves, shocks, magnetic stresses, self-gravity and coupled thermal evolution are not resolved.".into(),
 "Temperature is prescribed; outer-boundary mass supply is zero and must be coupled explicitly to the circumstellar disk.".into()]})
}
#[cfg(test)]mod tests{
 use super::*;
 fn fixture()->CircumplanetaryHydroInput{let n=24;CircumplanetaryHydroInput{id:"cpd".into(),planet_mass_kg:1.898e27,planet_radius_m:7e7,radial_edges_m:(0..=n).map(|k|1.5e8+k as f64/n as f64*8.5e8).collect(),initial_gas_surface_density_kg_m2:vec![1000.0;n],temperature_k:vec![150.0;n],mean_molecular_weight:2.34,alpha_viscosity:1e-3,duration_seconds:1e7,photoevaporation_rate_kg_m2_s:None,planet_accretion_inner_boundary:Some(true),maximum_time_steps:Some(200_000)}}
 #[test]fn viscous_transport_conserves_mass(){let x=evolve_circumplanetary_hydrodynamics(&fixture()).unwrap();assert!(x.accreted_by_planet_kg>0.0);assert!(x.final_gas_mass_kg<x.initial_gas_mass_kg);assert!(x.mass_conservation_error_kg.abs()/x.initial_gas_mass_kg<5e-8);assert!(x.gas_surface_density_kg_m2.iter().all(|v|v.is_finite()&&*v>=0.0))}
 #[test]fn photoevaporation_is_a_separate_mass_sink(){let mut i=fixture();i.planet_accretion_inner_boundary=Some(false);i.photoevaporation_rate_kg_m2_s=Some(vec![1e-12;24]);let x=evolve_circumplanetary_hydrodynamics(&i).unwrap();assert!(x.photoevaporated_mass_kg>0.0);assert_eq!(x.accreted_by_planet_kg,0.0);assert!(x.mass_conservation_error_kg.abs()/x.initial_gas_mass_kg<5e-8)}
 #[test]fn rejects_bad_grid_and_thick_disk(){let mut i=fixture();i.radial_edges_m[5]=i.radial_edges_m[4];assert!(evolve_circumplanetary_hydrodynamics(&i).is_err());let mut i=fixture();i.temperature_k=vec![1e9;24];assert!(evolve_circumplanetary_hydrodynamics(&i).is_err())}
}
