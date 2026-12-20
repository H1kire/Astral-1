//! Conservative bookkeeping for an explicit post-impact N-body state transition.
//!
//! The reduced-order impact closure does not resolve ejecta trajectories. This module
//! therefore replaces the colliding pair with a remnant at their centre of mass and
//! keeps debris as an unresolved co-moving mass/linear-momentum ledger. The residual
//! angular momentum and energy are recorded, not silently discarded or claimed solved.

use serde::{Deserialize, Serialize};

use crate::collision_impact::CollisionImpactClosureResult;
use crate::n_body::NBody;

const G: f64 = 6.67430e-11;
const MAX_BODIES: usize = 128;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PostImpactTransitionInput {
    pub pre_impact_bodies: Vec<NBody>,
    pub impact: CollisionImpactClosureResult,
    pub remnant_id: String,
    pub remnant_radius_m: f64,
    /// Explicit satellite Cartesian state supplied by the caller; never inferred from scalar orbital diagnostics.
    #[serde(default)]
    pub satellite_body: Option<NBody>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PostImpactTransitionResult {
    pub bodies: Vec<NBody>,
    pub remnant_id: String,
    pub remnant_mass_kg: f64,
    pub remnant_radius_m: f64,
    pub satellite_id: Option<String>,
    pub reaccreted_mass_kg: f64,
    pub satellite_mass_kg: f64,
    pub unresolved_debris_mass_kg: f64,
    pub unresolved_debris_velocity_m_per_second: [f64; 3],
    pub total_mass_before_kg: f64,
    pub total_mass_after_including_debris_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub linear_momentum_before_kg_m_per_second: [f64; 3],
    pub resolved_linear_momentum_after_kg_m_per_second: [f64; 3],
    pub unresolved_debris_linear_momentum_kg_m_per_second: [f64; 3],
    pub linear_momentum_conservation_error_kg_m_per_second: [f64; 3],
    pub angular_momentum_before_kg_m2_per_second: [f64; 3],
    pub orbital_angular_momentum_after_kg_m2_per_second: [f64; 3],
    pub unresolved_angular_momentum_kg_m2_per_second: [f64; 3],
    pub energy_before_j: f64,
    pub orbital_energy_after_j: f64,
    pub unresolved_energy_delta_j: f64,
    pub coupling_status: String,
    pub caveats: Vec<String>,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}
fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: [f64; 3], value: f64) -> [f64; 3] {
    [a[0] * value, a[1] * value, a[2] * value]
}
fn finite_vector(value: [f64; 3]) -> bool {
    value.iter().all(|v| v.is_finite())
}
fn linear_momentum(bodies: &[NBody]) -> [f64; 3] {
    bodies.iter().fold([0.0; 3], |sum, body| {
        add(sum, scale(body.velocity_m_per_second, body.mass_kg))
    })
}
fn angular_momentum(bodies: &[NBody]) -> [f64; 3] {
    bodies.iter().fold([0.0; 3], |sum, body| {
        add(sum, cross(body.position_m, scale(body.velocity_m_per_second, body.mass_kg)))
    })
}
fn energy(bodies: &[NBody]) -> f64 {
    let kinetic: f64 = bodies.iter()
        .map(|body| 0.5 * body.mass_kg * dot(body.velocity_m_per_second, body.velocity_m_per_second))
        .sum();
    let mut potential = 0.0;
    for i in 0..bodies.len() {
        for j in (i + 1)..bodies.len() {
            let delta = sub(bodies[j].position_m, bodies[i].position_m);
            potential -= G * bodies[i].mass_kg * bodies[j].mass_kg / dot(delta, delta).sqrt();
        }
    }
    kinetic + potential
}

