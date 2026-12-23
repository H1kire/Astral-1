//! End-to-end collision lifecycle: contact closure, conservative state transition,
//! and guarded post-impact N-body continuation. Unresolved debris is never discarded.
use serde::{Deserialize, Serialize};

use crate::collision::CollisionCandidate;
use crate::collision_impact::{resolve_collision_with_impact_closure, CollisionImpactClosureInput, CollisionImpactClosureResult};
use crate::n_body::NBody;
use crate::post_impact::{continue_post_impact_nbody, transition_to_post_impact_state, PostImpactContinuationInput, PostImpactContinuationResult, PostImpactTransitionInput, PostImpactTransitionResult};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionLifecycleInput {
    pub pre_impact_bodies: Vec<NBody>,
    pub collision: CollisionCandidate,
    pub target_body_id: String,
    pub disruption_specific_energy_j_per_kg: f64,
    pub parent_semi_major_axis_m: f64,
    pub stellar_mass_kg: f64,
    pub debris_bulk_density_kg_m3: f64,
    pub ejecta_speed_fraction_of_escape: Option<f64>,
    pub remnant_id: String,
    pub remnant_radius_m: f64,
    #[serde(default)]
    pub satellite_body: Option<NBody>,
    #[serde(default)]
    pub debris_bodies: Vec<NBody>,
    pub continuation_time_step_seconds: f64,
    pub continuation_steps: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionLifecycleResult {
    pub collision: CollisionCandidate,
    pub impact_closure: CollisionImpactClosureResult,
    pub post_impact_transition: PostImpactTransitionResult,
    pub continuation: Option<PostImpactContinuationResult>,
    pub continuation_status: String,
    pub caveats: Vec<String>,
}

/// Execute all deterministic stages for one already-detected physical contact.
/// This function does not invent collision events, target identity, material
/// parameters, satellite Cartesian states, or a debris phase-space distribution.
pub fn run_collision_lifecycle(input: &CollisionLifecycleInput) -> Result<CollisionLifecycleResult, String> {
    if input.pre_impact_bodies.len() < 2 || input.pre_impact_bodies.len() > 128 {
        return Err("Collision lifecycle requires 2..=128 pre-impact bodies.".into());
    }
    if !input.continuation_time_step_seconds.is_finite() || input.continuation_time_step_seconds <= 0.0
        || input.continuation_steps == 0 {
        return Err("Continuation timestep must be finite and positive and continuationSteps must be non-zero.".into());
    }
    let a = input.pre_impact_bodies.iter().find(|body| body.id == input.collision.body_a_id)
        .ok_or("Collision body A is absent from the supplied pre-impact state.")?;
    let b = input.pre_impact_bodies.iter().find(|body| body.id == input.collision.body_b_id)
        .ok_or("Collision body B is absent from the supplied pre-impact state.")?;
    let mass_scale = (a.mass_kg + b.mass_kg).max(1.0);
    if (a.mass_kg - input.collision.body_a_mass_kg).abs() > mass_scale * 1e-10
        || (b.mass_kg - input.collision.body_b_mass_kg).abs() > mass_scale * 1e-10 {
        return Err("Collision candidate masses do not match the supplied pre-impact N-body state.".into());
    }
    let impact_closure = resolve_collision_with_impact_closure(&CollisionImpactClosureInput {
        collision: input.collision.clone(),
        target_body_id: input.target_body_id.clone(),
        disruption_specific_energy_j_per_kg: input.disruption_specific_energy_j_per_kg,
        parent_semi_major_axis_m: input.parent_semi_major_axis_m,
        stellar_mass_kg: input.stellar_mass_kg,
        debris_bulk_density_kg_m3: input.debris_bulk_density_kg_m3,
        ejecta_speed_fraction_of_escape: input.ejecta_speed_fraction_of_escape,
    })?;
    let post_impact_transition = transition_to_post_impact_state(&PostImpactTransitionInput {
        pre_impact_bodies: input.pre_impact_bodies.clone(),
        impact: impact_closure.clone(),
        remnant_id: input.remnant_id.clone(),
        remnant_radius_m: input.remnant_radius_m,
        satellite_body: input.satellite_body.clone(),
        debris_bodies: input.debris_bodies.clone(),
    })?;

    let debris_tolerance = post_impact_transition.total_mass_before_kg.abs().max(1.0) * 1e-10;
    let (continuation, continuation_status) = if post_impact_transition.unresolved_debris_mass_kg > debris_tolerance {
        (None, "blocked-unresolved-debris-requires-explicit-resolution".to_string())
    } else if post_impact_transition.bodies.len() < 2 {
        (None, "single-remnant-no-multi-body-integration-required".to_string())
    } else {
        let result = continue_post_impact_nbody(&PostImpactContinuationInput {
            transition: post_impact_transition.clone(),
            time_step_seconds: input.continuation_time_step_seconds,
            steps: input.continuation_steps,
        })?;
        (Some(result), "post-impact-nbody-continuation-completed".to_string())
    };
    Ok(CollisionLifecycleResult {
        collision: input.collision.clone(),
        impact_closure,
        post_impact_transition,
        continuation,
        continuation_status,
        caveats: vec![
            "Collision detection is upstream: this lifecycle consumes one explicit contact candidate and does not search for future contacts.".into(),
            "The giant-impact and debris partition is reduced-order; it is not SPH or shock-resolved hydrodynamics.".into(),
            "Post-impact N-body continuation runs only when all mass is represented by resolved bodies. Any non-zero unresolved debris blocks continuation rather than disappearing.".into(),
            "A formed satellite enters the post-impact state only through an explicit caller-supplied Cartesian state; scalar satellite mass or orbital diagnostics are never converted into an invented trajectory.".into(),
            "Angular-momentum and energy residuals remain explicit unresolved diagnostics; remnant spin, ejecta trajectories, thermal evolution and debris self-gravity are not modeled.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> CollisionLifecycleInput {
        let a = NBody { id: "target".into(), mass_kg: 5.9722e24, position_m: [0.0, 0.0, 0.0], velocity_m_per_second: [0.0, 0.0, 0.0] };
        let b = NBody { id: "impactor".into(), mass_kg: 7.35e22, position_m: [8.1087e6, 0.0, 0.0], velocity_m_per_second: [0.0, 11_000.0, 0.0] };
        let star = NBody { id: "star".into(), mass_kg: 1.98847e30, position_m: [-1.495978707e11, 0.0, 0.0], velocity_m_per_second: [0.0, 0.0, 0.0] };
        CollisionLifecycleInput {
            pre_impact_bodies: vec![a, b, star],
            collision: CollisionCandidate {
                body_a_id: "target".into(), body_b_id: "impactor".into(),
                body_a_mass_kg: 5.9722e24, body_b_mass_kg: 7.35e22,
                body_a_radius_m: 6.371e6, body_b_radius_m: 1.737e6,
                contact_time_seconds: 100.0, relative_speed_m_per_second: 11_000.0,
                impact_parameter_fraction: 0.7,
            },
            target_body_id: "target".into(),
            disruption_specific_energy_j_per_kg: 2.0e6,
            parent_semi_major_axis_m: 1.495978707e11,
            stellar_mass_kg: 1.98847e30,
            debris_bulk_density_kg_m3: 3000.0,
            ejecta_speed_fraction_of_escape: Some(0.3),
            remnant_id: "post-impact-remnant".into(),
            remnant_radius_m: 6.4e6,
            satellite_body: None,
            debris_bodies: Vec::new(),
            continuation_time_step_seconds: 1.0,
            continuation_steps: 2,
        }
    }

    #[test]
    fn runs_contact_closure_and_conservative_transition_as_one_lifecycle() {
        let result = run_collision_lifecycle(&fixture()).unwrap();
        assert_eq!(result.collision.body_a_id, "target");
        assert_eq!(result.post_impact_transition.remnant_id, "post-impact-remnant");
        assert!(result.post_impact_transition.mass_conservation_error_kg.abs()
            <= result.post_impact_transition.total_mass_before_kg * 1e-12);
        assert!(result.post_impact_transition.linear_momentum_conservation_error_kg_m_per_second
            .iter().all(|value| value.abs() <= 1e-8));
        if result.post_impact_transition.unresolved_debris_mass_kg > 1e-10 {
            assert!(result.continuation.is_none());
            assert_eq!(result.continuation_status, "blocked-unresolved-debris-requires-explicit-resolution");
        }
    }

    #[test]
    fn rejects_collision_mass_that_does_not_match_preimpact_state() {
        let mut request = fixture();
        request.collision.body_a_mass_kg *= 1.01;
        assert!(run_collision_lifecycle(&request).unwrap_err().contains("masses do not match"));
    }

    #[test]
    fn rejects_missing_target_identity_before_transition() {
        let mut request = fixture();
        request.target_body_id = "unknown".into();
        assert!(run_collision_lifecycle(&request).is_err());
    }
}
