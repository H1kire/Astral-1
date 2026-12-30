//! Direct Newtonian N-body gravity using a fixed-step kick-drift-kick leapfrog.
//!
//! This module is deliberately independent from the disk-migration closure.
//! It provides a conservative gravitational integrator foundation; disk forces,
//! collision handling, adaptive stepping and resonance diagnostics are separate
//! future layers. No gravitational softening is applied.

use serde::{Deserialize, Serialize};

const G: f64 = 6.67430e-11;
const MIN_BODIES: usize = 2;
// Bound total pair evaluations so untrusted WASM inputs cannot monopolize the browser.
// The 200M allowance covers rare close-encounter-heavy generated systems.
// Work is still bounded incrementally by pair evaluations for browser/WASM safety.
const MAX_PAIR_EVALUATIONS: u64 = 200_000_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NBody {
    pub id: String,
    pub mass_kg: f64,
    pub position_m: [f64; 3],
    pub velocity_m_per_second: [f64; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NBodyInput {
    pub bodies: Vec<NBody>,
    pub time_step_seconds: f64,
    pub steps: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NBodySnapshot {
    pub elapsed_time_seconds: f64,
    pub steps_completed: u64,
    pub bodies: Vec<NBody>,
    pub initial_energy_j: f64,
    pub final_energy_j: f64,
    pub relative_energy_error: f64,
    pub initial_angular_momentum_kg_m2_per_second: [f64; 3],
    pub final_angular_momentum_kg_m2_per_second: [f64; 3],
    pub initial_linear_momentum_kg_m_per_second: [f64; 3],
    pub final_linear_momentum_kg_m_per_second: [f64; 3],
    pub caveats: Vec<String>,
}

/// Opt-in collision-aware integration. The legacy point-mass API remains unchanged.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionAwareNBodyInput {
    pub bodies: Vec<crate::collision::CollisionBody>,
    pub time_step_seconds: f64,
    pub steps: u64,
}

/// Integration stops at the first geometric contact; no merger/fragmentation is implied.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionAwareNBodyResult {
    pub integration: NBodySnapshot,
    pub first_collision: Option<crate::collision::CollisionCandidate>,
    pub halted_by_collision: bool,
}


fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn subtract(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn validate(input: &NBodyInput) -> Result<(), String> {
    if input.bodies.len() < MIN_BODIES {
        return Err("N-body integration requires at least two bodies.".into());
    }
    if !input.time_step_seconds.is_finite() || input.time_step_seconds <= 0.0 {
        return Err("N-body timestep must be finite and positive.".into());
    }
    if input.steps == 0 || !(input.time_step_seconds * input.steps as f64).is_finite() {
        return Err("N-body step count must be positive and total duration finite.".into());
    }
    let body_count = input.bodies.len() as u64;
    let pair_count = body_count * (body_count - 1) / 2;
    if input.steps > MAX_PAIR_EVALUATIONS / (2 * pair_count) {
        return Err(format!("N-body request exceeds the computational budget of {} pair evaluations.", MAX_PAIR_EVALUATIONS));
    }
    let mut ids = std::collections::HashSet::new();
    for body in &input.bodies {
        if body.id.trim().is_empty() || !ids.insert(body.id.as_str()) {
            return Err("N-body IDs must be non-empty and unique.".into());
        }
        if !body.mass_kg.is_finite() || body.mass_kg <= 0.0 {
            return Err("N-body masses must be finite and positive.".into());
        }
        if body.position_m.iter().chain(body.velocity_m_per_second.iter()).any(|v| !v.is_finite()) {
            return Err("N-body positions and velocities must be finite.".into());
        }
    }
    for i in 0..input.bodies.len() {
        for j in (i + 1)..input.bodies.len() {
            let delta = subtract(input.bodies[j].position_m, input.bodies[i].position_m);
            if dot(delta, delta) <= 0.0 {
                return Err("N-body positions must not coincide; point-mass collisions are singular.".into());
            }
        }
    }
    Ok(())
}

/// Require each fixed step to resolve the fastest pairwise encounter timescale.
/// The minimum predicted separation along the linear drift segment is used so a
/// fast pair cannot pass through periapsis between two endpoint checks.
fn validate_pair_step_resolution(bodies: &[NBody], time_step_seconds: f64) -> Result<(), String> {
    const MAX_STEP_TO_DYNAMICAL_TIME: f64 = 0.05;
    for i in 0..bodies.len() {
        for j in (i + 1)..bodies.len() {
            let delta = subtract(bodies[j].position_m, bodies[i].position_m);
            let relative_velocity = subtract(bodies[j].velocity_m_per_second, bodies[i].velocity_m_per_second);
            let speed_squared = dot(relative_velocity, relative_velocity);
            let closest_time = if time_step_seconds > 0.0 && speed_squared > 0.0 {
                (-dot(delta, relative_velocity) / speed_squared).clamp(0.0, time_step_seconds)
            } else {
                0.0
            };
            let closest_delta = [
                delta[0] + relative_velocity[0] * closest_time,
                delta[1] + relative_velocity[1] * closest_time,
                delta[2] + relative_velocity[2] * closest_time,
            ];
            let closest_distance_squared = dot(closest_delta, closest_delta);
            let pair_mass = bodies[i].mass_kg + bodies[j].mass_kg;
            if !closest_distance_squared.is_finite() || closest_distance_squared <= 0.0 {
                return Err(format!(
                    "N-body pair '{}'/'{}' reaches a singular separation during the timestep; reduce the timestep or add collision handling.",
                    bodies[i].id, bodies[j].id
                ));
            }
            let dynamical_time = (closest_distance_squared.powf(1.5) / (G * pair_mass)).sqrt();
            if !dynamical_time.is_finite() || dynamical_time <= 0.0
                || time_step_seconds > MAX_STEP_TO_DYNAMICAL_TIME * dynamical_time {
                return Err(format!(
                    "N-body timestep is under-resolved for pair '{}'/'{}': step {:.6e} s exceeds 5% of the predicted pair dynamical time {:.6e} s; reduce the timestep.",
                    bodies[i].id, bodies[j].id, time_step_seconds, dynamical_time
                ));
            }
        }
    }
    Ok(())
}

/// Collision-aware counterpart of the point-mass close-approach guard.
/// When the swept detector finds a contact, the relevant minimum separation is
/// the physical contact radius, not the singular point-mass centre crossing.
fn validate_collision_pair_step_resolution(
    bodies: &[NBody],
    physical_radii_m: &[f64],
    time_step_seconds: f64,
) -> Result<(), String> {
    const MAX_STEP_TO_DYNAMICAL_TIME: f64 = 0.05;
    if physical_radii_m.len() != bodies.len() {
        return Err("Collision radii count must match the N-body state.".into());
    }
    for i in 0..bodies.len() {
        if !physical_radii_m[i].is_finite() || physical_radii_m[i] <= 0.0 {
            return Err(format!("Physical radius for '{}' must be finite and positive.", bodies[i].id));
        }
        for j in (i + 1)..bodies.len() {
            let delta = subtract(bodies[j].position_m, bodies[i].position_m);
            let relative_velocity = subtract(
                bodies[j].velocity_m_per_second,
                bodies[i].velocity_m_per_second,
            );
            let speed_squared = dot(relative_velocity, relative_velocity);
            let closest_time = if speed_squared > 0.0 {
                (-dot(delta, relative_velocity) / speed_squared)
                    .clamp(0.0, time_step_seconds)
            } else {
                0.0
            };
            let closest_delta = [
                delta[0] + relative_velocity[0] * closest_time,
                delta[1] + relative_velocity[1] * closest_time,
                delta[2] + relative_velocity[2] * closest_time,
            ];
            let closest_distance_squared = dot(closest_delta, closest_delta);
            let contact_radius = physical_radii_m[i] + physical_radii_m[j];
            let resolved_distance_squared = closest_distance_squared
                .max(contact_radius * contact_radius);
            let pair_mass = bodies[i].mass_kg + bodies[j].mass_kg;
            if !resolved_distance_squared.is_finite() || resolved_distance_squared <= 0.0 {
                return Err(format!(
                    "Collision-aware N-body pair '{}'/'{}' has invalid closest approach.",
                    bodies[i].id, bodies[j].id
                ));
            }
            let dynamical_time = (resolved_distance_squared.powf(1.5)
                / (G * pair_mass)).sqrt();
            if !dynamical_time.is_finite() || dynamical_time <= 0.0
                || time_step_seconds > MAX_STEP_TO_DYNAMICAL_TIME * dynamical_time
            {
                return Err(format!(
                    "Collision-aware N-body timestep is under-resolved for pair '{}'/'{}': step {:.6e} s exceeds 5% of the estimated encounter dynamical time {:.6e} s; reduce the timestep.",
                    bodies[i].id, bodies[j].id, time_step_seconds, dynamical_time
                ));
            }
        }
    }
    Ok(())
}

fn accelerations(bodies: &[NBody]) -> Result<Vec<[f64; 3]>, String> {
    let mut result = vec![[0.0; 3]; bodies.len()];
    for i in 0..bodies.len() {
        for j in (i + 1)..bodies.len() {
            let delta = subtract(bodies[j].position_m, bodies[i].position_m);
            let r2 = dot(delta, delta);
            if !r2.is_finite() || r2 <= 0.0 {
                return Err("N-body integration encountered a singular or invalid separation.".into());
            }
            let inverse_r3 = 1.0 / (r2 * r2.sqrt());
            let scale_i = G * bodies[j].mass_kg * inverse_r3;
            let scale_j = G * bodies[i].mass_kg * inverse_r3;
            for axis in 0..3 {
                result[i][axis] += delta[axis] * scale_i;
                result[j][axis] -= delta[axis] * scale_j;
            }
        }
    }
    if result.iter().flatten().any(|v| !v.is_finite()) {
        return Err("N-body acceleration became non-finite; reduce the timestep or inspect close encounters.".into());
    }
    Ok(result)
}

fn energy(bodies: &[NBody]) -> f64 {
    let kinetic: f64 = bodies.iter().map(|b| 0.5 * b.mass_kg * dot(b.velocity_m_per_second, b.velocity_m_per_second)).sum();
    let mut potential = 0.0;
    for i in 0..bodies.len() {
        for j in (i + 1)..bodies.len() {
            let delta = subtract(bodies[j].position_m, bodies[i].position_m);
            potential -= G * bodies[i].mass_kg * bodies[j].mass_kg / dot(delta, delta).sqrt();
        }
    }
    kinetic + potential
}

fn angular_momentum(bodies: &[NBody]) -> [f64; 3] {
    let mut total = [0.0; 3];
    for body in bodies {
        let momentum = [
            body.mass_kg * body.velocity_m_per_second[0],
            body.mass_kg * body.velocity_m_per_second[1],
            body.mass_kg * body.velocity_m_per_second[2],
        ];
        let value = cross(body.position_m, momentum);
        for axis in 0..3 { total[axis] += value[axis]; }
    }
    total
}

fn linear_momentum(bodies: &[NBody]) -> [f64; 3] {
    let mut total = [0.0; 3];
    for body in bodies {
        for axis in 0..3 {
            total[axis] += body.mass_kg * body.velocity_m_per_second[axis];
        }
    }
    total
}

/// Integrate with the same adaptive kick-drift-kick schedule as the TypeScript
/// encounter solver. The step is recomputed from the tightest current pair time
/// scale before every drift, rather than fixed from the initial configuration.
pub fn integrate_n_body_adaptive(
    initial_bodies: &[NBody],
    duration_seconds: f64,
    maximum_time_step_seconds: f64,
    timestep_safety_factor: f64,
    maximum_substeps: u64,
) -> Result<NBodySnapshot, String> {
    if initial_bodies.len() < MIN_BODIES {
        return Err("Adaptive N-body integration requires at least two bodies.".into());
    }
    for (value, name) in [
        (duration_seconds, "durationSeconds"),
        (maximum_time_step_seconds, "maximumTimeStepSeconds"),
        (timestep_safety_factor, "timestepSafetyFactor"),
    ] {
        if !value.is_finite() || value <= 0.0 {
            return Err(format!("{name} must be finite and positive."));
        }
    }
    if timestep_safety_factor > 0.2 || maximum_substeps == 0 {
        return Err("Adaptive N-body safety factor must be <= 0.2 and maximumSubsteps positive.".into());
    }
    let pair_count = (initial_bodies.len() as u64)
        .saturating_mul(initial_bodies.len() as u64 - 1) / 2;
    // Check the work actually performed, not the caller's upper bound. A large
    // safety ceiling is harmless when the physical adaptive schedule needs only
    // a small number of substeps; the browser budget is enforced incrementally.
    let pair_evaluation_step_budget = MAX_PAIR_EVALUATIONS / (2 * pair_count);
    let mut bodies = initial_bodies.to_vec();
    let initial_energy = energy(&bodies);
    let initial_angular_momentum = angular_momentum(&bodies);
    let initial_linear_momentum = linear_momentum(&bodies);
    let mut elapsed = 0.0_f64;
    let mut steps = 0_u64;
    while elapsed < duration_seconds - (duration_seconds * 1.0e-14).max(1.0e-9) {
        if steps >= maximum_substeps {
            return Err("Encounter integration exceeded maximumSubsteps; shorten the interval or increase the bound.".into());
        }
        if steps >= pair_evaluation_step_budget {
            return Err(format!(
                "Adaptive N-body integration reached its actual pair-evaluation budget after {steps} substeps ({} pair evaluations).",
                steps.saturating_mul(2).saturating_mul(pair_count)
            ));
        }
        let mut dt = maximum_time_step_seconds.min(duration_seconds - elapsed);
        for i in 0..bodies.len() {
            for j in (i + 1)..bodies.len() {
                let delta = subtract(bodies[j].position_m, bodies[i].position_m);
                let distance_squared = dot(delta, delta);
                if !distance_squared.is_finite() || distance_squared <= 0.0 {
                    return Err("Encounter integration encountered coincident point masses.".into());
                }
                let dynamical_time = (distance_squared.powf(1.5)
                    / (G * (bodies[i].mass_kg + bodies[j].mass_kg))).sqrt();
                dt = dt.min(timestep_safety_factor * dynamical_time);
            }
        }
        if !dt.is_finite() || dt <= 0.0 {
            return Err("Adaptive N-body solver produced an invalid timestep.".into());
        }
        let half_dt = 0.5 * dt;
        let a0 = accelerations(&bodies)?;
        for (body, acceleration) in bodies.iter_mut().zip(a0.iter()) {
            for axis in 0..3 {
                body.velocity_m_per_second[axis] += half_dt * acceleration[axis];
                body.position_m[axis] += dt * body.velocity_m_per_second[axis];
            }
        }
        let a1 = accelerations(&bodies)?;
        for (body, acceleration) in bodies.iter_mut().zip(a1.iter()) {
            for axis in 0..3 {
                body.velocity_m_per_second[axis] += half_dt * acceleration[axis];
            }
        }
        if bodies.iter().any(|body| body.position_m.iter()
            .chain(body.velocity_m_per_second.iter()).any(|value| !value.is_finite())) {
            return Err("Adaptive N-body state became non-finite.".into());
        }
        elapsed += dt;
        steps += 1;
    }
    let final_energy = energy(&bodies);
    let relative_energy_error = (final_energy - initial_energy).abs() / initial_energy.abs().max(1.0);
    let final_angular_momentum = angular_momentum(&bodies);
    let final_linear_momentum = linear_momentum(&bodies);
    Ok(NBodySnapshot {
        elapsed_time_seconds: elapsed,
        steps_completed: steps,
        bodies,
        initial_energy_j: initial_energy,
        final_energy_j: final_energy,
        relative_energy_error,
        initial_angular_momentum_kg_m2_per_second: initial_angular_momentum,
        final_angular_momentum_kg_m2_per_second: final_angular_momentum,
        initial_linear_momentum_kg_m_per_second: initial_linear_momentum,
        final_linear_momentum_kg_m_per_second: final_linear_momentum,
        caveats: vec![
            "Adaptive kick-drift-kick leapfrog uses the tightest current pair dynamical timescale at every step; accuracy still depends on the configured safety factor and maximum step.".into(),
            "This integration is isolated Newtonian point-mass gravity; collision mergers, disk forces, relativity and tides are handled by separate stages.".into(),
        ],
    })
}

/// Integrate an isolated Newtonian point-mass system with kick-drift-kick leapfrog.
/// The caller must choose a timestep resolving the shortest orbital/encounter timescale.
pub fn integrate_n_body(input: &NBodyInput) -> Result<NBodySnapshot, String> {
    validate(input)?;
    let mut bodies = input.bodies.clone();
    let initial_energy = energy(&bodies);
    let initial_angular_momentum = angular_momentum(&bodies);
    let initial_linear_momentum = linear_momentum(&bodies);
    let half_dt = 0.5 * input.time_step_seconds;

    for _ in 0..input.steps {
        let a0 = accelerations(&bodies)?;
        for (body, acceleration) in bodies.iter_mut().zip(a0.iter()) {
            for axis in 0..3 {
                body.velocity_m_per_second[axis] += half_dt * acceleration[axis];
            }
        }
        // Check the predicted closest approach over this drift, not only its endpoints.
        validate_pair_step_resolution(&bodies, input.time_step_seconds)?;
        for body in bodies.iter_mut() {
            for axis in 0..3 {
                body.position_m[axis] += input.time_step_seconds * body.velocity_m_per_second[axis];
            }
        }
        let a1 = accelerations(&bodies)?;
        for (body, acceleration) in bodies.iter_mut().zip(a1.iter()) {
            for axis in 0..3 {
                body.velocity_m_per_second[axis] += half_dt * acceleration[axis];
            }
        }
        if bodies.iter().any(|b| b.position_m.iter().chain(b.velocity_m_per_second.iter()).any(|v| !v.is_finite())) {
            return Err("N-body state became non-finite; reduce the timestep.".into());
        }
    }

    let final_energy = energy(&bodies);
    let relative_energy_error = (final_energy - initial_energy).abs() / initial_energy.abs().max(1.0);
    let final_angular_momentum = angular_momentum(&bodies);
    let final_linear_momentum = linear_momentum(&bodies);
    Ok(NBodySnapshot {
        elapsed_time_seconds: input.time_step_seconds * input.steps as f64,
        steps_completed: input.steps,
        bodies,
        initial_energy_j: initial_energy,
        final_energy_j: final_energy,
        relative_energy_error,
        initial_angular_momentum_kg_m2_per_second: initial_angular_momentum,
        final_angular_momentum_kg_m2_per_second: final_angular_momentum,
        initial_linear_momentum_kg_m_per_second: initial_linear_momentum,
        final_linear_momentum_kg_m_per_second: final_linear_momentum,
        caveats: vec![
            "This is an isolated Newtonian point-mass model; no disk forces, relativity, tides, collisions, fragmentation or physical radii are included.".into(),
            "Fixed-step leapfrog is symplectic for the conservative system, but accuracy depends on resolving the shortest orbital and encounter timescales.".into(),
            "A pairwise closest-approach guard checks the predicted linear drift segment and rejects steps above 5% of its estimated pair dynamical time; this is not adaptive stepping and cannot guarantee resolution of arbitrary nonlinear encounters.".into(),
            "This module does not yet predict mean-motion resonance capture; resonant angles and disk-driven migration coupling are future stages.".into(),
        ],
    })
}

/// Integrate N-body gravity while checking physical-radius contacts on every drift.
/// The solver halts at the earliest contact and returns the event for an explicit
/// downstream collision/impact closure. It never silently merges or fragments bodies.
pub fn integrate_n_body_with_collision_detection(
    input: &CollisionAwareNBodyInput,
) -> Result<CollisionAwareNBodyResult, String> {
    let point_input = NBodyInput {
        bodies: input.bodies.iter().map(|item| item.body.clone()).collect(),
        time_step_seconds: input.time_step_seconds,
        steps: input.steps,
    };
    validate(&point_input)?;
    // Validate all radii and initial non-overlap before entering the integration loop.
    crate::collision::detect_swept_collision_candidates(
        &crate::collision::SweptCollisionInput {
            bodies: input.bodies.clone(),
            drift_duration_seconds: input.time_step_seconds,
        },
    )?;

    let mut bodies = point_input.bodies.clone();
    let initial_energy = energy(&bodies);
    let initial_angular_momentum = angular_momentum(&bodies);
    let initial_linear_momentum = linear_momentum(&bodies);
    let half_dt = 0.5 * input.time_step_seconds;
    let mut elapsed = 0.0;
    let mut completed_steps = 0_u64;

    for _ in 0..input.steps {
        let a0 = accelerations(&bodies)?;
        for (body, acceleration) in bodies.iter_mut().zip(a0.iter()) {
            for axis in 0..3 {
                body.velocity_m_per_second[axis] += half_dt * acceleration[axis];
            }
        }
        let collision_bodies = input.bodies.iter().zip(&bodies).map(|(physical, state)| {
            crate::collision::CollisionBody {
                body: state.clone(),
                physical_radius_m: physical.physical_radius_m,
            }
        }).collect();
        let detected = crate::collision::detect_swept_collision_candidates(
            &crate::collision::SweptCollisionInput {
                bodies: collision_bodies,
                drift_duration_seconds: input.time_step_seconds,
            },
        )?;
        validate_collision_pair_step_resolution(
            &bodies,
            &input.bodies.iter().map(|item| item.physical_radius_m).collect::<Vec<_>>(),
            input.time_step_seconds,
        )?;

        if let Some(mut first) = detected.candidates.first().cloned() {
            // Advance every body to the same event time using the drift's
            // half-step velocity, then re-center velocity to the contact instant.
            for body in bodies.iter_mut() {
                for axis in 0..3 {
                    body.position_m[axis] += first.contact_time_seconds
                        * body.velocity_m_per_second[axis];
                }
            }
            let contact_accelerations = accelerations(&bodies)?;
            let recenter_offset = first.contact_time_seconds - half_dt;
            for (body, acceleration) in bodies.iter_mut().zip(contact_accelerations.iter()) {
                for axis in 0..3 {
                    body.velocity_m_per_second[axis] += recenter_offset * acceleration[axis];
                }
            }
            if bodies.iter().any(|body| body.position_m.iter()
                .chain(body.velocity_m_per_second.iter()).any(|value| !value.is_finite()))
            {
                return Err("Collision contact state became non-finite during velocity re-centering.".into());
            }
            let body_a = bodies.iter().find(|body| body.id == first.body_a_id)
                .ok_or_else(|| "Collision body A disappeared during event re-centering.".to_string())?;
            let body_b = bodies.iter().find(|body| body.id == first.body_b_id)
                .ok_or_else(|| "Collision body B disappeared during event re-centering.".to_string())?;
            let relative_velocity = subtract(body_b.velocity_m_per_second, body_a.velocity_m_per_second);
            first.relative_speed_m_per_second = dot(relative_velocity, relative_velocity).sqrt();
            if !first.relative_speed_m_per_second.is_finite() {
                return Err("Re-centered collision relative speed became non-finite.".into());
            }

            elapsed += first.contact_time_seconds;
            let final_energy = energy(&bodies);
            let final_angular_momentum = angular_momentum(&bodies);
            let final_linear_momentum = linear_momentum(&bodies);
            let mut caveats = vec![
                "Integration halted at the earliest swept-sphere contact; no post-impact dynamics are simulated.".into(),
                "Positions are advanced to the common contact time; velocities are re-centered from leapfrog half-step to the event instant using the instantaneous Newtonian acceleration at the contact geometry.".into(),
                "The event-time velocity correction is a local second-order leapfrog re-centering approximation; it is not a resolved finite-duration collision or a post-impact velocity.".into(),
                "The detector assumes constant velocity during each drift segment; gravitational curvature within the segment is approximated and timestep resolution remains essential.".into(),
                "The event is not automatically passed to the giant-impact closure: disruption energy, material density and orbital context must be supplied explicitly.".into(),
            ];
            caveats.extend(detected.caveats);
            return Ok(CollisionAwareNBodyResult {
                integration: NBodySnapshot {
                    elapsed_time_seconds: elapsed,
                    steps_completed: completed_steps,
                    bodies,
                    initial_energy_j: initial_energy,
                    final_energy_j: final_energy,
                    relative_energy_error: (final_energy - initial_energy).abs()
                        / initial_energy.abs().max(1.0),
                    initial_angular_momentum_kg_m2_per_second: initial_angular_momentum,
                    final_angular_momentum_kg_m2_per_second: final_angular_momentum,
                    initial_linear_momentum_kg_m_per_second: initial_linear_momentum,
                    final_linear_momentum_kg_m_per_second: final_linear_momentum,
                    caveats,
                },
                first_collision: Some(first),
                halted_by_collision: true,
            });
        }

        for body in bodies.iter_mut() {
            for axis in 0..3 {
                body.position_m[axis] += input.time_step_seconds
                    * body.velocity_m_per_second[axis];
            }
        }
        let a1 = accelerations(&bodies)?;
        for (body, acceleration) in bodies.iter_mut().zip(a1.iter()) {
            for axis in 0..3 {
                body.velocity_m_per_second[axis] += half_dt * acceleration[axis];
            }
        }
        if bodies.iter().any(|body| body.position_m.iter()
            .chain(body.velocity_m_per_second.iter()).any(|value| !value.is_finite()))
        {
            return Err("Collision-aware N-body state became non-finite; reduce the timestep.".into());
        }
        elapsed += input.time_step_seconds;
        completed_steps += 1;
    }

    let final_energy = energy(&bodies);
    let final_angular_momentum = angular_momentum(&bodies);
    let final_linear_momentum = linear_momentum(&bodies);
    Ok(CollisionAwareNBodyResult {
        integration: NBodySnapshot {
            elapsed_time_seconds: elapsed,
            steps_completed: completed_steps,
            bodies,
            initial_energy_j: initial_energy,
            final_energy_j: final_energy,
            relative_energy_error: (final_energy - initial_energy).abs()
                / initial_energy.abs().max(1.0),
            initial_angular_momentum_kg_m2_per_second: initial_angular_momentum,
            final_angular_momentum_kg_m2_per_second: final_angular_momentum,
            initial_linear_momentum_kg_m_per_second: initial_linear_momentum,
            final_linear_momentum_kg_m_per_second: final_linear_momentum,
            caveats: vec![
                "Collision-aware N-body integration completed without geometric contact.".into(),
                "Physical radii are used only for contact detection; the solver does not include tides, deformation, fragmentation or collision impulses.".into(),
                "Fixed-step leapfrog accuracy depends on resolving the shortest orbital and encounter timescales.".into(),
            ],
        },
        first_collision: None,
        halted_by_collision: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn circular_binary() -> NBodyInput {
        let m: f64 = 1.0e24;
        let separation: f64 = 1.0e7;
        let omega = (G * (2.0 * m) / separation.powi(3)).sqrt();
        let period = 2.0 * std::f64::consts::PI / omega;
        NBodyInput {
            bodies: vec![
                NBody {
                    id: "primary".into(), mass_kg: m,
                    position_m: [-0.5 * separation, 0.0, 0.0],
                    velocity_m_per_second: [0.0, -0.5 * omega * separation, 0.0],
                },
                NBody {
                    id: "secondary".into(), mass_kg: m,
                    position_m: [0.5 * separation, 0.0, 0.0],
                    velocity_m_per_second: [0.0, 0.5 * omega * separation, 0.0],
                },
            ],
            time_step_seconds: period / 1000.0,
            steps: 10000,
        }
    }

    #[test]
    fn collision_aware_integrator_stops_at_first_contact_inside_drift() {
        let input = CollisionAwareNBodyInput {
            bodies: vec![
                crate::collision::CollisionBody {
                    body: NBody {
                        id: "left".into(), mass_kg: 1.0,
                        position_m: [-10.0, 0.0, 0.0],
                        velocity_m_per_second: [2.0, 0.0, 0.0],
                    },
                    physical_radius_m: 1.0,
                },
                crate::collision::CollisionBody {
                    body: NBody {
                        id: "right".into(), mass_kg: 1.0,
                        position_m: [10.0, 0.0, 0.0],
                        velocity_m_per_second: [-2.0, 0.0, 0.0],
                    },
                    physical_radius_m: 1.0,
                },
            ],
            time_step_seconds: 10.0,
            steps: 4,
        };
        let result = integrate_n_body_with_collision_detection(&input).unwrap();
        assert!(result.halted_by_collision);
        let event = result.first_collision.unwrap();
        assert!((event.contact_time_seconds - 4.5).abs() < 1e-8);
        assert!((result.integration.elapsed_time_seconds - 4.5).abs() < 1e-8);
        assert_eq!(result.integration.steps_completed, 0);
        let separation = result.integration.bodies[1].position_m[0]
            - result.integration.bodies[0].position_m[0];
        assert!((separation - 2.0).abs() < 1e-8);
    }

    #[test]
    fn collision_aware_integrator_recenters_velocities_at_contact_time() {
        let input = CollisionAwareNBodyInput {
            bodies: vec![
                crate::collision::CollisionBody {
                    body: NBody {
                        id: "left".into(), mass_kg: 1.0,
                        position_m: [-10.0, 0.0, 0.0],
                        velocity_m_per_second: [2.0, 0.0, 0.0],
                    },
                    physical_radius_m: 1.0,
                },
                crate::collision::CollisionBody {
                    body: NBody {
                        id: "right".into(), mass_kg: 1.0,
                        position_m: [10.0, 0.0, 0.0],
                        velocity_m_per_second: [-2.0, 0.0, 0.0],
                    },
                    physical_radius_m: 1.0,
                },
            ],
            time_step_seconds: 10.0,
            steps: 1,
        };
        let result = integrate_n_body_with_collision_detection(&input).unwrap();
        let event = result.first_collision.as_ref().unwrap();
        let contact_bodies = &result.integration.bodies;
        let contact_accelerations = accelerations(contact_bodies).unwrap();
        let expected_left_velocity = 2.0
            + 0.5 * input.time_step_seconds * G / 400.0
            + (event.contact_time_seconds - 0.5 * input.time_step_seconds)
                * contact_accelerations[0][0];
        assert!((contact_bodies[0].velocity_m_per_second[0] - expected_left_velocity).abs()
            < 1e-14);
        let relative_speed = (contact_bodies[1].velocity_m_per_second[0]
            - contact_bodies[0].velocity_m_per_second[0]).abs();
        assert!((event.relative_speed_m_per_second - relative_speed).abs() < 1e-12);
        assert!(contact_bodies[0].velocity_m_per_second[0] < 2.0);
    }

    #[test]
    fn collision_aware_integrator_completes_without_contact() {
        let input = CollisionAwareNBodyInput {
            bodies: vec![
                crate::collision::CollisionBody {
                    body: NBody {
                        id: "a".into(), mass_kg: 1.0,
                        position_m: [-5.0, 0.0, 0.0],
                        velocity_m_per_second: [0.0, 0.0, 0.0],
                    },
                    physical_radius_m: 0.5,
                },
                crate::collision::CollisionBody {
                    body: NBody {
                        id: "b".into(), mass_kg: 1.0,
                        position_m: [5.0, 0.0, 0.0],
                        velocity_m_per_second: [0.0, 0.0, 0.0],
                    },
                    physical_radius_m: 0.5,
                },
            ],
            time_step_seconds: 1.0,
            steps: 3,
        };
        let result = integrate_n_body_with_collision_detection(&input).unwrap();
        assert!(!result.halted_by_collision);
        assert!(result.first_collision.is_none());
        assert_eq!(result.integration.steps_completed, 3);
        assert!((result.integration.elapsed_time_seconds - 3.0).abs() < 1e-12);
    }

    #[test]
    fn circular_binary_returns_near_initial_phase_after_ten_periods() {
        let input = circular_binary();
        let initial = input.bodies[1].position_m;
        let result = integrate_n_body(&input).unwrap();
        let final_position = result.bodies[1].position_m;
        let separation = (initial[0] * initial[0] + initial[1] * initial[1]).sqrt();
        let error = ((final_position[0] - initial[0]).powi(2) + (final_position[1] - initial[1]).powi(2)).sqrt() / separation;
        assert!(error < 2e-3, "relative phase/position error {error}");
    }

    #[test]
    fn leapfrog_orbit_error_converges_when_timestep_is_halved() {
        let base = circular_binary();
        let separation = 1.0e7_f64;
        let omega = (G * (2.0e24) / separation.powi(3)).sqrt();
        let period = 2.0 * std::f64::consts::PI / omega;
        let initial = base.bodies[1].position_m;
        let relative_position_error = |input: &NBodyInput| {
            let result = integrate_n_body(input).unwrap();
            let final_position = result.bodies[1].position_m;
            let distance = ((final_position[0] - initial[0]).powi(2)
                + (final_position[1] - initial[1]).powi(2)
                + (final_position[2] - initial[2]).powi(2)).sqrt();
            distance / separation
        };

        // Both runs cover exactly ten binary periods; only temporal resolution changes.
        let mut coarse = base.clone();
        coarse.time_step_seconds = period / 250.0;
        coarse.steps = 2_500;
        let mut fine = base;
        fine.time_step_seconds = period / 500.0;
        fine.steps = 5_000;

        let coarse_error = relative_position_error(&coarse);
        let fine_error = relative_position_error(&fine);
        assert!(coarse_error.is_finite() && fine_error.is_finite());
        assert!(
            fine_error < coarse_error * 0.4,
            "halving timestep should substantially reduce phase error: coarse={coarse_error}, fine={fine_error}"
        );
    }

    #[test]
    fn leapfrog_controls_energy_and_angular_momentum_drift() {
        let result = integrate_n_body(&circular_binary()).unwrap();
        assert!(result.relative_energy_error < 1e-4, "energy error {}", result.relative_energy_error);
        let l0 = result.initial_angular_momentum_kg_m2_per_second;
        let l1 = result.final_angular_momentum_kg_m2_per_second;
        let l_error = ((l1[0]-l0[0]).powi(2)+(l1[1]-l0[1]).powi(2)+(l1[2]-l0[2]).powi(2)).sqrt()
            / (l0[0]*l0[0]+l0[1]*l0[1]+l0[2]*l0[2]).sqrt();
        assert!(l_error < 1e-10, "angular momentum error {l_error}");
    }

    #[test]
    fn isolated_gravity_preserves_total_linear_momentum() {
        let result = integrate_n_body(&circular_binary()).unwrap();
        let p0 = result.initial_linear_momentum_kg_m_per_second;
        let p1 = result.final_linear_momentum_kg_m_per_second;
        for axis in 0..3 { assert!((p1[axis] - p0[axis]).abs() < 1e8); }
    }

    fn three_body_planetary_system() -> NBodyInput {
        let star_mass = 1.98847e30;
        let inner_mass = 5.972e24;
        let outer_mass = 8.0e24;
        let inner_radius = 1.495978707e11;
        let outer_radius = 1.8 * inner_radius;
        let inner_speed = (G * star_mass / inner_radius).sqrt();
        let outer_speed = (G * star_mass / outer_radius).sqrt();
        let star_velocity_y = -(inner_mass * inner_speed + outer_mass * outer_speed) / star_mass;
        NBodyInput {
            bodies: vec![
                NBody {
                    id: "star".into(),
                    mass_kg: star_mass,
                    position_m: [0.0, 0.0, 0.0],
                    velocity_m_per_second: [0.0, star_velocity_y, 0.0],
                },
                NBody {
                    id: "inner-planet".into(),
                    mass_kg: inner_mass,
                    position_m: [inner_radius, 0.0, 0.0],
                    velocity_m_per_second: [0.0, inner_speed, 0.0],
                },
                NBody {
                    id: "outer-planet".into(),
                    mass_kg: outer_mass,
                    position_m: [outer_radius, 0.0, 0.0],
                    velocity_m_per_second: [0.0, outer_speed, 0.0],
                },
            ],
            time_step_seconds: 86_400.0,
            steps: 365 * 5,
        }
    }

    #[test]
    fn hierarchical_three_body_system_remains_finite_and_conservative() {
        let input = three_body_planetary_system();
        let result = integrate_n_body(&input).unwrap();
        assert_eq!(result.steps_completed, input.steps);
        assert!(result.bodies.iter().all(|body|
            body.position_m.iter().chain(body.velocity_m_per_second.iter()).all(|value| value.is_finite())
        ));
        assert!(result.relative_energy_error < 2e-5, "three-body energy error {}", result.relative_energy_error);

        let inner_radius = result.bodies[1].position_m.iter().map(|value| value * value).sum::<f64>().sqrt();
        let outer_radius = result.bodies[2].position_m.iter().map(|value| value * value).sum::<f64>().sqrt();
        let au = 1.495978707e11;
        assert!((0.9 * au..1.1 * au).contains(&inner_radius), "inner orbital radius {inner_radius}");
        assert!((1.6 * au..2.0 * au).contains(&outer_radius), "outer orbital radius {outer_radius}");

        let p0 = result.initial_linear_momentum_kg_m_per_second;
        let p1 = result.final_linear_momentum_kg_m_per_second;
        // The system is initialized in its barycentric frame, so net P is nearly
        // zero and is a poor normalization scale. Normalize drift by the sum
        // of individual momentum magnitudes instead.
        let momentum_scale: f64 = input.bodies.iter().map(|body| {
            body.mass_kg * dot(body.velocity_m_per_second, body.velocity_m_per_second).sqrt()
        }).sum();
        let p_error = (p1.iter().zip(p0.iter()).map(|(a, b)| (a - b).powi(2)).sum::<f64>()).sqrt()
            / momentum_scale.max(1.0);
        assert!(p_error < 1e-10, "three-body linear momentum error {p_error}");
    }

    #[test]
    fn hierarchical_three_body_solution_converges_when_timestep_is_halved() {
        let base = three_body_planetary_system();
        let au = 1.495978707e11;
        let duration_seconds = 4.0 * 365.0 * 86_400.0;

        let integrate_at_resolution = |time_step_seconds: f64| {
            let mut input = base.clone();
            input.time_step_seconds = time_step_seconds;
            input.steps = (duration_seconds / time_step_seconds).round() as u64;
            integrate_n_body(&input).unwrap()
        };

        // Use a finer run as a numerical reference; all runs cover the same duration.
        let coarse = integrate_at_resolution(2.0 * 86_400.0);
        let fine = integrate_at_resolution(86_400.0);
        let reference = integrate_at_resolution(43_200.0);

        let normalized_planet_position_error = |result: &NBodySnapshot| {
            (1..=2)
                .map(|index| {
                    let delta = subtract(
                        result.bodies[index].position_m,
                        reference.bodies[index].position_m,
                    );
                    dot(delta, delta).sqrt() / au
                })
                .fold(0.0_f64, f64::max)
        };

        let coarse_error = normalized_planet_position_error(&coarse);
        let fine_error = normalized_planet_position_error(&fine);
        assert!(coarse_error.is_finite() && fine_error.is_finite());
        assert!(
            fine_error < coarse_error * 0.5,
            "halving the timestep should reduce hierarchical three-body position error: coarse={coarse_error}, fine={fine_error}"
        );
    }

    #[test]
    fn direct_n_body_accepts_more_than_128_bodies_within_pair_budget() {
        let bodies = (0..130).map(|index| NBody {
            id: format!("body-{index}"),
            mass_kg: 1.0e12,
            position_m: [index as f64 * 1.0e7, 0.0, 0.0],
            velocity_m_per_second: [0.0, index as f64 * 1.0e-3, 0.0],
        }).collect::<Vec<_>>();
        let result = integrate_n_body(&NBodyInput {
            bodies,
            time_step_seconds: 1.0,
            steps: 1,
        }).unwrap();
        assert_eq!(result.bodies.len(), 130);
        assert_eq!(result.steps_completed, 1);
        let adaptive = integrate_n_body_adaptive(
            &result.bodies, 1.0, 1.0, 0.05, 10,
        ).unwrap();
        assert_eq!(adaptive.bodies.len(), 130);
        assert!(adaptive.steps_completed > 0);
    }

    #[test]
    fn rejects_requests_over_the_pair_evaluation_budget() {
        let mut input = three_body_planetary_system();
        let pair_count = (input.bodies.len() * (input.bodies.len() - 1) / 2) as u64;
        input.steps = MAX_PAIR_EVALUATIONS / (2 * pair_count) + 1;
        assert!(integrate_n_body(&input).unwrap_err().contains("computational budget"));
    }

    #[test]
    fn detects_a_close_approach_inside_the_drift_even_when_endpoints_are_separated() {
        let input = NBodyInput {
            bodies: vec![
                NBody {
                    id: "incoming-a".into(), mass_kg: 1.0e20,
                    position_m: [-1.0e7, 0.0, 0.0],
                    velocity_m_per_second: [1.0e5, 0.0, 0.0],
                },
                NBody {
                    id: "incoming-b".into(), mass_kg: 1.0e20,
                    position_m: [1.0e7, 0.0, 0.0],
                    velocity_m_per_second: [-1.0e5, 0.0, 0.0],
                },
            ],
            time_step_seconds: 200.0,
            steps: 1,
        };
        let error = integrate_n_body(&input).unwrap_err();
        assert!(error.contains("singular separation"), "unexpected error: {error}");
    }

    #[test]
    fn rejects_a_fixed_step_that_does_not_resolve_pair_dynamical_time() {
        let mut input = circular_binary();
        let separation = 1.0e7_f64;
        let omega = (G * (2.0e24) / separation.powi(3)).sqrt();
        let period = 2.0 * std::f64::consts::PI / omega;
        input.time_step_seconds = period / 40.0;
        input.steps = 1;
        let error = integrate_n_body(&input).unwrap_err();
        assert!(error.contains("under-resolved"), "unexpected error: {error}");
    }

    #[test]
    fn rejects_coincident_point_masses_and_duplicate_ids() {
        let mut input = circular_binary();
        input.bodies[1].position_m = input.bodies[0].position_m;
        assert!(integrate_n_body(&input).is_err());
        let mut input = circular_binary();
        input.bodies[1].id = input.bodies[0].id.clone();
        assert!(integrate_n_body(&input).is_err());
    }

    #[test]
    fn rejects_invalid_timestep_and_non_finite_state() {
        let mut input = circular_binary();
        input.time_step_seconds = 0.0;
        assert!(integrate_n_body(&input).is_err());
        let mut input = circular_binary();
        input.bodies[0].velocity_m_per_second[0] = f64::NAN;
        assert!(integrate_n_body(&input).is_err());
    }
}
