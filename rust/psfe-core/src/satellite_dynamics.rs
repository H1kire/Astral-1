//! Mutual Newtonian evolution of a planet and its satellite system.
//! Satellite osculating elements are converted to a barycentric Cartesian state;
//! all bodies then gravitate mutually and physical contacts halt the integration.
use serde::{Deserialize,Serialize};
use crate::n_body::{CollisionAwareNBodyInput,NBody};
use crate::collision::CollisionBody;

const G:f64=6.67430e-11;
const MAX_STEPS:u64=2_000_000;

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteOrbitInitialCondition{
 pub id:String,pub mass_kg:f64,pub physical_radius_m:f64,pub semi_major_axis_m:f64,
 pub eccentricity:f64,pub inclination_rad:f64,pub longitude_ascending_node_rad:f64,
 pub argument_periapsis_rad:f64,pub mean_anomaly_rad:f64,
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteSystemDynamicsInput{
 pub id:String,pub parent_id:String,pub parent_mass_kg:f64,pub parent_radius_m:f64,
 pub satellites:Vec<SatelliteOrbitInitialCondition>,pub duration_seconds:f64,
 pub maximum_time_step_seconds:f64,pub maximum_steps:Option<u64>,
}
#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteFinalOrbitalElements {
 pub id:String,
 /// Bound orbits have positive a; hyperbolic orbits have negative a; near-parabolic states use None.
 pub semi_major_axis_m:Option<f64>,
 pub eccentricity:f64,
 pub specific_orbital_energy_j_per_kg:f64,
 pub orbit_classification:String,
}

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteSystemDynamicsResult{
 pub id:String,pub parent_id:String,pub initial_satellite_count:usize,
 pub elapsed_time_seconds:f64,pub requested_duration_seconds:f64,
 pub integration:crate::n_body::NBodySnapshot,
 pub final_orbital_elements:Vec<SatelliteFinalOrbitalElements>,
 pub first_collision:Option<crate::collision::CollisionCandidate>,
 pub halted_by_collision:bool,pub initial_total_mass_kg:f64,
 pub final_total_mass_kg:f64,pub caveats:Vec<String>,
}
fn positive(v:f64,n:&str)->Result<(),String>{if !v.is_finite()||v<=0.0{Err(format!("{n} must be finite and positive."))}else{Ok(())}}
fn finite(v:f64,n:&str)->Result<(),String>{if !v.is_finite(){Err(format!("{n} must be finite."))}else{Ok(())}}
fn solve_eccentric_anomaly(mean:f64,e:f64)->f64{
 let m=mean.rem_euclid(2.0*std::f64::consts::PI);
 let mut x=if e<0.8{m}else{std::f64::consts::PI};
 for _ in 0..32{let f=x-e*x.sin()-m;let d=1.0-e*x.cos();let step=f/d;x-=step;if step.abs()<2e-14{break}}
 x
}
fn rotate_orbit(v:[f64;3],node:f64,inc:f64,arg:f64)->[f64;3]{
 let(cn,sn)=(node.cos(),node.sin());let(ci,si)=(inc.cos(),inc.sin());let(cw,sw)=(arg.cos(),arg.sin());
 let r11=cn*cw-sn*sw*ci;let r12=-cn*sw-sn*cw*ci;
 let r21=sn*cw+cn*sw*ci;let r22=-sn*sw+cn*cw*ci;
 [r11*v[0]+r12*v[1],r21*v[0]+r22*v[1],sw*si*v[0]+cw*si*v[1]]
}
fn dot(a:[f64;3],b:[f64;3])->f64{a[0]*b[0]+a[1]*b[1]+a[2]*b[2]}
fn add(a:[f64;3],b:[f64;3])->[f64;3]{[a[0]+b[0],a[1]+b[1],a[2]+b[2]]}
fn scale(a:[f64;3],s:f64)->[f64;3]{[a[0]*s,a[1]*s,a[2]*s]}
pub fn integrate_satellite_system(i:&SatelliteSystemDynamicsInput)->Result<SatelliteSystemDynamicsResult,String>{
 if i.id.trim().is_empty()||i.parent_id.trim().is_empty(){return Err("System and parent IDs must not be empty.".into())}
 if i.satellites.is_empty(){return Err("Satellite system requires at least one satellite.".into())}
 positive(i.parent_mass_kg,"parentMassKg")?;positive(i.parent_radius_m,"parentRadiusM")?;
 positive(i.duration_seconds,"durationSeconds")?;positive(i.maximum_time_step_seconds,"maximumTimeStepSeconds")?;
 let max_steps=i.maximum_steps.unwrap_or(500_000);
 if max_steps==0||max_steps>MAX_STEPS{return Err(format!("maximumSteps must be 1..={MAX_STEPS}"))}
 let mut ids=std::collections::HashSet::new();ids.insert(i.parent_id.as_str());
 let mut total_mass=i.parent_mass_kg;
 let mut states=Vec::with_capacity(i.satellites.len());
 for (index,s) in i.satellites.iter().enumerate(){
  if s.id.trim().is_empty()||!ids.insert(s.id.as_str()){return Err("Satellite IDs must be non-empty and unique, including the parent.".into())}
  positive(s.mass_kg,&format!("satellites[{index}].massKg"))?;positive(s.physical_radius_m,&format!("satellites[{index}].physicalRadiusM"))?;
  positive(s.semi_major_axis_m,&format!("satellites[{index}].semiMajorAxisM"))?;
  for (v,n) in [(s.inclination_rad,"inclinationRad"),(s.longitude_ascending_node_rad,"longitudeAscendingNodeRad"),(s.argument_periapsis_rad,"argumentPeriapsisRad"),(s.mean_anomaly_rad,"meanAnomalyRad")]{finite(v,&format!("satellites[{index}].{n}"))?}
  if !s.eccentricity.is_finite()||!(0.0..1.0).contains(&s.eccentricity){return Err(format!("Satellite '{}' eccentricity must be in [0,1).",s.id))}
  let q=s.semi_major_axis_m*(1.0-s.eccentricity);
  if q<=i.parent_radius_m+s.physical_radius_m{return Err(format!("Satellite '{}' initial osculating periapsis intersects the parent.",s.id))}
  let mu=G*(i.parent_mass_kg+s.mass_kg);
  let ecc_anomaly=solve_eccentric_anomaly(s.mean_anomaly_rad,s.eccentricity);
  let ce=ecc_anomaly.cos();let se=ecc_anomaly.sin();let root=(1.0-s.eccentricity*s.eccentricity).sqrt();
  let denom=1.0-s.eccentricity*ce;
  let pos=rotate_orbit([s.semi_major_axis_m*(ce-s.eccentricity),s.semi_major_axis_m*root*se,0.0],s.longitude_ascending_node_rad,s.inclination_rad,s.argument_periapsis_rad);
  let vel=rotate_orbit([-((mu/s.semi_major_axis_m).sqrt())*se/denom,((mu/s.semi_major_axis_m).sqrt())*root*ce/denom,0.0],s.longitude_ascending_node_rad,s.inclination_rad,s.argument_periapsis_rad);
  states.push((s,pos,vel));total_mass+=s.mass_kg;
 }
 // Convert parent-centric osculating states to the system barycentric frame.
 let mut weighted_position=[0.0;3];let mut weighted_velocity=[0.0;3];
 for(s,p,v)in &states{weighted_position=add(weighted_position,scale(*p,s.mass_kg));weighted_velocity=add(weighted_velocity,scale(*v,s.mass_kg))}
 let parent_position=scale(weighted_position,-1.0/i.parent_mass_kg);
 let parent_velocity=scale(weighted_velocity,-1.0/i.parent_mass_kg);
 let mut bodies=vec![CollisionBody{body:NBody{id:i.parent_id.clone(),mass_kg:i.parent_mass_kg,position_m:parent_position,velocity_m_per_second:parent_velocity},physical_radius_m:i.parent_radius_m}];
 for(s,p,v)in &states{bodies.push(CollisionBody{body:NBody{id:s.id.clone(),mass_kg:s.mass_kg,position_m:add(parent_position,*p),velocity_m_per_second:add(parent_velocity,*v)},physical_radius_m:s.physical_radius_m})}
 let steps=(i.duration_seconds/i.maximum_time_step_seconds).ceil().max(1.0) as u64;
 if steps>max_steps{return Err(format!("Satellite integration needs {steps} steps, exceeding maximumSteps={max_steps}."))}
 let dt=i.duration_seconds/steps as f64;
 let result=crate::n_body::integrate_n_body_with_collision_detection(&CollisionAwareNBodyInput{bodies,time_step_seconds:dt,steps})?;
 let final_mass=result.integration.bodies.iter().map(|b|b.mass_kg).sum();
 let parent=result.integration.bodies.iter().find(|b|b.id==i.parent_id)
  .ok_or_else(||"N-body result is missing the parent body.".to_string())?;
 let mut final_orbital_elements=Vec::with_capacity(i.satellites.len());
 for satellite in &i.satellites {
  let body=result.integration.bodies.iter().find(|b|b.id==satellite.id)
   .ok_or_else(||format!("N-body result is missing satellite '{}'.",satellite.id))?;
  let r=[body.position_m[0]-parent.position_m[0],body.position_m[1]-parent.position_m[1],body.position_m[2]-parent.position_m[2]];
  let v=[body.velocity_m_per_second[0]-parent.velocity_m_per_second[0],body.velocity_m_per_second[1]-parent.velocity_m_per_second[1],body.velocity_m_per_second[2]-parent.velocity_m_per_second[2]];
  let rn=dot(r,r).sqrt();
  if !rn.is_finite()||rn<=0.0 {
   return Err(format!("Final osculating orbit for satellite '{}' has an invalid parent-relative radius.",satellite.id));
  }
  let h=[r[1]*v[2]-r[2]*v[1],r[2]*v[0]-r[0]*v[2],r[0]*v[1]-r[1]*v[0]];
  let vxh=[v[1]*h[2]-v[2]*h[1],v[2]*h[0]-v[0]*h[2],v[0]*h[1]-v[1]*h[0]];
  let mu=G*(i.parent_mass_kg+satellite.mass_kg);
  let evec=[vxh[0]/mu-r[0]/rn,vxh[1]/mu-r[1]/rn,vxh[2]/mu-r[2]/rn];
  let eccentricity=dot(evec,evec).sqrt();
  let specific_energy=0.5*dot(v,v)-mu/rn;
  if !eccentricity.is_finite()||!specific_energy.is_finite(){
   return Err(format!("Final osculating orbit for satellite '{}' is non-finite.",satellite.id));
  }
  let (semi_major_axis_m,orbit_classification)=if specific_energy < -1.0e-14*mu/rn {
   (Some(-mu/(2.0*specific_energy)),"bound")
  } else if specific_energy > 1.0e-14*mu/rn {
   (Some(-mu/(2.0*specific_energy)),"hyperbolic-escape")
  } else {(None,"near-parabolic")};
  final_orbital_elements.push(SatelliteFinalOrbitalElements{
   id:satellite.id.clone(),semi_major_axis_m,eccentricity,
   specific_orbital_energy_j_per_kg:specific_energy,orbit_classification:orbit_classification.into(),
  });
 }
 Ok(SatelliteSystemDynamicsResult{id:i.id.clone(),parent_id:i.parent_id.clone(),initial_satellite_count:i.satellites.len(),elapsed_time_seconds:result.integration.elapsed_time_seconds,requested_duration_seconds:i.duration_seconds,integration:result.integration,final_orbital_elements,first_collision:result.first_collision,halted_by_collision:result.halted_by_collision,initial_total_mass_kg:total_mass,final_total_mass_kg:final_mass,caveats:vec![
 "All satellites and the parent mutually interact through Newtonian gravity; no test-particle or independent-Kepler-orbit approximation is used after initialization.".into(),
 "Initial elements are osculating two-body elements about the parent, transformed to a barycentric Cartesian state before integration.".into(),
 "Physical contact halts at the earliest swept-sphere event. The collision is not merged or fragmented automatically; pass the event through the explicit material/impact closure and restart from the post-impact state.".into(),
 "This is a finite-duration direct N-body integration, not proof of billion-year stability. Accuracy depends on the chosen maximum step and the available substep budget.".into(),
 "Tidal dissipation, planetary oblateness, stellar perturbations and disk torques are not included in this isolated parent-satellite subsystem.".into()]})
}

