//! Checkpointed long-duration N-body stability diagnostics.
//! Reports finite-interval evidence; it never claims universal or infinite-time stability.
use serde::{Deserialize,Serialize};
use crate::n_body::{NBody,NBodySnapshot};
const G:f64=6.67430e-11;
const MAX_BODIES:usize=128;
fn sub(a:[f64;3],b:[f64;3])->[f64;3]{[a[0]-b[0],a[1]-b[1],a[2]-b[2]]}
fn dot(a:[f64;3],b:[f64;3])->f64{a[0]*b[0]+a[1]*b[1]+a[2]*b[2]}
fn norm(a:[f64;3])->f64{dot(a,a).sqrt()}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct StabilityAnalysisInput{
 pub id:String,pub central_body_id:String,pub bodies:Vec<NBody>,pub duration_seconds:f64,
 pub checkpoint_interval_seconds:f64,pub maximum_time_step_seconds:f64,
 pub timestep_safety_factor:Option<f64>,pub maximum_substeps_per_checkpoint:Option<u64>,
 pub minimum_mutual_hill_spacing:Option<f64>,
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct BodyStabilityDiagnostic{
 pub body_id:String,pub initial_semi_major_axis_m:f64,pub final_semi_major_axis_m:Option<f64>,
 pub minimum_semi_major_axis_m:f64,pub maximum_semi_major_axis_m:f64,
 pub maximum_eccentricity:f64,pub became_unbound:bool,
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct StabilityAnalysisResult{
 pub id:String,pub central_body_id:String,pub requested_duration_seconds:f64,
 pub elapsed_time_seconds:f64,pub checkpoint_count:u64,pub total_integrator_steps:u64,
 pub classification:String,pub stable_over_simulated_interval:bool,
 pub ejection_detected:bool,pub mutual_hill_close_encounter_detected:bool,
 pub minimum_observed_mutual_hill_spacing:f64,pub minimum_pair_separation_m:f64,
 pub initial_energy_j:f64,pub final_energy_j:f64,pub relative_energy_drift:f64,
 pub relative_angular_momentum_drift:f64,pub body_diagnostics:Vec<BodyStabilityDiagnostic>,
 pub final_bodies:Vec<NBody>,pub caveats:Vec<String>,
}
fn orbital_state(body:&NBody,central:&NBody)->Result<(f64,f64),String>{
 let r=sub(body.position_m,central.position_m);let v=sub(body.velocity_m_per_second,central.velocity_m_per_second);
 let radius=norm(r);let mu=G*(body.mass_kg+central.mass_kg);
 if !radius.is_finite()||radius<=0.0{return Err("Invalid central-body separation in stability analysis.".into())}
 let energy=0.5*dot(v,v)-mu/radius;
 if !energy.is_finite(){return Err("Non-finite specific orbital energy.".into())}
 if energy>=0.0{return Ok((f64::INFINITY,1.0))}
 let a=-mu/(2.0*energy);
 let h2=dot(r,r)*dot(v,v)-dot(r,v).powi(2);
 let e2=(1.0+2.0*energy*h2/(mu*mu)).max(0.0);
 let e=e2.sqrt();
 if !a.is_finite()||a<=0.0||!e.is_finite(){return Err("Invalid osculating orbital elements.".into())}
 Ok((a,e))
}
fn momentum(bodies:&[NBody])->[f64;3]{let mut l=[0.0;3];for b in bodies{let r=b.position_m;let p=[b.mass_kg*b.velocity_m_per_second[0],b.mass_kg*b.velocity_m_per_second[1],b.mass_kg*b.velocity_m_per_second[2]];l[0]+=r[1]*p[2]-r[2]*p[1];l[1]+=r[2]*p[0]-r[0]*p[2];l[2]+=r[0]*p[1]-r[1]*p[0];}l}
fn energy(b:&[NBody])->f64{let mut e=0.0;for x in b{e+=0.5*x.mass_kg*dot(x.velocity_m_per_second,x.velocity_m_per_second)}for i in 0..b.len(){for j in i+1..b.len(){e-=G*b[i].mass_kg*b[j].mass_kg/norm(sub(b[i].position_m,b[j].position_m));}}e}
pub fn analyze_long_term_stability(i:&StabilityAnalysisInput)->Result<StabilityAnalysisResult,String>{
 if i.id.trim().is_empty()||i.central_body_id.trim().is_empty(){return Err("Analysis and central-body IDs must not be empty.".into())}
 if i.bodies.len()<2||i.bodies.len()>MAX_BODIES{return Err("Stability analysis requires 2..=128 bodies.".into())}
 for(v,n)in[(i.duration_seconds,"durationSeconds"),(i.checkpoint_interval_seconds,"checkpointIntervalSeconds"),(i.maximum_time_step_seconds,"maximumTimeStepSeconds")]{if !v.is_finite()||v<=0.0{return Err(format!("{n} must be finite and positive."))}}
 let safety=i.timestep_safety_factor.unwrap_or(0.05);if !safety.is_finite()||safety<=0.0||safety>0.2{return Err("timestepSafetyFactor must be in (0,0.2].".into())}
 let max_steps=i.maximum_substeps_per_checkpoint.unwrap_or(200_000);if max_steps==0{return Err("maximumSubstepsPerCheckpoint must be positive.".into())}
 let spacing=i.minimum_mutual_hill_spacing.unwrap_or(3.5);if !spacing.is_finite()||spacing<=0.0{return Err("minimumMutualHillSpacing must be finite and positive.".into())}
 let mut ids=std::collections::HashSet::new();for b in &i.bodies{if b.id.trim().is_empty()||!ids.insert(b.id.as_str())||!b.mass_kg.is_finite()||b.mass_kg<=0.0||b.position_m.iter().chain(b.velocity_m_per_second.iter()).any(|v|!v.is_finite()){return Err("Bodies must have unique IDs and finite positive masses and finite states.".into())}}
 let ci=i.bodies.iter().position(|b|b.id==i.central_body_id).ok_or_else(||"Central body was not found.".to_string())?;
 let central=&i.bodies[ci];let mut diagnostics=Vec::new();
 for b in i.bodies.iter().filter(|b|b.id!=i.central_body_id){let(a,e)=orbital_state(b,central)?;diagnostics.push(BodyStabilityDiagnostic{body_id:b.id.clone(),initial_semi_major_axis_m:a,final_semi_major_axis_m:None,minimum_semi_major_axis_m:a,maximum_semi_major_axis_m:a,maximum_eccentricity:e,became_unbound:!a.is_finite()});}
 let initial_energy=energy(&i.bodies);let initial_l=momentum(&i.bodies);let mut bodies=i.bodies.clone();
 let mut elapsed=0.0;let mut checkpoints=0;let mut total_steps=0;let mut ejection=diagnostics.iter().any(|d|d.became_unbound);
 let mut close=false;let mut min_hill=f64::INFINITY;let mut min_sep=f64::INFINITY;
 while elapsed<i.duration_seconds-(i.duration_seconds*1e-14).max(1e-9){
  let span=i.checkpoint_interval_seconds.min(i.duration_seconds-elapsed);
  let snap: NBodySnapshot=crate::n_body::integrate_n_body_adaptive(&bodies,span,i.maximum_time_step_seconds,safety,max_steps)?;
  total_steps+=snap.steps_completed;elapsed+=snap.elapsed_time_seconds;bodies=snap.bodies;checkpoints+=1;
  let c=&bodies[ci];
  for d in &mut diagnostics{let b=bodies.iter().find(|b|b.id==d.body_id).unwrap();let(a,e)=orbital_state(b,c)?;
   if !a.is_finite(){d.became_unbound=true;ejection=true}else{d.final_semi_major_axis_m=Some(a);d.minimum_semi_major_axis_m=d.minimum_semi_major_axis_m.min(a);d.maximum_semi_major_axis_m=d.maximum_semi_major_axis_m.max(a);d.maximum_eccentricity=d.maximum_eccentricity.max(e)}
  }
  let planets=bodies.iter().filter(|b|b.id!=i.central_body_id).collect::<Vec<_>>();
  for a in 0..planets.len(){for b in a+1..planets.len(){let sep=norm(sub(planets[a].position_m,planets[b].position_m));min_sep=min_sep.min(sep);
   let oa=orbital_state(planets[a],c)?.0;let ob=orbital_state(planets[b],c)?.0;
   if oa.is_finite()&&ob.is_finite(){let hill=0.5*(oa+ob)*((planets[a].mass_kg+planets[b].mass_kg)/(3.0*c.mass_kg)).cbrt();if hill>0.0{let ratio=sep/hill;min_hill=min_hill.min(ratio);if ratio<spacing{close=true}}}
  }}
 }
 let final_energy=energy(&bodies);let l=momentum(&bodies);
 let rel_e=(final_energy-initial_energy).abs()/initial_energy.abs().max(1.0);
 let l0=norm(initial_l);let rel_l=norm(sub(l,initial_l))/l0.max(1.0);
 let stable=!ejection&&!close;
 let classification=if ejection{"ejection-detected"}else if close{"mutual-hill-close-encounter"}else{"stable-over-simulated-interval"};
 Ok(StabilityAnalysisResult{id:i.id.clone(),central_body_id:i.central_body_id.clone(),requested_duration_seconds:i.duration_seconds,elapsed_time_seconds:elapsed,checkpoint_count:checkpoints,total_integrator_steps:total_steps,classification:classification.into(),stable_over_simulated_interval:stable,ejection_detected:ejection,mutual_hill_close_encounter_detected:close,minimum_observed_mutual_hill_spacing:min_hill,minimum_pair_separation_m:min_sep,initial_energy_j:initial_energy,final_energy_j:final_energy,relative_energy_drift:rel_e,relative_angular_momentum_drift:rel_l,body_diagnostics:diagnostics,final_bodies:bodies,caveats:vec![
 "Stability is classified only over the requested finite integration interval and sampled checkpoints; this is not proof of billion-year or universal stability.".into(),
 "Mutual-Hill close-encounter flags are a conservative geometric diagnostic, not a theorem that a system is dynamically unstable.".into(),
 "The model is isolated Newtonian point-mass gravity. Stellar evolution, tides, relativistic corrections, disk forces, physical collisions and mass loss are not included.".into(),
 "The configured timestep safety factor and checkpoint interval must resolve the fastest relevant encounters; increase temporal resolution for close or resonant architectures.".into()]})
}
#[cfg(test)]mod tests{
 use super::*;
 fn system()->StabilityAnalysisInput{let m=1.98847e30;let a=1.495978707e11;let b=2.0*a;let v1=(G*m/a).sqrt();let v2=(G*m/b).sqrt();StabilityAnalysisInput{id:"stability".into(),central_body_id:"star".into(),bodies:vec![
 NBody{id:"star".into(),mass_kg:m,position_m:[0.0,0.0,0.0],velocity_m_per_second:[0.0,0.0,0.0]},
 NBody{id:"p1".into(),mass_kg:5.972e24,position_m:[a,0.0,0.0],velocity_m_per_second:[0.0,v1,0.0]},
 NBody{id:"p2".into(),mass_kg:8.0e24,position_m:[0.0,b,0.0],velocity_m_per_second:[-v2,0.0,0.0]}],
 duration_seconds:20.0*86400.0,checkpoint_interval_seconds:5.0*86400.0,maximum_time_step_seconds:86400.0,timestep_safety_factor:Some(0.05),maximum_substeps_per_checkpoint:Some(1000),minimum_mutual_hill_spacing:Some(3.5)}}
 #[test]fn reports_finite_interval_stability_with_conservation_diagnostics(){let r=analyze_long_term_stability(&system()).unwrap();assert!(r.stable_over_simulated_interval);assert_eq!(r.checkpoint_count,4);assert!(r.relative_energy_drift<1e-5);assert!(r.relative_angular_momentum_drift<1e-10);assert_eq!(r.body_diagnostics.len(),2)}
 #[test]fn flags_initially_unbound_orbit(){let mut i=system();i.bodies[1].velocity_m_per_second=[0.0,60_000.0,0.0];let r=analyze_long_term_stability(&i).unwrap();assert!(r.ejection_detected);assert_eq!(r.classification,"ejection-detected")}
 #[test]fn rejects_missing_central_body_and_invalid_budget(){let mut i=system();i.central_body_id="missing".into();assert!(analyze_long_term_stability(&i).is_err());let mut i=system();i.maximum_substeps_per_checkpoint=Some(0);assert!(analyze_long_term_stability(&i).is_err())}
}
