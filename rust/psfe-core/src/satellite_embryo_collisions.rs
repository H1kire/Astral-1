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
    pub remnant: CollisionBody, pub secondary_remnant: Option<CollisionBody>, pub fragments: Vec<SatelliteCollisionFragment>,
    pub impact_angular_momentum_kg_m2_per_second: [f64; 3],
    pub post_impact_orbital_angular_momentum_kg_m2_per_second: [f64; 3],
    pub remnant_spin_angular_momentum_kg_m2_per_second: [f64; 3],
    pub impact_kinetic_energy_j: f64, pub fragment_kinetic_energy_j: f64, pub remaining_orbital_kinetic_energy_j: f64,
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
    // Grazing, sub-catastrophic encounters are treated as hit-and-run rather than
    // forcing a merger. A restitutional normal impulse preserves tangential motion.
    if input.collision.impact_parameter_fraction > 0.75 && ratio < 1.0 {
        let mut normal=unit(r);
        if dot(v,normal)>0.0 { normal=scale(normal,-1.0); }
        let normal_speed=dot(v,normal).min(0.0);
        let restitution=0.35;
        let outgoing_relative_velocity=sub(v,scale(normal,(1.0+restitution)*normal_speed));
        let velocity_a=sub(com_velocity,scale(outgoing_relative_velocity,b.body.mass_kg/total));
        let velocity_b=add(com_velocity,scale(outgoing_relative_velocity,a.body.mass_kg/total));
        let body_a_after=CollisionBody{body:crate::n_body::NBody{id:a.body.id.clone(),mass_kg:a.body.mass_kg,
            position_m:a.body.position_m,velocity_m_per_second:velocity_a},physical_radius_m:a.physical_radius_m};
        let body_b_after=CollisionBody{body:crate::n_body::NBody{id:b.body.id.clone(),mass_kg:b.body.mass_kg,
            position_m:b.body.position_m,velocity_m_per_second:velocity_b},physical_radius_m:b.physical_radius_m};
        let (remnant,secondary_remnant)=if a.body.mass_kg>=b.body.mass_kg{(body_a_after,body_b_after)}else{(body_b_after,body_a_after)};
        let post_impact_angular=scale(cross(r,outgoing_relative_velocity),reduced);
        let spin=sub(impact_angular,post_impact_angular);
        let remaining_energy=0.5*reduced*dot(outgoing_relative_velocity,outgoing_relative_velocity);
        let before_p=add(scale(a.body.velocity_m_per_second,a.body.mass_kg),scale(b.body.velocity_m_per_second,b.body.mass_kg));
        let after_p=add(scale(velocity_a,a.body.mass_kg),scale(velocity_b,b.body.mass_kg));
        return Ok(SatelliteEmbryoCollisionSnapshot{
            body_a_id:a.body.id.clone(),body_b_id:b.body.id.clone(),outcome:"hit-and-run".into(),
            impact_specific_energy_j_per_kg:specific,catastrophic_disruption_threshold_j_per_kg:qstar,
            disruption_energy_ratio:ratio,total_mass_before_kg:total,largest_remnant_mass_kg:a.body.mass_kg.max(b.body.mass_kg),
            debris_mass_kg:0.0,remnant,secondary_remnant:Some(secondary_remnant),fragments:vec![],
            impact_angular_momentum_kg_m2_per_second:impact_angular,
            post_impact_orbital_angular_momentum_kg_m2_per_second:post_impact_angular,
            remnant_spin_angular_momentum_kg_m2_per_second:spin,
            impact_kinetic_energy_j:impact_energy,fragment_kinetic_energy_j:0.0,
            remaining_orbital_kinetic_energy_j:remaining_energy,
            dissipated_heat_energy_j:(impact_energy-remaining_energy).max(0.0),
            mass_conservation_error_kg:total-a.body.mass_kg-b.body.mass_kg,
            linear_momentum_error_kg_m_per_second:norm(sub(before_p,after_p)),
            angular_momentum_error_kg_m2_per_second:norm(sub(impact_angular,add(post_impact_angular,spin))),
            model_fidelity:"GRAZING_HIT_AND_RUN_RESTITUTIONAL_CLOSURE".into(),
            caveats:vec![
                "Grazing sub-catastrophic impacts preserve both remnants and apply a calibrated normal coefficient of restitution of 0.35; tangential relative velocity is retained.".into(),
                "This is a reduced-order hit-and-run closure, not resolved shock hydrodynamics, shape deformation or material-specific equations of state.".into(),
            ],
        });
    }
    let remnant_radius=(3.0*largest_mass/(4.0*std::f64::consts::PI*density)).cbrt();
    let remnant=CollisionBody{body:crate::n_body::NBody{id:format!("satellite-remnant-{}-{}-{}",a.body.id,b.body.id,input.event_index),mass_kg:largest_mass,position_m:com_position,velocity_m_per_second:com_velocity},physical_radius_m:remnant_radius};
    let mut fragments=Vec::new();let mut fragment_angular=[0.0;3];let mut fragment_energy=0.0;
    if debris_mass>total*1e-12{
        let pair_weights:Vec<f64>=(0..bins/2).map(|index|1.0/(index as f64+1.0).powf(1.8)).collect();
        let total_weight=2.0*pair_weights.iter().sum::<f64>();
        let fragment_masses:Vec<f64>=(0..bins).map(|index|debris_mass*pair_weights[index%(bins/2)]/total_weight).collect();
        let fragment_radii:Vec<f64>=fragment_masses.iter().map(|mass|(3.0*mass/(4.0*std::f64::consts::PI*density)).cbrt()).collect();
        let max_fragment_radius=fragment_radii.iter().copied().fold(0.0_f64,f64::max);
        let sine=(std::f64::consts::PI/bins as f64).sin().max(1e-6);
        let ring_radius=(remnant_radius+2.1*max_fragment_radius).max(1.1*max_fragment_radius/sine);
        let lnorm=norm(impact_angular);
        let normal=if lnorm>1e-20{scale(impact_angular,1.0/lnorm)}else{let candidate=cross(v,[0.0,0.0,1.0]);if norm(candidate)>1e-20{unit(candidate)}else{[0.0,0.0,1.0]}};
        let(u,w)=angular_basis(normal);let target_l=0.25*lnorm;let max_energy=0.05*impact_energy;
        let required=if target_l>0.0{target_l.powi(2)/(2.0*debris_mass*ring_radius.powi(2))}else{0.0};
        fragment_energy=required.min(max_energy);let fragment_speed=(2.0*fragment_energy/debris_mass).sqrt();
        for index in 0..bins{
            let angle=2.0*std::f64::consts::PI*index as f64/bins as f64;
            let radial=add(scale(u,angle.cos()),scale(w,angle.sin()));
            let tangent=add(scale(u,-angle.sin()),scale(w,angle.cos()));
            let fragment_mass=fragment_masses[index];let fragment_radius=fragment_radii[index];
            fragments.push(SatelliteCollisionFragment{id:format!("satellite-debris-{}-{}-{}-{}",a.body.id,b.body.id,input.event_index,index+1),mass_kg:fragment_mass,physical_radius_m:fragment_radius,position_m:add(com_position,scale(radial,ring_radius)),velocity_m_per_second:add(com_velocity,scale(tangent,fragment_speed))});
        }
        fragment_angular=scale(normal,debris_mass*ring_radius*fragment_speed);
    }
    let spin=sub(impact_angular,fragment_angular);
    let fragment_mass:f64=fragments.iter().map(|f|f.mass_kg).sum();
    let mass_error=total-largest_mass-fragment_mass;
    let before_p=add(scale(a.body.velocity_m_per_second,a.body.mass_kg),scale(b.body.velocity_m_per_second,b.body.mass_kg));
    let after_p=fragments.iter().fold(scale(remnant.body.velocity_m_per_second,largest_mass),|sum,f|add(sum,scale(f.velocity_m_per_second,f.mass_kg)));
    let momentum_error=norm(sub(before_p,after_p));let angular_error=norm(sub(impact_angular,add(fragment_angular,spin)));
    let outcome=if ratio<0.1{"accretion-dominated-merger"}else if ratio<1.0{"partial-disruption"}else if ratio<2.0{"catastrophic-disruption"}else{"supercatastrophic-disruption"};
    Ok(SatelliteEmbryoCollisionSnapshot{
        body_a_id:a.body.id.clone(),body_b_id:b.body.id.clone(),outcome:outcome.into(),
        impact_specific_energy_j_per_kg:specific,catastrophic_disruption_threshold_j_per_kg:qstar,
        disruption_energy_ratio:ratio,total_mass_before_kg:total,largest_remnant_mass_kg:largest_mass,
        debris_mass_kg:debris_mass,remnant,secondary_remnant:None,fragments,
        impact_angular_momentum_kg_m2_per_second:impact_angular,
        post_impact_orbital_angular_momentum_kg_m2_per_second:fragment_angular,
        remnant_spin_angular_momentum_kg_m2_per_second:spin,
        impact_kinetic_energy_j:impact_energy,fragment_kinetic_energy_j:fragment_energy,
        remaining_orbital_kinetic_energy_j:fragment_energy,
        dissipated_heat_energy_j:(impact_energy-fragment_energy).max(0.0),
        mass_conservation_error_kg:mass_error,linear_momentum_error_kg_m_per_second:momentum_error,
        angular_momentum_error_kg_m2_per_second:angular_error,
        model_fidelity:"QSTAR_REDUCED_ORDER_FRAGMENT_SUPERPARTICLES".into(),
        caveats:vec![
            "Impact energy uses event-time reduced-mass relative kinetic energy; gravitational focusing is represented by the N-body approach velocity.".into(),
            "The disruption threshold combines material strength per unit density with a gravity-dominated self-binding term; material-specific Q*_RD calibration remains a parameter.".into(),
            "Debris is represented by pair-symmetric, power-law-like mass super-particles on an equally spaced ring. A calibrated collisional-cascade size distribution, shock propagation, melting, vaporization, reaccretion hydrodynamics and fragment self-gravity are not resolved.".into(),
            "Impact angular momentum is conserved between debris orbital motion and an explicit remnant-spin reservoir; spin breakup, shape deformation and thermal redistribution are deferred.".into(),
        ],
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteCollisionEvolutionInput {
    pub parent_body_id: String,
    pub bodies: Vec<CollisionBody>,
    pub duration_seconds: f64,
    pub maximum_time_step_seconds: f64,
    pub maximum_steps: Option<u64>,
    pub material_strength_pa: f64,
    pub fragment_bins: Option<usize>,
    pub maximum_collision_events: Option<usize>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteCollisionEvolutionResult {
    pub parent_body_id: String,
    pub status: String,
    pub requested_duration_seconds: f64,
    pub elapsed_time_seconds: f64,
    pub initial_satellite_count: usize,
    pub final_resolved_body_count: usize,
    pub resolved_collision_count: usize,
    pub collision_history: Vec<SatelliteEmbryoCollisionSnapshot>,
    pub final_bodies: Vec<CollisionBody>,
    pub unresolved_collision: Option<CollisionCandidate>,
    pub initial_total_mass_kg: f64,
    pub final_total_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub cumulative_fragment_mass_generated_kg: f64,
    pub total_dissipated_heat_energy_j: f64,
    pub steps_consumed: u64,
    pub caveats: Vec<String>,
}

/// Generate satellite-satellite encounters with mutual N-body dynamics, resolve
/// each contact, and continue from the conservative remnant/fragment state.
pub fn evolve_satellite_embryo_collision_system(
    input: &SatelliteCollisionEvolutionInput,
) -> Result<SatelliteCollisionEvolutionResult, String> {
    use crate::n_body::CollisionAwareNBodyInput;
    use std::collections::{BTreeMap, BTreeSet};
    const MAX_STEPS: u64 = 2_000_000;
    if input.parent_body_id.trim().is_empty() { return Err("parentBodyId must not be empty.".into()); }
    if input.bodies.len() < 2 { return Err("Collision evolution requires at least two initial bodies.".into()); }
    positive(input.duration_seconds, "durationSeconds")?;
    positive(input.maximum_time_step_seconds, "maximumTimeStepSeconds")?;
    positive(input.material_strength_pa, "materialStrengthPa")?;
    let maximum_steps = input.maximum_steps.unwrap_or(500_000);
    if maximum_steps == 0 || maximum_steps > MAX_STEPS { return Err(format!("maximumSteps must be 1..={MAX_STEPS}.")); }
    let maximum_events = input.maximum_collision_events.unwrap_or(128);
    if maximum_events == 0 || maximum_events > 1_024 { return Err("maximumCollisionEvents must be in 1..=1024.".into()); }
    let fragment_bins = input.fragment_bins.unwrap_or(DEFAULT_FRAGMENT_BINS);
    if !(2..=16).contains(&fragment_bins) || fragment_bins % 2 != 0 { return Err("fragmentBins must be an even resolution from 2 to 16.".into()); }

    let mut ids = BTreeSet::new();
    let mut initial_mass = 0.0;
    for body in &input.bodies {
        if body.body.id.trim().is_empty() || !ids.insert(body.body.id.clone()) { return Err("Collision evolution body IDs must be non-empty and unique.".into()); }
        positive(body.body.mass_kg, "body.massKg")?;
        positive(body.physical_radius_m, "body.physicalRadiusM")?;
        if body.body.position_m.iter().chain(body.body.velocity_m_per_second.iter()).any(|v| !v.is_finite()) {
            return Err("Collision evolution Cartesian states must be finite.".into());
        }
        initial_mass += body.body.mass_kg;
    }
    if !ids.contains(&input.parent_body_id) { return Err("parentBodyId must identify one initial body.".into()); }
    let requested_steps = (input.duration_seconds / input.maximum_time_step_seconds).ceil().max(1.0);
    if !requested_steps.is_finite() || requested_steps > maximum_steps as f64 {
        return Err(format!("Collision evolution requires {requested_steps} steps, exceeding maximumSteps={maximum_steps}."));
    }
    let nominal_dt = input.duration_seconds / requested_steps;
    let mut current = input.bodies.clone();
    let initial_satellite_count = current.len() - 1;
    let mut history = Vec::new();
    let mut unresolved_collision = None;
    let mut elapsed = 0.0;
    let mut steps_consumed = 0_u64;
    let tolerance = input.duration_seconds.max(1.0) * 1.0e-12;

    while elapsed < input.duration_seconds - tolerance {
        let remaining = input.duration_seconds - elapsed;
        let full_steps = (remaining / nominal_dt).floor() as u64;
        let call_dt = if full_steps > 0 { nominal_dt } else { remaining };
        let requested_call_steps = if full_steps > 0 { full_steps } else { 1 };
        let remaining_budget = maximum_steps.saturating_sub(steps_consumed);
        if remaining_budget == 0 { return Err("Satellite collision evolution exhausted maximumSteps before completion.".into()); }
        let call_steps = requested_call_steps.min(remaining_budget);
        let radii: BTreeMap<String,f64> = current.iter().map(|body|(body.body.id.clone(),body.physical_radius_m)).collect();
        let integrated = crate::n_body::integrate_n_body_with_collision_detection(
            &CollisionAwareNBodyInput { bodies: current.clone(), time_step_seconds: call_dt, steps: call_steps },
        )?;
        current = integrated.integration.bodies.into_iter().map(|body| {
            let radius = radii.get(&body.id).copied().ok_or_else(||format!("N-body continuation returned unknown body '{}'.",body.id))?;
            Ok(CollisionBody { body, physical_radius_m: radius })
        }).collect::<Result<Vec<_>,String>>()?;
        if integrated.halted_by_collision {
            steps_consumed = steps_consumed.saturating_add(integrated.integration.steps_completed).saturating_add(1);
            elapsed += integrated.integration.elapsed_time_seconds;
            let event = integrated.first_collision.ok_or("N-body solver halted without a collision event.")?;
            if event.body_a_id == input.parent_body_id || event.body_b_id == input.parent_body_id {
                unresolved_collision = Some(event);
                break;
            }
            if history.len() >= maximum_events { return Err(format!("Collision evolution exceeded maximumCollisionEvents={maximum_events}.")); }
            let body_a = current.iter().find(|body|body.body.id==event.body_a_id).cloned().ok_or("Colliding body A disappeared.")?;
            let body_b = current.iter().find(|body|body.body.id==event.body_b_id).cloned().ok_or("Colliding body B disappeared.")?;
            let impact = resolve_satellite_embryo_collision(&SatelliteEmbryoCollisionInput {
                collision:event, body_a, body_b, material_strength_pa:input.material_strength_pa,
                fragment_bins:Some(fragment_bins), event_index:history.len()+1,
            })?;
            current.retain(|body|body.body.id!=impact.body_a_id&&body.body.id!=impact.body_b_id);
            current.push(impact.remnant.clone());
            if let Some(secondary) = &impact.secondary_remnant { current.push(secondary.clone()); }
            for fragment in &impact.fragments {
                current.push(CollisionBody {
                    body:crate::n_body::NBody{id:fragment.id.clone(),mass_kg:fragment.mass_kg,
                        position_m:fragment.position_m,velocity_m_per_second:fragment.velocity_m_per_second},
                    physical_radius_m:fragment.physical_radius_m,
                });
            }
            history.push(impact);
        } else {
            steps_consumed=steps_consumed.saturating_add(integrated.integration.steps_completed);
            elapsed+=integrated.integration.elapsed_time_seconds;
        }
    }
    current.sort_by(|a,b|a.body.id.cmp(&b.body.id));
    let final_mass:f64=current.iter().map(|body|body.body.mass_kg).sum();
    let total_fragment_mass:f64=history.iter().map(|impact|impact.debris_mass_kg).sum();
    let total_heat:f64=history.iter().map(|impact|impact.dissipated_heat_energy_j).sum();
    let status=if unresolved_collision.is_some(){"halted-parent-impact"}else if history.is_empty(){"completed-no-collisions"}else{"completed-with-resolved-collisions"};
    Ok(SatelliteCollisionEvolutionResult{
        parent_body_id:input.parent_body_id.clone(),status:status.into(),
        requested_duration_seconds:input.duration_seconds,elapsed_time_seconds:elapsed,
        initial_satellite_count,final_resolved_body_count:current.len().saturating_sub(1),
        resolved_collision_count:history.len(),collision_history:history,final_bodies:current,
        unresolved_collision,initial_total_mass_kg:initial_mass,final_total_mass_kg:final_mass,
        mass_conservation_error_kg:initial_mass-final_mass,cumulative_fragment_mass_generated_kg:total_fragment_mass,
        total_dissipated_heat_energy_j:total_heat,steps_consumed,
        caveats:vec![
            "Satellite-satellite encounters are generated by mutual Newtonian N-body integration; each first contact is resolved before continuation.".into(),
            "Impact outcomes use the strength-plus-gravity Q*_RD closure and fragment super-particles; this is not SPH or shock-resolved hydrodynamics.".into(),
            "Fragment bins are numerical super-particles, not a maximum number of physical moons. No satellite-formation count ceiling is introduced.".into(),
            "Parent impacts stop for the planetary-impact pathway. Body-count or event-budget exhaustion returns an error rather than silently dropping debris.".into(),
        ],
    })
}

#[cfg(test)]
mod evolution_tests {
    use super::*;
    fn input(separated:bool)->SatelliteCollisionEvolutionInput {
        let parent=CollisionBody{body:crate::n_body::NBody{id:"parent".into(),mass_kg:1e5,position_m:[0.0,0.0,0.0],velocity_m_per_second:[0.0,0.0,0.0]},physical_radius_m:1.0};
        let a=CollisionBody{body:crate::n_body::NBody{id:"moon-a".into(),mass_kg:1e9,position_m:[-1e6,1e5,0.0],velocity_m_per_second:[100.0,0.0,0.0]},physical_radius_m:100.0};
        let b=CollisionBody{body:crate::n_body::NBody{id:"moon-b".into(),mass_kg:1e9,position_m:[1e6,if separated{-1e5}else{1e5},0.0],velocity_m_per_second:[-100.0,0.0,0.0]},physical_radius_m:100.0};
        SatelliteCollisionEvolutionInput{parent_body_id:"parent".into(),bodies:vec![parent,a,b],
            duration_seconds:if separated{1_000.0}else{10_000.0},maximum_time_step_seconds:100.0,
            maximum_steps:Some(200),material_strength_pa:1.0,fragment_bins:Some(8),maximum_collision_events:Some(8)}
    }
    #[test]
    fn satellite_collision_evolution_accepts_more_than_128_initial_bodies() {
        let parent=CollisionBody{body:crate::n_body::NBody{id:"parent".into(),mass_kg:1.0e26,position_m:[0.0,0.0,0.0],velocity_m_per_second:[0.0,0.0,0.0]},physical_radius_m:1.0e7};
        let mut bodies=vec![parent];
        for index in 0..130 {
            bodies.push(CollisionBody{body:crate::n_body::NBody{
                id:format!("moon-{index}"),mass_kg:1.0e12,
                position_m:[(index as f64+3.0)*1.0e7,0.0,0.0],
                velocity_m_per_second:[0.0,0.0,0.0]
            },physical_radius_m:100.0});
        }
        let request=SatelliteCollisionEvolutionInput{
            parent_body_id:"parent".into(),bodies,duration_seconds:1.0,
            maximum_time_step_seconds:1.0,maximum_steps:Some(10),
            material_strength_pa:1.0e7,fragment_bins:Some(8),maximum_collision_events:Some(8)
        };
        let result=evolve_satellite_embryo_collision_system(&request).unwrap();
        assert_eq!(result.initial_satellite_count,130);
        assert_eq!(result.final_resolved_body_count,130);
        assert_eq!(result.status,"completed-no-collisions");
    }

    #[test]
    fn generated_contact_is_resolved_and_nbody_continues(){
        let result=evolve_satellite_embryo_collision_system(&input(false)).unwrap();
        assert_eq!(result.status,"completed-with-resolved-collisions");
        assert_eq!(result.resolved_collision_count,1);
        assert_eq!(result.collision_history[0].fragments.len(),8);
        assert!(result.elapsed_time_seconds>=result.requested_duration_seconds*0.999);
        assert!(result.mass_conservation_error_kg.abs()/result.initial_total_mass_kg<1e-12);
        assert_eq!(result.final_bodies.len(),10);
        assert!(result.steps_consumed<=200);
    }
    #[test]
    fn grazing_contact_keeps_two_remnants_and_continues_nbody(){
        let mut i=input(false);
        i.bodies[2].body.position_m[1]+=180.0;
        i.material_strength_pa=1.0e7;
        let result=evolve_satellite_embryo_collision_system(&i).unwrap();
        assert_eq!(result.status,"completed-with-resolved-collisions");
        assert_eq!(result.resolved_collision_count,1);
        assert_eq!(result.collision_history[0].outcome,"hit-and-run");
        assert!(result.collision_history[0].secondary_remnant.is_some());
        assert!(result.collision_history[0].fragments.is_empty());
        assert_eq!(result.final_bodies.len(),3);
        assert!(result.mass_conservation_error_kg.abs()/result.initial_total_mass_kg<1.0e-12);
    }
    #[test]
    fn separated_satellites_are_a_valid_zero_collision_outcome(){
        let result=evolve_satellite_embryo_collision_system(&input(true)).unwrap();
        assert_eq!(result.status,"completed-no-collisions");
        assert_eq!(result.resolved_collision_count,0);
        assert!(result.collision_history.is_empty());
        assert!(result.mass_conservation_error_kg.abs()/result.initial_total_mass_kg<1e-12);
    }
}

#[cfg(test)]
mod tests{
 use super::*;
 fn request(speed:f64,b: f64)->SatelliteEmbryoCollisionInput{
  let contact_radius=2.2e6;let x=contact_radius*(1.0-b*b).sqrt();let y=contact_radius*b;
  let a=CollisionBody{body:crate::n_body::NBody{id:"moon-a".into(),mass_kg:1e20,position_m:[-0.5*x,-0.5*y,0.0],velocity_m_per_second:[speed*0.5,0.0,0.0]},physical_radius_m:1e6};
  let c=CollisionBody{body:crate::n_body::NBody{id:"moon-b".into(),mass_kg:2e20,position_m:[0.5*x,0.5*y,0.0],velocity_m_per_second:[-speed*0.5,0.0,0.0]},physical_radius_m:1.2e6};
  SatelliteEmbryoCollisionInput{collision:CollisionCandidate{body_a_id:"moon-a".into(),body_b_id:"moon-b".into(),body_a_mass_kg:1e20,body_b_mass_kg:2e20,body_a_radius_m:1e6,body_b_radius_m:1.2e6,contact_time_seconds:0.0,relative_speed_m_per_second:speed,impact_parameter_fraction:b},body_a:a,body_b:c,material_strength_pa:1e7,fragment_bins:Some(8),event_index:1}
 }
 #[test]fn low_energy_collision_merges_without_losing_mass_or_momentum(){let r=resolve_satellite_embryo_collision(&request(10.0,0.1)).unwrap();assert!(r.largest_remnant_mass_kg>0.99*r.total_mass_before_kg);assert!(r.mass_conservation_error_kg.abs()/r.total_mass_before_kg<1e-12);assert!(r.linear_momentum_error_kg_m_per_second<1e-10*r.total_mass_before_kg);assert!(r.angular_momentum_error_kg_m2_per_second<1e-10*r.impact_angular_momentum_kg_m2_per_second.iter().map(|x|x*x).sum::<f64>().sqrt().max(1.0));}
 #[test]fn energetic_collision_creates_resolved_fragment_superparticles(){let r=resolve_satellite_embryo_collision(&request(20_000.0,0.4)).unwrap();assert!(r.debris_mass_kg>0.0);assert_eq!(r.fragments.len(),8);assert!((r.fragments.iter().map(|f|f.mass_kg).sum::<f64>()+r.largest_remnant_mass_kg-r.total_mass_before_kg).abs()/r.total_mass_before_kg<1e-12);assert!(r.dissipated_heat_energy_j>=0.0);assert!(r.fragment_kinetic_energy_j<=r.impact_kinetic_energy_j);assert!(r.fragments[0].mass_kg>r.fragments[1].mass_kg);assert!((r.fragments[0].mass_kg-r.fragments[4].mass_kg).abs()/r.fragments[0].mass_kg<1e-12);}
 #[test]fn grazing_collision_is_classified_and_angular_momentum_is_bookkept(){let r=resolve_satellite_embryo_collision(&request(500.0,0.9)).unwrap();assert_eq!(r.outcome,"hit-and-run");assert!(r.secondary_remnant.is_some());assert!(r.fragments.is_empty());assert!(r.mass_conservation_error_kg.abs()/r.total_mass_before_kg<1e-12);assert!(r.linear_momentum_error_kg_m_per_second<1e-10*r.total_mass_before_kg);assert!(r.remnant_spin_angular_momentum_kg_m2_per_second.iter().all(|v|v.is_finite()));}
 #[test]fn rejects_invalid_fragment_resolution_and_mismatched_event(){let mut i=request(100.0,0.2);i.fragment_bins=Some(3);assert!(resolve_satellite_embryo_collision(&i).is_err());let mut i=request(100.0,0.2);i.collision.body_a_mass_kg*=2.0;assert!(resolve_satellite_embryo_collision(&i).is_err());}
}