#[derive(Clone,Debug,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteCollisionResolutionConfig {
    pub material_strength_pa: f64,
    pub fragment_bins: Option<usize>,
    pub maximum_collision_events: Option<usize>,
}
impl Default for SatelliteCollisionResolutionConfig {
    fn default()->Self{Self{material_strength_pa:1.0e7,fragment_bins:Some(8),maximum_collision_events:Some(128)}}
}

/// Convert explicit osculating satellite elements to a barycentric state, then
/// resolve every generated moonlet contact and continue the N-body evolution.
pub fn integrate_satellite_system_with_collision_resolution(
    i:&SatelliteSystemDynamicsInput,
    config:&SatelliteCollisionResolutionConfig,
)->Result<crate::satellite_embryo_collisions::SatelliteCollisionEvolutionResult,String>{
    if i.id.trim().is_empty()||i.parent_id.trim().is_empty(){return Err("System and parent IDs must not be empty.".into())}
    if i.satellites.is_empty(){return Err("Satellite system requires at least one satellite.".into())}
    positive(i.parent_mass_kg,"parentMassKg")?;positive(i.parent_radius_m,"parentRadiusM")?;
    positive(i.duration_seconds,"durationSeconds")?;positive(i.maximum_time_step_seconds,"maximumTimeStepSeconds")?;
    positive(config.material_strength_pa,"materialStrengthPa")?;
    let max_steps=i.maximum_steps.unwrap_or(500_000);
    if max_steps==0||max_steps>MAX_STEPS{return Err(format!("maximumSteps must be 1..={MAX_STEPS}"))}
    let mut ids=std::collections::HashSet::new();ids.insert(i.parent_id.as_str());
    let mut states=Vec::with_capacity(i.satellites.len());
    for(index,s)in i.satellites.iter().enumerate(){
        if s.id.trim().is_empty()||!ids.insert(s.id.as_str()){return Err("Satellite IDs must be non-empty and unique, including the parent.".into())}
        positive(s.mass_kg,&format!("satellites[{index}].massKg"))?;
        positive(s.physical_radius_m,&format!("satellites[{index}].physicalRadiusM"))?;
        positive(s.semi_major_axis_m,&format!("satellites[{index}].semiMajorAxisM"))?;
        for(v,n)in[(s.inclination_rad,"inclinationRad"),(s.longitude_ascending_node_rad,"longitudeAscendingNodeRad"),(s.argument_periapsis_rad,"argumentPeriapsisRad"),(s.mean_anomaly_rad,"meanAnomalyRad")]{finite(v,&format!("satellites[{index}].{n}"))?}
        if !s.eccentricity.is_finite()||!(0.0..1.0).contains(&s.eccentricity){return Err(format!("Satellite '{}' eccentricity must be in [0,1).",s.id))}
        if s.semi_major_axis_m*(1.0-s.eccentricity)<=i.parent_radius_m+s.physical_radius_m{return Err(format!("Satellite '{}' initial osculating periapsis intersects the parent.",s.id))}
        let mu=G*(i.parent_mass_kg+s.mass_kg);
        let anomaly=solve_eccentric_anomaly(s.mean_anomaly_rad,s.eccentricity);
        let(ca,sa)=(anomaly.cos(),anomaly.sin());let root=(1.0-s.eccentricity*s.eccentricity).sqrt();
        let denom=1.0-s.eccentricity*ca;
        let position=rotate_orbit([s.semi_major_axis_m*(ca-s.eccentricity),s.semi_major_axis_m*root*sa,0.0],s.longitude_ascending_node_rad,s.inclination_rad,s.argument_periapsis_rad);
        let velocity=rotate_orbit([-((mu/s.semi_major_axis_m).sqrt())*sa/denom,((mu/s.semi_major_axis_m).sqrt())*root*ca/denom,0.0],s.longitude_ascending_node_rad,s.inclination_rad,s.argument_periapsis_rad);
        states.push((s,position,velocity));
    }
    let mut weighted_position=[0.0;3];let mut weighted_velocity=[0.0;3];
    for(s,p,v)in &states{weighted_position=add(weighted_position,scale(*p,s.mass_kg));weighted_velocity=add(weighted_velocity,scale(*v,s.mass_kg));}
    let parent_position=scale(weighted_position,-1.0/i.parent_mass_kg);
    let parent_velocity=scale(weighted_velocity,-1.0/i.parent_mass_kg);
    let mut bodies=vec![CollisionBody{body:NBody{id:i.parent_id.clone(),mass_kg:i.parent_mass_kg,position_m:parent_position,velocity_m_per_second:parent_velocity},physical_radius_m:i.parent_radius_m}];
    for(s,p,v)in &states{bodies.push(CollisionBody{body:NBody{id:s.id.clone(),mass_kg:s.mass_kg,position_m:add(parent_position,*p),velocity_m_per_second:add(parent_velocity,*v)},physical_radius_m:s.physical_radius_m});}
    crate::satellite_embryo_collisions::evolve_satellite_embryo_collision_system(
        &crate::satellite_embryo_collisions::SatelliteCollisionEvolutionInput{
            parent_body_id:i.parent_id.clone(),bodies,duration_seconds:i.duration_seconds,
            maximum_time_step_seconds:i.maximum_time_step_seconds,maximum_steps:Some(max_steps),
            material_strength_pa:config.material_strength_pa,fragment_bins:config.fragment_bins,
            maximum_collision_events:config.maximum_collision_events,
        },
    )
}

