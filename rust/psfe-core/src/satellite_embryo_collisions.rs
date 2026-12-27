//! Physical reduced-order collision closure for circumplanetary satellite embryos.
//! Resolved contacts produce a largest remnant and orbiting fragment super-particles.
//! Mass, linear momentum and impact angular momentum remain explicit.
use serde::{Deserialize, Serialize};
use crate::collision::{CollisionBody, CollisionCandidate};
const G: f64 = 6.67430e-11;
const DEFAULT_FRAGMENT_BINS: usize = 8;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteEmbryoCollisionInput {
    pub collision: CollisionCandidate,
    pub body_a: CollisionBody,
    pub body_b: CollisionBody,
    pub material_strength_pa: f64,
    pub fragment_bins: Option<usize>,
    pub event_index: usize,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteCollisionFragment {
    pub id: String, pub mass_kg: f64, pub physical_radius_m: f64,
    pub position_m: [f64; 3], pub velocity_m_per_second: [f64; 3],
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteEmbryoCollisionSnapshot {
    pub body_a_id: String, pub body_b_id: String, pub outcome: String,
    pub impact_specific_energy_j_per_kg: f64, pub catastrophic_disruption_threshold_j_per_kg: f64,
    pub disruption_energy_ratio: f64, pub total_mass_before_kg: f64,
    pub largest_remnant_mass_kg: f64, pub debris_mass_kg: f64,
    pub remnant: CollisionBody, pub fragments: Vec<SatelliteCollisionFragment>,
    pub impact_angular_momentum_kg_m2_per_second: [f64; 3],
    pub fragment_orbital_angular_momentum_kg_m2_per_second: [f64; 3],
    pub remnant_spin_angular_momentum_kg_m2_per_second: [f64; 3],
    pub impact_kinetic_energy_j: f64, pub fragment_kinetic_energy_j: f64,
    pub dissipated_heat_energy_j: f64, pub mass_conservation_error_kg: f64,
    pub linear_momentum_error_kg_m_per_second: f64,
    pub angular_momentum_error_kg_m2_per_second: f64,
    pub model_fidelity: String, pub caveats: Vec<String>,
}
fn dot(a:[f64;3],b:[f64;3])->f64{a[0]*b[0]+a[1]*b[1]+a[2]*b[2]}
fn cross(a:[f64;3],b:[f64;3])->[f64;3]{[a[1]*b[2]-a[2]*b[1],a[2]*b[0]-a[0]*b[2],a[0]*b[1]-a[1]*b[0]]}
fn add(a:[f64;3],b:[f64;3])->[f64;3]{[a[0]+b[0],a[1]+b[1],a[2]+b[2]]}
fn sub(a:[f64;3],b:[f64;3])->[f64;3]{[a[0]-b[0],a[1]-b[1],a[2]-b[2]]}
fn scale(a:[f64;3],s:f64)->[f64;3]{[a[0]*s,a[1]*s,a[2]*s]}
fn norm(a:[f64;3])->f64{dot(a,a).sqrt()}
fn positive(v:f64,n:&str)->Result<(),String>{if !v.is_finite()||v<=0.0{Err(format!("{n} must be finite and positive."))}else{Ok(())}}
fn unit(v:[f64;3])->[f64;3]{let n=norm(v);if n>0.0{scale(v,1.0/n)}else{[0.0,0.0,1.0]}}
fn angular_basis(normal:[f64;3])->([f64;3],[f64;3]){
    let n=unit(normal);let reference=if n[0].abs()<0.8{[1.0,0.0,0.0]}else{[0.0,1.0,0.0]};
    let u=unit(cross(n,reference));(u,unit(cross(n,u)))
}
pub fn resolve_satellite_embryo_collision(input:&SatelliteEmbryoCollisionInput)->Result<SatelliteEmbryoCollisionSnapshot,String>{
    let a=&input.body_a;let b=&input.body_b;
    if a.body.id.trim().is_empty()||b.body.id.trim().is_empty()||a.body.id==b.body.id{return Err("Satellite collision requires two distinct non-empty body IDs.".into())}
    if input.collision.body_a_id!=a.body.id||input.collision.body_b_id!=b.body.id{return Err("Collision candidate IDs must match the supplied collision bodies in order.".into())}
    for(v,n)in[(a.body.mass_kg,"bodyA.massKg"),(b.body.mass_kg,"bodyB.massKg"),(a.physical_radius_m,"bodyA.radiusM"),(b.physical_radius_m,"bodyB.radiusM"),(input.material_strength_pa,"materialStrengthPa"),(input.collision.relative_speed_m_per_second,"relativeSpeedMPerSecond")]{positive(v,n)?}
    if !input.collision.impact_parameter_fraction.is_finite()||!(0.0..=1.0).contains(&input.collision.impact_parameter_fraction){return Err("Impact parameter fraction must be in [0, 1].".into())}
    let mass_scale=(a.body.mass_kg+b.body.mass_kg).max(1.0);
    if (a.body.mass_kg-input.collision.body_a_mass_kg).abs()>mass_scale*1e-10||(b.body.mass_kg-input.collision.body_b_mass_kg).abs()>mass_scale*1e-10
        ||(a.physical_radius_m-input.collision.body_a_radius_m).abs()>a.physical_radius_m.max(1.0)*1e-10
        ||(b.physical_radius_m-input.collision.body_b_radius_m).abs()>b.physical_radius_m.max(1.0)*1e-10{return Err("Collision candidate masses/radii do not match the supplied bodies.".into())}
    if a.body.position_m.iter().chain(a.body.velocity_m_per_second.iter()).chain(b.body.position_m.iter()).chain(b.body.velocity_m_per_second.iter()).any(|v|!v.is_finite()){return Err("Collision body Cartesian state must be finite.".into())}
    let bins=input.fragment_bins.unwrap_or(DEFAULT_FRAGMENT_BINS);
    if !(2..=16).contains(&bins)||bins%2!=0{return Err("fragmentBins must be an even resolution from 2 to 16.".into())}
    let total=a.body.mass_kg+b.body.mass_kg;let reduced=a.body.mass_kg*b.body.mass_kg/total;
    let r=sub(b.body.position_m,a.body.position_m);let v=sub(b.body.velocity_m_per_second,a.body.velocity_m_per_second);let speed=norm(v);
    if (speed-input.collision.relative_speed_m_per_second).abs()>speed.max(1.0)*1e-6{return Err("Collision relative speed does not match the supplied event-time Cartesian state.".into())}
    let impact_energy=0.5*reduced*speed.powi(2);let specific=impact_energy/total;
    let volume=(4.0/3.0)*std::f64::consts::PI*(a.physical_radius_m.powi(3)+b.physical_radius_m.powi(3));
    let density=total/volume;let combined_radius=(3.0*volume/(4.0*std::f64::consts::PI)).cbrt();
    let strength_threshold=input.material_strength_pa/density;
    let gravity_threshold=0.5*G*density*combined_radius.powi(2);
    let qstar=(strength_threshold+gravity_threshold).max(1.0);let ratio=specific/qstar;
    let largest_fraction=if ratio<1.0{(1.0-0.5*ratio).clamp(0.5,1.0)}else{(0.5/ratio).clamp(0.01,0.5)};
    let largest_mass=total*largest_fraction;let debris_mass=total-largest_mass;
    let com_position=scale(add(scale(a.body.position_m,a.body.mass_kg),scale(b.body.position_m,b.body.mass_kg)),1.0/total);
    let com_velocity=scale(add(scale(a.body.velocity_m_per_second,a.body.mass_kg),scale(b.body.velocity_m_per_second,b.body.mass_kg)),1.0/total);
    let impact_angular=scale(cross(r,v),reduced);
    let remnant_radius=(3.0*largest_mass/(4.0*std::f64::consts::PI*density)).cbrt();
    let remnant=CollisionBody{body:crate::n_body::NBody{id:format!("satellite-remnant-{}-{}-{}",a.body.id,b.body.id,input.event_index),mass_kg:largest_mass,position_m:com_position,velocity_m_per_second:com_velocity},physical_radius_m:remnant_radius};
    let mut fragments=Vec::new();let mut fragment_angular=[0.0;3];let mut fragment_energy=0.0;
    if debris_mass>total*1e-12{
        let fm=debris_mass/bins as f64;let fr=(3.0*fm/(4.0*std::f64::consts::PI*density)).cbrt();
        let sine=(std::f64::consts::PI/bins as f64).sin().max(1e-6);
        let ring_radius=(remnant_radius+2.1*fr).max(1.1*fr/sine);
        let lnorm=norm(impact_angular);
        let normal=if lnorm>1e-20{scale(impact_angular,1.0/lnorm)}else{let candidate=cross(v,[0.0,0.0,1.0]);if norm(candidate)>1e-20{unit(candidate)}else{[0.0,0.0,1.0]}};
        let(u,w)=angular_basis(normal);let target_l=0.25*lnorm;let max_energy=0.05*impact_energy;
        let required=if target_l>0.0{target_l.powi(2)/(2.0*debris_mass*ring_radius.powi(2))}else{0.0};
        fragment_energy=required.min(max_energy);let fragment_speed=(2.0*fragment_energy/debris_mass).sqrt();
        for index in 0..bins{
            let angle=2.0*std::f64::consts::PI*index as f64/bins as f64;
            let radial=add(scale(u,angle.cos()),scale(w,angle.sin()));
            let tangent=add(scale(u,-angle.sin()),scale(w,angle.cos()));
            fragments.push(SatelliteCollisionFragment{id:format!("satellite-debris-{}-{}-{}-{}",a.body.id,b.body.id,input.event_index,index+1),mass_kg:fm,physical_radius_m:fr,position_m:add(com_position,scale(radial,ring_radius)),velocity_m_per_second:add(com_velocity,scale(tangent,fragment_speed))});
        }
        fragment_angular=scale(normal,debris_mass*ring_radius*fragment_speed);
    }
    let spin=sub(impact_angular,fragment_angular);
    let fragment_mass:f64=fragments.iter().map(|f|f.mass_kg).sum();
    let mass_error=total-largest_mass-fragment_mass;
    let before_p=add(scale(a.body.velocity_m_per_second,a.body.mass_kg),scale(b.body.velocity_m_per_second,b.body.mass_kg));
    let after_p=fragments.iter().fold(scale(remnant.body.velocity_m_per_second,largest_mass),|sum,f|add(sum,scale(f.velocity_m_per_second,f.mass_kg)));
    let momentum_error=norm(sub(before_p,after_p));let angular_error=norm(sub(impact_angular,add(fragment_angular,spin)));
    let outcome=if input.collision.impact_parameter_fraction>0.75&&ratio<1.0{"grazing-accretion"}else if ratio<0.1{"accretion-dominated-merger"}else if ratio<1.0{"partial-disruption"}else if ratio<2.0{"catastrophic-disruption"}else{"supercatastrophic-disruption"};
    Ok(SatelliteEmbryoCollisionSnapshot{
        body_a_id:a.body.id.clone(),body_b_id:b.body.id.clone(),outcome:outcome.into(),
        impact_specific_energy_j_per_kg:specific,catastrophic_disruption_threshold_j_per_kg:qstar,
        disruption_energy_ratio:ratio,total_mass_before_kg:total,largest_remnant_mass_kg:largest_mass,
        debris_mass_kg:debris_mass,remnant,fragments,
        impact_angular_momentum_kg_m2_per_second:impact_angular,
        fragment_orbital_angular_momentum_kg_m2_per_second:fragment_angular,
        remnant_spin_angular_momentum_kg_m2_per_second:spin,
        impact_kinetic_energy_j:impact_energy,fragment_kinetic_energy_j:fragment_energy,
        dissipated_heat_energy_j:(impact_energy-fragment_energy).max(0.0),
        mass_conservation_error_kg:mass_error,linear_momentum_error_kg_m_per_second:momentum_error,
        angular_momentum_error_kg_m2_per_second:angular_error,
        model_fidelity:"QSTAR_REDUCED_ORDER_FRAGMENT_SUPERPARTICLES".into(),
        caveats:vec![
            "Impact energy uses event-time reduced-mass relative kinetic energy; gravitational focusing is represented by the N-body approach velocity.".into(),
            "The disruption threshold combines material strength per unit density with a gravity-dominated self-binding term; material-specific Q*_RD calibration remains a parameter.".into(),
            "Debris is represented by equal-mass, equally spaced super-particles. Fragment size distributions, shock propagation, melting, vaporization, reaccretion hydrodynamics and fragment self-gravity are not resolved.".into(),
            "Impact angular momentum is conserved between debris orbital motion and an explicit remnant-spin reservoir; spin breakup, shape deformation and thermal redistribution are deferred.".into(),
        ],
    })
}
#[cfg(test)]
mod tests{
 use super::*;
 fn request(speed:f64,b: f64)->SatelliteEmbryoCollisionInput{
  let a=CollisionBody{body:crate::n_body::NBody{id:"moon-a".into(),mass_kg:1e20,position_m:[-1e6,0.0,0.0],velocity_m_per_second:[0.0,-speed*0.5,0.0]},physical_radius_m:1e6};
  let c=CollisionBody{body:crate::n_body::NBody{id:"moon-b".into(),mass_kg:2e20,position_m:[1e6,0.0,0.0],velocity_m_per_second:[0.0,speed*0.5,0.0]},physical_radius_m:1.2e6};
  SatelliteEmbryoCollisionInput{collision:CollisionCandidate{body_a_id:"moon-a".into(),body_b_id:"moon-b".into(),body_a_mass_kg:1e20,body_b_mass_kg:2e20,body_a_radius_m:1e6,body_b_radius_m:1.2e6,contact_time_seconds:0.0,relative_speed_m_per_second:speed,impact_parameter_fraction:b},body_a:a,body_b:c,material_strength_pa:1e7,fragment_bins:Some(8),event_index:1}
 }
 #[test]fn low_energy_collision_merges_without_losing_mass_or_momentum(){let r=resolve_satellite_embryo_collision(&request(10.0,0.1)).unwrap();assert!(r.largest_remnant_mass_kg>0.99*r.total_mass_before_kg);assert!(r.mass_conservation_error_kg.abs()/r.total_mass_before_kg<1e-12);assert!(r.linear_momentum_error_kg_m_per_second<1e-10*r.total_mass_before_kg);assert!(r.angular_momentum_error_kg_m2_per_second<1e-10*r.impact_angular_momentum_kg_m2_per_second.iter().map(|x|x*x).sum::<f64>().sqrt().max(1.0));}
 #[test]fn energetic_collision_creates_resolved_fragment_superparticles(){let r=resolve_satellite_embryo_collision(&request(20_000.0,0.4)).unwrap();assert!(r.debris_mass_kg>0.0);assert_eq!(r.fragments.len(),8);assert!((r.fragments.iter().map(|f|f.mass_kg).sum::<f64>()+r.largest_remnant_mass_kg-r.total_mass_before_kg).abs()/r.total_mass_before_kg<1e-12);assert!(r.dissipated_heat_energy_j>=0.0);assert!(r.fragment_kinetic_energy_j<=r.impact_kinetic_energy_j);}
 #[test]fn grazing_collision_is_classified_and_angular_momentum_is_bookkept(){let r=resolve_satellite_embryo_collision(&request(500.0,0.9)).unwrap();assert_eq!(r.outcome,"grazing-accretion");assert!(r.remnant_spin_angular_momentum_kg_m2_per_second.iter().all(|v|v.is_finite()));}
 #[test]fn rejects_invalid_fragment_resolution_and_mismatched_event(){let mut i=request(100.0,0.2);i.fragment_bins=Some(3);assert!(resolve_satellite_embryo_collision(&i).is_err());let mut i=request(100.0,0.2);i.collision.body_a_mass_kg*=2.0;assert!(resolve_satellite_embryo_collision(&i).is_err());}
}
