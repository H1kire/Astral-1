//! Swept-sphere collision candidates for one resolved N-body drift segment.
//!
//! This module does not merge bodies or resolve impacts. It detects geometric
//! contacts under the constant-velocity drift used by a kick-drift-kick step.
//! The caller must invoke it after the half-kick and before committing the drift.
use serde::{Deserialize, Serialize};

use crate::n_body::NBody;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionBody {
    pub body: NBody,
    pub physical_radius_m: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SweptCollisionInput {
    pub bodies: Vec<CollisionBody>,
    pub drift_duration_seconds: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionCandidate {
    pub body_a_id: String,
    pub body_b_id: String,
    pub body_a_mass_kg: f64,
    pub body_b_mass_kg: f64,
    pub body_a_radius_m: f64,
    pub body_b_radius_m: f64,
    pub contact_time_seconds: f64,
    pub relative_speed_m_per_second: f64,
    pub impact_parameter_fraction: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SweptCollisionResult {
    pub drift_duration_seconds: f64,
    pub candidates: Vec<CollisionCandidate>,
    pub caveats: Vec<String>,
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn subtract(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// Find all pairwise swept-sphere contacts during a single constant-velocity drift.
/// Initial overlaps are rejected rather than silently converted into new impacts.
pub fn detect_swept_collision_candidates(
    input: &SweptCollisionInput,
) -> Result<SweptCollisionResult, String> {
    if !input.drift_duration_seconds.is_finite() || input.drift_duration_seconds <= 0.0 {
        return Err("Collision drift duration must be finite and positive.".into());
    }
    if input.bodies.len() < 2 {
        return Err("Collision detection requires at least two bodies.".into());
    }

    let mut ids = std::collections::HashSet::new();
    for item in &input.bodies {
        if item.body.id.trim().is_empty() || !ids.insert(item.body.id.as_str()) {
            return Err("Collision body IDs must be non-empty and unique.".into());
        }
        if !item.body.mass_kg.is_finite() || item.body.mass_kg <= 0.0
            || !item.physical_radius_m.is_finite() || item.physical_radius_m <= 0.0
            || item.body.position_m.iter().chain(item.body.velocity_m_per_second.iter())
                .any(|value| !value.is_finite())
        {
            return Err(format!("Collision body '{}' has invalid mass, radius, position or velocity.", item.body.id));
        }
    }

    let mut candidates = Vec::new();
    for i in 0..input.bodies.len() {
        for j in (i + 1)..input.bodies.len() {
            let a = &input.bodies[i];
            let b = &input.bodies[j];
            let relative_position = subtract(b.body.position_m, a.body.position_m);
            let relative_velocity = subtract(b.body.velocity_m_per_second, a.body.velocity_m_per_second);
            let contact_radius = a.physical_radius_m + b.physical_radius_m;
            let c = dot(relative_position, relative_position) - contact_radius * contact_radius;
            if !c.is_finite() || c <= 0.0 {
                return Err(format!(
                    "Collision bodies '{}'/'{}' overlap at the start of the drift; resolve initial geometry before integration.",
                    a.body.id, b.body.id
                ));
            }

            let speed_squared = dot(relative_velocity, relative_velocity);
            if !speed_squared.is_finite() {
                return Err("Collision relative speed became non-finite.".into());
            }
            if speed_squared <= f64::MIN_POSITIVE {
                continue;
            }

            let b_term = 2.0 * dot(relative_position, relative_velocity);
            if b_term >= 0.0 {
                continue;
            }
            let discriminant = b_term * b_term - 4.0 * speed_squared * c;
            if !discriminant.is_finite() || discriminant < 0.0 {
                continue;
            }
            let contact_time = (-b_term - discriminant.sqrt()) / (2.0 * speed_squared);
            if !contact_time.is_finite()
                || contact_time < 0.0
                || contact_time > input.drift_duration_seconds
            {
                continue;
            }

            let speed = speed_squared.sqrt();
            let angular_offset = cross(relative_position, relative_velocity);
            let impact_parameter = dot(angular_offset, angular_offset).sqrt() / speed;
            candidates.push(CollisionCandidate {
                body_a_id: a.body.id.clone(),
                body_b_id: b.body.id.clone(),
                body_a_mass_kg: a.body.mass_kg,
                body_b_mass_kg: b.body.mass_kg,
                body_a_radius_m: a.physical_radius_m,
                body_b_radius_m: b.physical_radius_m,
                contact_time_seconds: contact_time,
                relative_speed_m_per_second: speed,
                impact_parameter_fraction: (impact_parameter / contact_radius).clamp(0.0, 1.0),
            });
        }
    }

    candidates.sort_by(|a, b| {
        a.contact_time_seconds.total_cmp(&b.contact_time_seconds)
            .then_with(|| a.body_a_id.cmp(&b.body_a_id))
            .then_with(|| a.body_b_id.cmp(&b.body_b_id))
    });

    Ok(SweptCollisionResult {
        drift_duration_seconds: input.drift_duration_seconds,
        candidates,
        caveats: vec![
            "Candidates are computed for one constant-velocity drift segment; gravitational curvature during the segment is not modeled by this detector.".into(),
            "Call after the N-body half-kick and before committing each drift, with a timestep that resolves close encounters.".into(),
            "This detector does not merge, fragment or otherwise modify bodies, and it does not automatically invoke the giant-impact model.".into(),
            "Multiple candidates are geometric pair contacts from the same pre-drift state; simultaneous multi-body collision resolution is not implemented.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(id: &str, x: f64, vx: f64, radius: f64) -> CollisionBody {
        CollisionBody {
            body: NBody {
                id: id.into(),
                mass_kg: 1.0e20,
                position_m: [x, 0.0, 0.0],
                velocity_m_per_second: [vx, 0.0, 0.0],
            },
            physical_radius_m: radius,
        }
    }

    fn input(bodies: Vec<CollisionBody>, duration: f64) -> SweptCollisionInput {
        SweptCollisionInput { bodies, drift_duration_seconds: duration }
    }

    #[test]
    fn collision_detection_accepts_more_than_128_non_overlapping_bodies() {
        let bodies=(0..130).map(|index|body(
            &format!("body-{index}"),index as f64*1.0e7,0.0,1.0
        )).collect();
        let result=detect_swept_collision_candidates(&input(bodies,1.0)).unwrap();
        assert!(result.candidates.is_empty());
    }

    #[test]
    fn detects_head_on_contact_between_separated_endpoints() {
        let result = detect_swept_collision_candidates(&input(
            vec![body("a", -10.0, 2.0, 1.0), body("b", 10.0, -2.0, 1.0)],
            10.0,
        )).unwrap();
        assert_eq!(result.candidates.len(), 1);
        assert!((result.candidates[0].contact_time_seconds - 4.5).abs() < 1e-12);
        assert!((result.candidates[0].relative_speed_m_per_second - 4.0).abs() < 1e-12);
        assert_eq!(result.candidates[0].impact_parameter_fraction, 0.0);
    }

    #[test]
    fn detects_grazing_contact_and_reports_impact_parameter() {
        let mut a = body("a", -5.0, 1.0, 1.0);
        let mut b = body("b", 5.0, -1.0, 1.0);
        a.body.position_m[1] = 1.0;
        b.body.position_m[1] = -1.0;
        let result = detect_swept_collision_candidates(&input(vec![a, b], 10.0)).unwrap();
        assert_eq!(result.candidates.len(), 1);
        assert!(result.candidates[0].impact_parameter_fraction > 0.0);
        assert!(result.candidates[0].impact_parameter_fraction <= 1.0);
    }

    #[test]
    fn returns_no_candidate_for_a_miss_or_receding_pair() {
        let mut miss_a = body("a", -5.0, 1.0, 0.5);
        let mut miss_b = body("b", 5.0, -1.0, 0.5);
        miss_a.body.position_m[1] = 2.0;
        miss_b.body.position_m[1] = -2.0;
        let miss = detect_swept_collision_candidates(&input(vec![miss_a, miss_b], 10.0)).unwrap();
        assert!(miss.candidates.is_empty());
        let receding = detect_swept_collision_candidates(&input(
            vec![body("a", -5.0, -1.0, 1.0), body("b", 5.0, 1.0, 1.0)],
            10.0,
        )).unwrap();
        assert!(receding.candidates.is_empty());
    }

    #[test]
    fn rejects_initial_overlap_and_invalid_radius() {
        let overlap = detect_swept_collision_candidates(&input(
            vec![body("a", 0.0, 0.0, 2.0), body("b", 1.0, 0.0, 2.0)],
            1.0,
        ));
        assert!(overlap.unwrap_err().contains("overlap at the start"));
        let mut invalid = input(vec![body("a", 0.0, 0.0, 1.0), body("b", 5.0, 0.0, 1.0)], 1.0);
        invalid.bodies[0].physical_radius_m = f64::NAN;
        assert!(detect_swept_collision_candidates(&invalid).is_err());
    }

    #[test]
    fn orders_candidates_by_contact_time_then_stable_ids() {
        let result = detect_swept_collision_candidates(&input(
            vec![
                body("z", -10.0, 2.0, 1.0),
                body("b", 10.0, -2.0, 1.0),
                body("a", 0.0, 0.0, 1.0),
            ],
            10.0,
        )).unwrap();
        assert!(result.candidates.windows(2).all(|pair|
            pair[0].contact_time_seconds <= pair[1].contact_time_seconds
        ));
        let repeated = detect_swept_collision_candidates(&input(
            vec![
                body("z", -10.0, 2.0, 1.0),
                body("b", 10.0, -2.0, 1.0),
                body("a", 0.0, 0.0, 1.0),
            ],
            10.0,
        )).unwrap();
        assert_eq!(result, repeated);
    }
}
