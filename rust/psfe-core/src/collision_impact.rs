//! Explicit bridge from a resolved geometric contact to the reduced-order impact closure.
//!
//! The collision detector supplies kinematics only. Material strength, density and
//! orbital context remain caller-owned inputs; this module never invents them.

use serde::{Deserialize, Serialize};

use crate::collision::CollisionCandidate;
use crate::impact::{simulate_giant_impact_and_satellite, GiantImpactInput, GiantImpactSatelliteResult, ImpactBody};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionImpactClosureInput {
    pub collision: CollisionCandidate,
    /// The caller must explicitly identify which colliding body is the target.
    pub target_body_id: String,
    pub disruption_specific_energy_j_per_kg: f64,
    pub parent_semi_major_axis_m: f64,
    pub stellar_mass_kg: f64,
    pub debris_bulk_density_kg_m3: f64,
    pub ejecta_speed_fraction_of_escape: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionImpactClosureResult {
    pub collision: CollisionCandidate,
    pub impact_and_satellite: GiantImpactSatelliteResult,
    pub coupling_status: String,
    pub caveats: Vec<String>,
}

/// Apply a reduced-order impact/debris closure to one already-resolved contact.
/// This does not alter the N-body snapshot or provide post-impact trajectories.
pub fn resolve_collision_with_impact_closure(
    input: &CollisionImpactClosureInput,
) -> Result<CollisionImpactClosureResult, String> {
    let event = &input.collision;
    if input.target_body_id.trim().is_empty() {
        return Err("targetBodyId must not be empty.".into());
    }
    let (target, impactor) = if input.target_body_id == event.body_a_id {
        (
            ImpactBody { mass_kg: event.body_a_mass_kg, radius_m: event.body_a_radius_m },
            ImpactBody { mass_kg: event.body_b_mass_kg, radius_m: event.body_b_radius_m },
        )
    } else if input.target_body_id == event.body_b_id {
        (
            ImpactBody { mass_kg: event.body_b_mass_kg, radius_m: event.body_b_radius_m },
            ImpactBody { mass_kg: event.body_a_mass_kg, radius_m: event.body_a_radius_m },
        )
    } else {
        return Err("targetBodyId must match one of the two bodies in the collision candidate.".into());
    };
    if event.body_a_id == event.body_b_id
        || event.body_a_id.trim().is_empty()
        || event.body_b_id.trim().is_empty()
    {
        return Err("Collision candidate must contain two distinct non-empty body IDs.".into());
    }
    if !event.contact_time_seconds.is_finite() || event.contact_time_seconds < 0.0 {
        return Err("Collision contact time must be finite and non-negative.".into());
    }
    if !event.relative_speed_m_per_second.is_finite() || event.relative_speed_m_per_second <= 0.0 {
        return Err("Collision relative speed must be finite and positive.".into());
    }
    if !event.impact_parameter_fraction.is_finite()
        || !(0.0..=1.0).contains(&event.impact_parameter_fraction)
    {
        return Err("Collision impact parameter fraction must be within [0, 1].".into());
    }
    let impact_input = GiantImpactInput {
        id: format!("{}-{}", event.body_a_id, event.body_b_id),
        target,
        impactor,
        relative_speed_mps: event.relative_speed_m_per_second,
        impact_parameter_fraction: event.impact_parameter_fraction,
        disruption_specific_energy_j_per_kg: input.disruption_specific_energy_j_per_kg,
        parent_semi_major_axis_m: input.parent_semi_major_axis_m,
        stellar_mass_kg: input.stellar_mass_kg,
        debris_bulk_density_kg_m3: input.debris_bulk_density_kg_m3,
        ejecta_speed_fraction_of_escape: input.ejecta_speed_fraction_of_escape,
    };
    let impact_and_satellite = simulate_giant_impact_and_satellite(&impact_input)?;
    Ok(CollisionImpactClosureResult {
        collision: event.clone(),
        impact_and_satellite,
        coupling_status: "explicit-contact-to-reduced-order-impact-closure-no-post-impact-nbody".into(),
        caveats: vec![
            "The event supplies contact kinematics and physical masses/radii; disruption energy, debris density and stellar/orbital context are explicit caller inputs.".into(),
            "The impact closure is reduced-order and is not SPH, shock hydrodynamics or a calibrated material equation-of-state model.".into(),
            "This function does not mutate or replace the N-body bodies, conserve the full system angular-momentum vector across an impact, or integrate post-impact remnants and fragments.".into(),
            "The caller must retain the pre-impact snapshot and decide how to stage a future post-impact state transition.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> CollisionImpactClosureInput {
        CollisionImpactClosureInput {
            collision: CollisionCandidate {
                body_a_id: "embryo-a".into(),
                body_b_id: "embryo-b".into(),
                body_a_mass_kg: 5.9722e24,
                body_b_mass_kg: 7.35e22,
                body_a_radius_m: 6.371e6,
                body_b_radius_m: 1.737e6,
                contact_time_seconds: 123.0,
                relative_speed_m_per_second: 11_000.0,
                impact_parameter_fraction: 0.7,
            },
            target_body_id: "embryo-a".into(),
            disruption_specific_energy_j_per_kg: 2.0e6,
            parent_semi_major_axis_m: 1.495978707e11,
            stellar_mass_kg: 1.98847e30,
            debris_bulk_density_kg_m3: 3000.0,
            ejecta_speed_fraction_of_escape: Some(0.3),
        }
    }

    #[test]
    fn resolved_collision_is_converted_using_explicit_closure_inputs() {
        let result = resolve_collision_with_impact_closure(&input()).unwrap();
        assert_eq!(result.collision.body_a_id, "embryo-a");
        assert_eq!(result.impact_and_satellite.impact.id, "embryo-a-embryo-b");
        assert_eq!(result.coupling_status, "explicit-contact-to-reduced-order-impact-closure-no-post-impact-nbody");
        let impact = &result.impact_and_satellite.impact;
        assert!((impact.total_mass_before_kg - impact.remnant_mass_kg - impact.debris_mass_kg).abs()
            <= impact.total_mass_before_kg * 1e-12);
    }

    #[test]
    fn target_orientation_is_explicit_and_order_independent() {
        let mut request = input();
        request.target_body_id = "embryo-b".into();
        let result = resolve_collision_with_impact_closure(&request).unwrap();
        assert_eq!(result.impact_and_satellite.impact.total_mass_before_kg,
            request.collision.body_a_mass_kg + request.collision.body_b_mass_kg);
    }

    #[test]
    fn rejects_unknown_target_and_invalid_event_kinematics() {
        let mut request = input();
        request.target_body_id = "not-in-event".into();
        assert!(resolve_collision_with_impact_closure(&request).is_err());
        let mut request = input();
        request.collision.relative_speed_m_per_second = f64::NAN;
        assert!(resolve_collision_with_impact_closure(&request).is_err());
    }

    #[test]
    fn rejects_missing_physical_closure_parameters() {
        let mut request = input();
        request.disruption_specific_energy_j_per_kg = 0.0;
        assert!(resolve_collision_with_impact_closure(&request).is_err());
    }
}