#[cfg(test)]mod tests{
 use super::*;
 fn fixture()->SatelliteSystemDynamicsInput{SatelliteSystemDynamicsInput{id:"moon-system".into(),parent_id:"planet".into(),parent_mass_kg:1.0e26,parent_radius_m:7.0e7,satellites:vec![
 SatelliteOrbitInitialCondition{id:"moon-a".into(),mass_kg:1.0e20,physical_radius_m:1.0e6,semi_major_axis_m:2.0e8,eccentricity:0.01,inclination_rad:0.02,longitude_ascending_node_rad:0.3,argument_periapsis_rad:0.4,mean_anomaly_rad:0.7},
 SatelliteOrbitInitialCondition{id:"moon-b".into(),mass_kg:2.0e20,physical_radius_m:1.2e6,semi_major_axis_m:3.2e8,eccentricity:0.02,inclination_rad:0.04,longitude_ascending_node_rad:1.2,argument_periapsis_rad:0.8,mean_anomaly_rad:2.0}],duration_seconds:500.0,maximum_time_step_seconds:1.0,maximum_steps:Some(1000)}}
 #[test]fn integrates_mutual_satellite_gravity_in_barycentric_frame(){let r=integrate_satellite_system(&fixture()).unwrap();assert!(!r.halted_by_collision);assert_eq!(r.integration.bodies.len(),3);assert_eq!(r.integration.steps_completed,500);assert_eq!(r.final_orbital_elements.len(),2);assert!(r.final_orbital_elements.iter().all(|o|o.eccentricity.is_finite()&&o.semi_major_axis_m.is_some()));assert!(r.integration.relative_energy_error<1e-8);assert!(r.integration.bodies.iter().all(|b|b.position_m.iter().chain(b.velocity_m_per_second.iter()).all(|x|x.is_finite())));let initial=r.integration.initial_linear_momentum_kg_m_per_second;let final_p=r.integration.final_linear_momentum_kg_m_per_second;let drift=[final_p[0]-initial[0],final_p[1]-initial[1],final_p[2]-initial[2]];let momentum_scale=r.integration.bodies.iter().map(|b|b.mass_kg*(dot(b.velocity_m_per_second,b.velocity_m_per_second).sqrt())).sum::<f64>();assert!(dot(drift,drift).sqrt()/momentum_scale.max(1.0)<1e-10,"relative linear-momentum drift must remain bounded");}
 #[test]fn rejects_periapsis_inside_parent_and_invalid_orbit(){let mut i=fixture();i.satellites[0].semi_major_axis_m=1.0e8;i.satellites[0].eccentricity=0.4;assert!(integrate_satellite_system(&i).unwrap_err().contains("periapsis"));let mut i=fixture();i.satellites[0].eccentricity=1.0;assert!(integrate_satellite_system(&i).is_err())}
 #[test]fn accepts_more_than_127_satellites_without_a_fixed_count_cap(){let mut i=fixture();i.duration_seconds=1.0;i.maximum_time_step_seconds=1.0;i.maximum_steps=Some(10);i.satellites=(0..130).map(|index|SatelliteOrbitInitialCondition{id:format!("moon-{index}"),mass_kg:1.0e12,physical_radius_m:100.0,semi_major_axis_m:2.0e8+index as f64*1.0e7,eccentricity:0.0,inclination_rad:0.0,longitude_ascending_node_rad:0.0,argument_periapsis_rad:0.0,mean_anomaly_rad:0.0}).collect();let result=integrate_satellite_system(&i).unwrap();assert_eq!(result.initial_satellite_count,130);assert_eq!(result.final_orbital_elements.len(),130);}
 #[test]fn rejects_budget_exhaustion_instead_of_silently_coarsening(){let mut i=fixture();i.duration_seconds=10_000.0;i.maximum_steps=Some(10);assert!(integrate_satellite_system(&i).unwrap_err().contains("maximumSteps"))}
}