/// Replace exactly the detected pair with a COM remnant and retain ejecta in an
/// explicit unresolved ledger. No debris trajectory or impact impulse is invented.
pub fn transition_to_post_impact_state(
    input: &PostImpactTransitionInput,
) -> Result<PostImpactTransitionResult, String> {
    if input.remnant_id.trim().is_empty() {
        return Err("remnantId must not be empty.".into());
    }
    if !input.remnant_radius_m.is_finite() || input.remnant_radius_m <= 0.0 {
        return Err("remnantRadiusM must be finite and positive.".into());
    }
    if input.pre_impact_bodies.len() < 2 || input.pre_impact_bodies.len() > MAX_BODIES {
        return Err("Post-impact transition requires 2..=128 pre-impact bodies.".into());
    }
    let event = &input.impact.collision;
    if event.body_a_id == event.body_b_id {
        return Err("Collision event must identify two distinct bodies.".into());
    }
    let mut ids = std::collections::HashSet::new();
    for body in &input.pre_impact_bodies {
        if body.id.trim().is_empty() || !ids.insert(body.id.as_str()) {
            return Err("Pre-impact body IDs must be non-empty and unique.".into());
        }
        if !body.mass_kg.is_finite() || body.mass_kg <= 0.0
            || !finite_vector(body.position_m) || !finite_vector(body.velocity_m_per_second)
        {
            return Err("Pre-impact body state must contain finite positions, velocities and positive masses.".into());
        }
    }
    if ids.contains(input.remnant_id.as_str())
        && input.remnant_id != event.body_a_id && input.remnant_id != event.body_b_id {
        return Err("remnantId conflicts with an unaffected body ID.".into());
    }
    let a = input.pre_impact_bodies.iter().find(|body| body.id == event.body_a_id)
        .ok_or("Collision body A is missing from the pre-impact state.")?;
    let b = input.pre_impact_bodies.iter().find(|body| body.id == event.body_b_id)
        .ok_or("Collision body B is missing from the pre-impact state.")?;
    let impact = &input.impact.impact_and_satellite.impact;
    let pair_mass = a.mass_kg + b.mass_kg;
    if !pair_mass.is_finite() || pair_mass <= 0.0 {
        return Err("Colliding pair total mass must be finite and positive.".into());
    }
    if !event.body_a_mass_kg.is_finite() || event.body_a_mass_kg <= 0.0
        || !event.body_b_mass_kg.is_finite() || event.body_b_mass_kg <= 0.0
        || !event.contact_time_seconds.is_finite() || event.contact_time_seconds < 0.0
        || !event.relative_speed_m_per_second.is_finite() || event.relative_speed_m_per_second < 0.0
        || !event.impact_parameter_fraction.is_finite() || !(0.0..=1.0).contains(&event.impact_parameter_fraction) {
        return Err("Collision event diagnostics must be finite and physically ranged.".into());
    }
    let scale_mass = pair_mass.max(1.0);
    if (a.mass_kg - event.body_a_mass_kg).abs() > scale_mass * 1e-10
        || (b.mass_kg - event.body_b_mass_kg).abs() > scale_mass * 1e-10
        || (impact.total_mass_before_kg - pair_mass).abs() > scale_mass * 1e-10 {
        return Err("Impact closure masses do not match the selected pre-impact bodies.".into());
    }
    let satellite_ledger = &input.impact.impact_and_satellite.satellite_formation;
    let reaccreted_mass = satellite_ledger.reaccreted_mass_kg;
    let satellite_mass = satellite_ledger.satellite_mass_kg;
    let unresolved_mass = satellite_ledger.unbound_debris_mass_kg
        + satellite_ledger.ring_mass_kg
        + satellite_ledger.residual_debris_mass_kg
        + satellite_ledger.unstable_debris_mass_kg;
    let remnant_mass = impact.remnant_mass_kg + reaccreted_mass;
    let debris_mass = impact.debris_mass_kg;
    let ledger_tolerance = scale_mass * 1e-10;
    let debris_components = [
        satellite_ledger.unbound_debris_mass_kg,
        satellite_ledger.reaccreted_mass_kg,
        satellite_ledger.ring_mass_kg,
        satellite_ledger.satellite_mass_kg,
        satellite_ledger.residual_debris_mass_kg,
        satellite_ledger.unstable_debris_mass_kg,
    ];
    if debris_components.iter().any(|mass| !mass.is_finite() || *mass < 0.0)
        || !satellite_ledger.bound_debris_mass_kg.is_finite()
        || satellite_ledger.bound_debris_mass_kg < 0.0
        || !satellite_ledger.initial_debris_mass_kg.is_finite()
        || satellite_ledger.initial_debris_mass_kg < 0.0
        || !satellite_ledger.mass_conservation_error_kg.is_finite()
        || !impact.remnant_mass_kg.is_finite() || impact.remnant_mass_kg <= 0.0
        || !impact.total_mass_before_kg.is_finite() || impact.total_mass_before_kg <= 0.0
        || !remnant_mass.is_finite() || remnant_mass <= 0.0
        || !debris_mass.is_finite() || debris_mass < 0.0
        || !reaccreted_mass.is_finite() || reaccreted_mass < 0.0
        || !satellite_mass.is_finite() || satellite_mass < 0.0
        || !unresolved_mass.is_finite() || unresolved_mass < 0.0
        || (impact.remnant_mass_kg + debris_mass - pair_mass).abs() > ledger_tolerance
        || (satellite_ledger.initial_debris_mass_kg - debris_mass).abs() > ledger_tolerance
        || (debris_mass - reaccreted_mass - satellite_mass - unresolved_mass).abs() > ledger_tolerance
        || (satellite_ledger.bound_debris_mass_kg - reaccreted_mass - satellite_mass
            - satellite_ledger.ring_mass_kg - satellite_ledger.residual_debris_mass_kg
            - satellite_ledger.unstable_debris_mass_kg).abs() > ledger_tolerance
        || (satellite_ledger.initial_debris_mass_kg - satellite_ledger.bound_debris_mass_kg
            - satellite_ledger.unbound_debris_mass_kg).abs() > ledger_tolerance
        || (satellite_ledger.mass_conservation_error_kg).abs() > ledger_tolerance {
        return Err("Impact and satellite-debris ledgers do not close against the colliding pair mass.".into());
    }
    let satellite_body = input.satellite_body.as_ref();
    if satellite_mass > ledger_tolerance {
        let satellite = satellite_body.ok_or("A positive satellite mass requires an explicit caller-supplied satellite_body Cartesian state.")?;
        if satellite.id.trim().is_empty() || !satellite.mass_kg.is_finite()
            || (satellite.mass_kg - satellite_mass).abs() > ledger_tolerance
            || !finite_vector(satellite.position_m) || !finite_vector(satellite.velocity_m_per_second) {
            return Err("Explicit satellite body must have a unique non-empty ID, finite state and mass matching the impact satellite ledger.".into());
        }
        if ids.contains(satellite.id.as_str()) {
            return Err("Satellite body ID conflicts with an unaffected pre-impact body.".into());
        }
        if satellite.id == input.remnant_id {
            return Err("Satellite and remnant IDs must be distinct.".into());
        }
    } else if satellite_body.is_some() {
        return Err("A satellite body was supplied although the impact satellite ledger has zero satellite mass.".into());
    }
    if input.pre_impact_bodies.len() - 1 + if satellite_body.is_some() { 1 } else { 0 } > MAX_BODIES {
        return Err("Post-impact body count exceeds the N-body limit.".into());
    }

    let total_mass = pair_mass;
    let com_position = scale(add(scale(a.position_m, a.mass_kg), scale(b.position_m, b.mass_kg)), 1.0 / total_mass);
    let com_velocity = scale(add(scale(a.velocity_m_per_second, a.mass_kg),
        scale(b.velocity_m_per_second, b.mass_kg)), 1.0 / total_mass);
    if !finite_vector(com_position) || !finite_vector(com_velocity) {
        return Err("Computed impact centre-of-mass state is non-finite.".into());
    }

    let before_mass: f64 = input.pre_impact_bodies.iter().map(|body| body.mass_kg).sum();
    let before_momentum = linear_momentum(&input.pre_impact_bodies);
    let before_angular = angular_momentum(&input.pre_impact_bodies);
    let before_energy = energy(&input.pre_impact_bodies);
    if !before_mass.is_finite() || !finite_vector(before_momentum)
        || !finite_vector(before_angular) || !before_energy.is_finite() {
        return Err("Pre-impact conservation diagnostics are non-finite.".into());
    }

    let satellite_momentum = satellite_body
        .map(|satellite| scale(satellite.velocity_m_per_second, satellite.mass_kg))
        .unwrap_or([0.0; 3]);
    let remnant_velocity = scale(sub(
        sub(scale(com_velocity, pair_mass), satellite_momentum),
        scale(com_velocity, unresolved_mass),
    ), 1.0 / remnant_mass);
    let remnant_position = if satellite_body.is_some() {
        let satellite = satellite_body.expect("checked above");
        sub(com_position, scale(sub(satellite.position_m, com_position), satellite.mass_kg / remnant_mass))
    } else {
        com_position
    };
    if !finite_vector(remnant_position) || !finite_vector(remnant_velocity) {
        return Err("Computed remnant state is non-finite.".into());
    }

    let mut bodies: Vec<NBody> = input.pre_impact_bodies.iter()
        .filter(|body| body.id != event.body_a_id && body.id != event.body_b_id)
        .cloned().collect();
    bodies.push(NBody {
        id: input.remnant_id.clone(),
        mass_kg: remnant_mass,
        position_m: remnant_position,
        velocity_m_per_second: remnant_velocity,
    });
    if let Some(satellite) = satellite_body {
        bodies.push(satellite.clone());
    }
    let resolved_momentum = linear_momentum(&bodies);
    let unresolved_momentum = scale(com_velocity, unresolved_mass);
    let after_angular = angular_momentum(&bodies);
    let after_energy = energy(&bodies);
    let mass_after = bodies.iter().map(|body| body.mass_kg).sum::<f64>() + unresolved_mass;
    let mass_error = before_mass - mass_after;
    let momentum_error = sub(before_momentum, add(resolved_momentum, unresolved_momentum));
    let unresolved_angular = sub(before_angular, after_angular);
    let unresolved_energy = before_energy - after_energy;
    if !finite_vector(resolved_momentum) || !finite_vector(unresolved_momentum)
        || !finite_vector(after_angular) || !after_energy.is_finite()
        || !finite_vector(momentum_error) || !finite_vector(unresolved_angular)
        || !mass_error.is_finite() || !unresolved_energy.is_finite() {
        return Err("Post-impact conservation ledger became non-finite.".into());
    }

    Ok(PostImpactTransitionResult {
        bodies,
        remnant_id: input.remnant_id.clone(),
        remnant_mass_kg: remnant_mass,
        remnant_radius_m: input.remnant_radius_m,
        satellite_id: satellite_body.map(|body| body.id.clone()),
        reaccreted_mass_kg: reaccreted_mass,
        satellite_mass_kg: satellite_mass,
        unresolved_debris_mass_kg: unresolved_mass,
        unresolved_debris_velocity_m_per_second: com_velocity,
        total_mass_before_kg: before_mass,
        total_mass_after_including_debris_kg: mass_after,
        mass_conservation_error_kg: mass_error,
        linear_momentum_before_kg_m_per_second: before_momentum,
        resolved_linear_momentum_after_kg_m_per_second: resolved_momentum,
        unresolved_debris_linear_momentum_kg_m_per_second: unresolved_momentum,
        linear_momentum_conservation_error_kg_m_per_second: momentum_error,
        angular_momentum_before_kg_m2_per_second: before_angular,
        orbital_angular_momentum_after_kg_m2_per_second: after_angular,
        unresolved_angular_momentum_kg_m2_per_second: unresolved_angular,
        energy_before_j: before_energy,
        orbital_energy_after_j: after_energy,
        unresolved_energy_delta_j: unresolved_energy,
        coupling_status: "post-impact-com-remnant-with-unresolved-co-moving-debris-ledger".into(),
        caveats: vec![
            "The remnant and optional satellite Cartesian states are arranged so the resolved bodies plus unresolved debris ledger close pair centre-of-mass position and linear momentum; satellite orbital state is caller-supplied.".into(),
            "Ring, unbound, unstable and residual debris remain an unresolved co-moving ledger; their spatial, thermal, compositional and velocity distributions are not resolved.".into(),
            "The angular-momentum and energy differences are explicit unresolved residuals, not proof that the reduced-order impact closure physically predicts spin, heat or ejecta dynamics.".into(),
            "Reaccreted debris is added to remnant mass; a formed satellite is included only when the caller supplies its explicit Cartesian state. This is not a resolved collision impulse, SPH calculation or post-impact hydrodynamics.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::collision::CollisionCandidate;
    use crate::collision_impact::CollisionImpactClosureResult;
    use crate::impact::{GiantImpactOutcome, GiantImpactSatelliteResult, ImpactDebrisSnapshot, ImpactOutcomeKind};

    fn input() -> PostImpactTransitionInput {
        let a = NBody { id: "a".into(), mass_kg: 8.0, position_m: [-2.0, 0.0, 0.0], velocity_m_per_second: [1.0, 2.0, 0.0] };
        let b = NBody { id: "b".into(), mass_kg: 2.0, position_m: [8.0, 0.0, 0.0], velocity_m_per_second: [-3.0, 1.0, 0.0] };
        let other = NBody { id: "star".into(), mass_kg: 100.0, position_m: [0.0, 100.0, 0.0], velocity_m_per_second: [0.0, 0.0, 0.0] };
        let collision = CollisionCandidate {
            body_a_id: "a".into(), body_b_id: "b".into(), body_a_mass_kg: 8.0, body_b_mass_kg: 2.0,
            body_a_radius_m: 1.0, body_b_radius_m: 0.5, contact_time_seconds: 1.0,
            relative_speed_m_per_second: 4.0, impact_parameter_fraction: 0.2,
        };
        let impact = GiantImpactOutcome {
            id: "a-b".into(), total_mass_before_kg: 10.0, reduced_mass_kg: 1.6,
            mutual_escape_speed_mps: 1.0, impact_specific_energy_j_per_kg: 1.0,
            disruption_energy_ratio: 0.2, impact_angular_momentum_kg_m2_per_second: 3.0,
            remnant_mass_kg: 9.0, debris_mass_kg: 1.0, bound_debris_fraction: 0.5,
            unbound_debris_mass_kg: 0.5, specific_orbital_energy_j_per_kg: -1.0,
            specific_angular_momentum_m2_per_second: 1.0, circularization_radius_m: Some(1.0),
            outcome: ImpactOutcomeKind::PartialDisruption, model_fidelity: "REDUCED_ORDER_NOT_SPH".into(), caveats: vec![],
        };
        let debris = ImpactDebrisSnapshot {
            id: "a-b".into(), hill_radius_m: 1.0, stable_outer_radius_m: 0.4,
            fluid_roche_limit_m: 1.0, circularization_radius_m: Some(1.0),
            initial_debris_mass_kg: 1.0, bound_debris_mass_kg: 0.5, unbound_debris_mass_kg: 0.5,
            reaccreted_mass_kg: 0.0, ring_mass_kg: 0.0, satellite_mass_kg: 0.0,
            residual_debris_mass_kg: 0.5, unstable_debris_mass_kg: 0.0,
            mass_conservation_error_kg: 0.0, satellite: None, caveats: vec![],
        };
        PostImpactTransitionInput {
            pre_impact_bodies: vec![a, b, other],
            impact: CollisionImpactClosureResult {
                collision, impact_and_satellite: GiantImpactSatelliteResult { impact, satellite_formation: debris },
                coupling_status: "test".into(), caveats: vec![],
            },
            remnant_id: "remnant-ab".into(), remnant_radius_m: 1.2, satellite_body: None,
        }
    }

    #[test]
    fn transition_closes_mass_and_linear_momentum_ledgers() {
        let result = transition_to_post_impact_state(&input()).unwrap();
        assert_eq!(result.bodies.len(), 2);
        assert!((result.mass_conservation_error_kg).abs() < 1e-12);
        assert!(result.linear_momentum_conservation_error_kg_m_per_second.iter().all(|v| v.abs() < 1e-12));
        assert_eq!(result.unresolved_debris_mass_kg, 1.0);
        assert_eq!(result.remnant_mass_kg, 9.0);
    }

    #[test]
    fn transition_is_deterministic_and_preserves_unaffected_bodies() {
        let request = input();
        let first = transition_to_post_impact_state(&request).unwrap();
        let second = transition_to_post_impact_state(&request).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.bodies[0], request.pre_impact_bodies[2]);
        assert_eq!(first.bodies[1].id, "remnant-ab");
    }

    #[test]
    fn rejects_mismatched_pair_mass_and_invalid_remnant_radius() {
        let mut request = input();
        request.pre_impact_bodies[0].mass_kg = 7.0;
        assert!(transition_to_post_impact_state(&request).is_err());
        let mut request = input();
        request.remnant_radius_m = f64::NAN;
        assert!(transition_to_post_impact_state(&request).is_err());
    }

    #[test]
    fn materializes_only_explicit_satellite_and_closes_all_mass_ledgers() {
        let mut request = input();
        let debris = &mut request.impact.impact_and_satellite.satellite_formation;
        debris.bound_debris_mass_kg = 0.8;
        debris.unbound_debris_mass_kg = 0.2;
        debris.reaccreted_mass_kg = 0.1;
        debris.ring_mass_kg = 0.1;
        debris.satellite_mass_kg = 0.3;
        debris.residual_debris_mass_kg = 0.3;
        debris.unstable_debris_mass_kg = 0.0;
        request.satellite_body = Some(NBody {
            id: "impact-moon".into(),
            mass_kg: 0.3,
            position_m: [0.0, 2.0, 0.0],
            velocity_m_per_second: [0.0, 3.0, 0.0],
        });
        let result = transition_to_post_impact_state(&request).unwrap();
        assert_eq!(result.bodies.len(), 3);
        assert_eq!(result.satellite_id.as_deref(), Some("impact-moon"));
        assert!((result.remnant_mass_kg - 9.1).abs() < 1e-12);
        assert!((result.unresolved_debris_mass_kg - 0.6).abs() < 1e-12);
        assert!(result.mass_conservation_error_kg.abs() < 1e-12);
        assert!(result.linear_momentum_conservation_error_kg_m_per_second.iter().all(|v| v.abs() < 1e-12));
    }

    #[test]
    fn positive_satellite_ledger_requires_explicit_cartesian_state() {
        let mut request = input();
        request.impact.impact_and_satellite.satellite_formation.satellite_mass_kg = 0.1;
        request.impact.impact_and_satellite.satellite_formation.residual_debris_mass_kg = 0.4;
        assert!(transition_to_post_impact_state(&request).is_err());
    }

    #[test]
    fn rejects_non_finite_debris_ledger_values() {
        let mut request = input();
        request.impact.impact_and_satellite.satellite_formation.initial_debris_mass_kg = f64::NAN;
        assert!(transition_to_post_impact_state(&request).is_err());

        let mut request = input();
        request.impact.impact_and_satellite.satellite_formation.mass_conservation_error_kg = f64::NAN;
        assert!(transition_to_post_impact_state(&request).is_err());
    }

    #[test]
    fn rejects_invalid_collision_event_diagnostics() {
        let mut request = input();
        request.impact.collision.contact_time_seconds = f64::NAN;
        assert!(transition_to_post_impact_state(&request).is_err());

        let mut request = input();
        request.impact.collision.impact_parameter_fraction = 1.5;
        assert!(transition_to_post_impact_state(&request).is_err());
    }

    #[test]
    fn rejects_missing_collision_body_and_duplicate_ids() {
        let mut request = input();
        request.pre_impact_bodies.remove(1);
        assert!(transition_to_post_impact_state(&request).is_err());
        let mut request = input();
        request.pre_impact_bodies[2].id = "a".into();
        assert!(transition_to_post_impact_state(&request).is_err());
    }
}
