//! Deterministic one-way hand-off from disk-migrated bodies to direct N-body gravity.
//!
//! Orbital phases use the TypeScript-compatible FNV-1a hash of seed + body ID.
//! This preserves exact deterministic phase assignment across the reference and
//! Rust engines; the angles remain an explicit initial-condition convention, not
//! phase information predicted by the secular migration solver.
use serde::Serialize;

use crate::n_body::{integrate_n_body, NBodySnapshot};
use crate::orbital_migration::MigrationSnapshot;
use crate::orbital_state::{build_barycentric_initial_state, NBodyInitialState, OrbitalElementsInput};

const TAU: f64 = 2.0 * std::f64::consts::PI;
const SECONDS_PER_YEAR: f64 = 365.25 * 86_400.0;
const MAX_PAIR_EVALUATIONS: u64 = 20_000_000;
const MIN_STEPS_PER_ORBIT_FOR_PAIR_GUARD: u32 = 128;
const MAX_STEP_TO_PAIR_DYNAMICAL_TIME: f64 = 0.04;
const G: f64 = 6.67430e-11;

fn phase_for(seed: &str, id: &str) -> f64 {
    let mut hash = 2_166_136_261_u32;
    for byte in format!("{seed}|{id}").bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(16_777_619);
    }
    (hash as f64 / 4_294_967_296.0) * TAU
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationNBodyResult {
    pub orbital_elements: Vec<OrbitalElementsInput>,
    pub initial_state: NBodyInitialState,
    pub integration: NBodySnapshot,
    pub time_step_seconds: f64,
    pub minimum_pair_dynamical_time_seconds: f64,
    pub pair_guard_time_step_limit_seconds: f64,
    pub limiting_pair_ids: Vec<String>,
    pub requested_duration_seconds: f64,
    pub steps_per_shortest_orbit: u32,
    pub caveats: Vec<String>,
}

/// Initialize phases with the TypeScript FNV-1a per-body convention, then integrate.
/// Mean anomaly uses seed|bodyId; node and periapsis use seed|bodyId-node/periapsis.
pub fn integrate_migrated_system(
    migration: &MigrationSnapshot,
    star_id: &str,
    stellar_mass_kg: f64,
    master_seed: &str,
    duration_seconds: f64,
    maximum_time_step_seconds: f64,
    steps_per_shortest_orbit: u32,
) -> Result<MigrationNBodyResult, String> {
    if migration.bodies.is_empty() || migration.bodies.len() > 127 {
        return Err("Migration-to-N-body hand-off requires 1..=127 migrated planets.".into());
    }
    if star_id.trim().is_empty() || !stellar_mass_kg.is_finite() || stellar_mass_kg <= 0.0 {
        return Err("N-body hand-off requires a non-empty star ID and positive finite stellar mass.".into());
    }
    if !duration_seconds.is_finite() || duration_seconds <= 0.0
        || !maximum_time_step_seconds.is_finite() || maximum_time_step_seconds <= 0.0
        || !(MIN_STEPS_PER_ORBIT_FOR_PAIR_GUARD..=10_000).contains(&steps_per_shortest_orbit) {
        return Err(format!(
            "N-body duration/timestep must be positive and stepsPerShortestOrbit must be in [{MIN_STEPS_PER_ORBIT_FOR_PAIR_GUARD}, 10000] to satisfy the fixed-step pair-resolution guard."
        ));
    }

    let mut orbital_elements = Vec::with_capacity(migration.bodies.len());
    let mut shortest_period = f64::INFINITY;
    for body in &migration.bodies {
        if !body.semi_major_axis_m.is_finite() || body.semi_major_axis_m <= 0.0
            || !body.mass_kg.is_finite() || body.mass_kg <= 0.0
            || !body.eccentricity.is_finite() || !(0.0..1.0).contains(&body.eccentricity)
            || !body.inclination_rad.is_finite() || !(0.0..=std::f64::consts::PI).contains(&body.inclination_rad) {
            return Err(format!("Migrated body '{}' has invalid orbital elements.", body.id));
        }
        let mean_motion = (6.67430e-11 * (stellar_mass_kg + body.mass_kg)
            / body.semi_major_axis_m.powi(3)).sqrt();
        let period = TAU / mean_motion;
        if !period.is_finite() || period <= 0.0 {
            return Err(format!("Could not calculate orbital period for migrated body '{}'.", body.id));
        }
        shortest_period = shortest_period.min(period);
        orbital_elements.push(OrbitalElementsInput {
            id: body.id.clone(),
            mass_kg: body.mass_kg,
            semi_major_axis_m: body.semi_major_axis_m,
            eccentricity: body.eccentricity,
            inclination_rad: body.inclination_rad,
            longitude_ascending_node_rad: phase_for(master_seed, &format!("{}-node", body.id)),
            argument_periapsis_rad: phase_for(master_seed, &format!("{}-periapsis", body.id)),
            mean_anomaly_rad: phase_for(master_seed, &body.id),
        });
    }

    let initial_state = build_barycentric_initial_state(star_id, stellar_mass_kg, &orbital_elements)?;
    let mut minimum_pair_dynamical_time_seconds = f64::INFINITY;
    let mut limiting_pair_ids = Vec::new();
    for i in 0..initial_state.bodies.len() {
        for j in (i + 1)..initial_state.bodies.len() {
            let a = &initial_state.bodies[i];
            let b = &initial_state.bodies[j];
            let distance_squared = (0..3)
                .map(|axis| (b.position_m[axis] - a.position_m[axis]).powi(2))
                .sum::<f64>();
            let dynamical_time = (distance_squared.powf(1.5)
                / (G * (a.mass_kg + b.mass_kg))).sqrt();
            if !dynamical_time.is_finite() || dynamical_time <= 0.0 {
                return Err(format!(
                    "Could not estimate the initial pair dynamical time for '{}'/'{}'.",
                    a.id, b.id
                ));
            }
            if dynamical_time < minimum_pair_dynamical_time_seconds {
                minimum_pair_dynamical_time_seconds = dynamical_time;
                limiting_pair_ids.clear();
                limiting_pair_ids.push(a.id.clone());
                limiting_pair_ids.push(b.id.clone());
            }
        }
    }
    let pair_guard_time_step_limit_seconds =
        MAX_STEP_TO_PAIR_DYNAMICAL_TIME * minimum_pair_dynamical_time_seconds;
    let orbital_resolution_seconds = shortest_period / steps_per_shortest_orbit as f64;
    let target_time_step = maximum_time_step_seconds
        .min(orbital_resolution_seconds)
        .min(pair_guard_time_step_limit_seconds);
    let steps_f64 = (duration_seconds / target_time_step).ceil().max(1.0);
    let body_count = migration.bodies.len() as u64 + 1;
    let pair_count = body_count * (body_count - 1) / 2;
    let maximum_steps = MAX_PAIR_EVALUATIONS / (2 * pair_count);
    if !steps_f64.is_finite() || steps_f64 > maximum_steps as f64 || steps_f64 > u64::MAX as f64 {
        return Err(format!(
            "N-body integration needs {steps_f64:.0} steps, exceeding the configured computational budget of {maximum_steps} steps for {} bodies; shorten encounter duration or reduce system size.",
            body_count
        ));
    }
    let steps = steps_f64 as u64;
    // Use an exact partition of the requested duration while never exceeding the target step.
    let time_step_seconds = duration_seconds / steps as f64;
    let integration = integrate_n_body(&crate::n_body::NBodyInput {
        bodies: initial_state.bodies.clone(),
        time_step_seconds,
        steps,
    })?;

    Ok(MigrationNBodyResult {
        orbital_elements,
        initial_state,
        integration,
        time_step_seconds,
        minimum_pair_dynamical_time_seconds,
        pair_guard_time_step_limit_seconds,
        limiting_pair_ids,
        requested_duration_seconds: duration_seconds,
        steps_per_shortest_orbit,
        caveats: vec![
            "Orbital phases use TypeScript-compatible FNV-1a hashes of the master seed and body IDs; they are deterministic initial conditions, not phases predicted by migration or resonance dynamics.".into(),
            "This is a one-way migration-to-N-body hand-off. N-body changes do not feed back into disk migration or disk evolution.".into(),
            "The N-body solver is isolated Newtonian point-mass leapfrog without collisions, physical radii, gravitational softening, adaptive timesteps, relativity or tides.".into(),
            "The hand-off preflights the initial pair dynamical timescale and limits the fixed timestep to 4% of the tightest initial pair timescale, leaving margin below the runtime 5% closest-approach guard because later encounters can become tighter.".into(),
            format!("Orbital phase stream: migration-nbody-orbital-phases-v1; master seed is supplied by the formation request."),
            format!("Reference period scale: {:.6} years; configured resolution: {} steps per shortest orbit.", shortest_period / SECONDS_PER_YEAR, steps_per_shortest_orbit),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::orbital_migration::MigratedBody;

    fn migration_fixture() -> MigrationSnapshot {
        MigrationSnapshot {
            elapsed_time_seconds: 1.0e13,
            substep_count: 128,
            bodies: vec![
                MigratedBody {
                    id: "inner".into(), mass_kg: 5.972e24,
                    initial_semi_major_axis_m: 1.0 * 1.495978707e11,
                    semi_major_axis_m: 0.95 * 1.495978707e11,
                    eccentricity: 0.015, inclination_rad: 0.002,
                    migration_regime: "type-I".into(), migration_timescale_seconds: 1.0e12,
                    migration_rate_m_per_second: -1.0, gap_opening_parameter: 12.0,
                },
                MigratedBody {
                    id: "outer".into(), mass_kg: 8.0e24,
                    initial_semi_major_axis_m: 1.8 * 1.495978707e11,
                    semi_major_axis_m: 1.72 * 1.495978707e11,
                    eccentricity: 0.025, inclination_rad: 0.006,
                    migration_regime: "type-I".into(), migration_timescale_seconds: 1.0e12,
                    migration_rate_m_per_second: -0.8, gap_opening_parameter: 9.0,
                },
            ],
            initial_orbital_angular_momentum_kg_m2_per_second: 0.0,
            final_orbital_angular_momentum_kg_m2_per_second: 0.0,
            gas_disk_mass_kg: 0.0,
            resonance_captures: Vec::new(),
            active_resonances: Vec::new(),
            resonance_projection_angular_momentum_error_kg_m2_per_second: 0.0,
            caveats: Vec::new(),
        }
    }

    #[test]
    fn migration_handoff_is_deterministic_and_conserves_isolated_nbody_invariants() {
        let migration = migration_fixture();
        let first = integrate_migrated_system(
            &migration, "star", 1.98847e30, "migration-nbody-test", 90.0 * 86_400.0,
            86_400.0, 512,
        ).unwrap();
        let repeated = integrate_migrated_system(
            &migration, "star", 1.98847e30, "migration-nbody-test", 90.0 * 86_400.0,
            86_400.0, 512,
        ).unwrap();
        assert_eq!(first.orbital_elements, repeated.orbital_elements);
        assert_eq!(first.integration.bodies, repeated.integration.bodies);
        assert!(first.integration.steps_completed > 0);
        assert!((first.integration.elapsed_time_seconds - 90.0 * 86_400.0).abs() < 1e-6);
        assert!(first.integration.relative_energy_error < 2.0e-5,
            "energy drift {}", first.integration.relative_energy_error);

        let l0 = first.integration.initial_angular_momentum_kg_m2_per_second;
        let l1 = first.integration.final_angular_momentum_kg_m2_per_second;
        let l_scale = (l0.iter().map(|v| v * v).sum::<f64>()).sqrt();
        let l_error = (l1.iter().zip(l0.iter()).map(|(a,b)| (a-b).powi(2)).sum::<f64>()).sqrt() / l_scale;
        assert!(l_error < 1.0e-10, "angular momentum drift {l_error}");

        let p0 = first.integration.initial_linear_momentum_kg_m_per_second;
        let p1 = first.integration.final_linear_momentum_kg_m_per_second;
        let p_scale: f64 = first.initial_state.bodies.iter().map(|body| {
            body.mass_kg * body.velocity_m_per_second.iter().map(|v| v*v).sum::<f64>().sqrt()
        }).sum();
        let p_error = (p1.iter().zip(p0.iter()).map(|(a,b)| (a-b).powi(2)).sum::<f64>()).sqrt() / p_scale;
        assert!(p_error < 1.0e-10, "linear momentum drift {p_error}");
    }

    #[test]
    fn different_master_seeds_change_phases_but_not_migrated_orbit_geometry() {
        let migration = migration_fixture();
        let first = integrate_migrated_system(
            &migration, "star", 1.98847e30, "phase-seed-a", 10.0 * 86_400.0, 86_400.0, 128,
        ).unwrap();
        let second = integrate_migrated_system(
            &migration, "star", 1.98847e30, "phase-seed-b", 10.0 * 86_400.0, 86_400.0, 128,
        ).unwrap();
        assert_ne!(first.orbital_elements[0].mean_anomaly_rad, second.orbital_elements[0].mean_anomaly_rad);
        for (a,b) in first.orbital_elements.iter().zip(second.orbital_elements.iter()) {
            assert_eq!(a.semi_major_axis_m, b.semi_major_axis_m);
            assert_eq!(a.mass_kg, b.mass_kg);
            assert_eq!(a.eccentricity, b.eccentricity);
        }
    }

    #[test]
    fn migration_handoff_position_error_converges_with_orbital_resolution() {
        let migration = migration_fixture();
        let run = |resolution| integrate_migrated_system(
            &migration, "star", 1.98847e30, "handoff-convergence", 90.0 * 86_400.0,
            10.0 * 86_400.0, resolution,
        ).unwrap();
        let coarse = run(256);
        let fine = run(512);
        let reference = run(1024);
        let au = 1.495978707e11;
        let error = |candidate: &MigrationNBodyResult| {
            candidate.integration.bodies.iter().zip(reference.integration.bodies.iter())
                .map(|(a, b)| {
                    let dx = a.position_m[0] - b.position_m[0];
                    let dy = a.position_m[1] - b.position_m[1];
                    let dz = a.position_m[2] - b.position_m[2];
                    (dx * dx + dy * dy + dz * dz).sqrt() / au
                })
                .fold(0.0_f64, f64::max)
        };
        let coarse_error = error(&coarse);
        let fine_error = error(&fine);
        assert!(coarse_error.is_finite() && fine_error.is_finite());
        assert!(fine_error < coarse_error * 0.6,
            "migration-to-N-body handoff should converge as orbital resolution increases: coarse={coarse_error}, fine={fine_error}");
        assert_eq!(coarse.integration.elapsed_time_seconds, fine.integration.elapsed_time_seconds);
        assert_eq!(fine.integration.elapsed_time_seconds, reference.integration.elapsed_time_seconds);
    }

    #[test]
    fn rejects_orbital_resolution_below_the_pair_guard_requirement() {
        let migration = migration_fixture();
        let error = integrate_migrated_system(
            &migration, "star", 1.98847e30, "under-resolved", 10.0 * 86_400.0,
            86_400.0, 64,
        ).unwrap_err();
        assert!(error.contains("stepsPerShortestOrbit must be in [128, 10000]"));
    }

    #[test]
    fn handoff_preflights_pair_timescale_and_reports_the_limiting_pair() {
        let migration = migration_fixture();
        let result = integrate_migrated_system(
            &migration, "star", 1.98847e30, "pair-preflight", 90.0 * 86_400.0,
            1.0e9, 128,
        ).unwrap();
        assert!(result.minimum_pair_dynamical_time_seconds.is_finite());
        assert!(result.pair_guard_time_step_limit_seconds > 0.0);
        assert!(result.time_step_seconds <= result.pair_guard_time_step_limit_seconds);
        assert!(result.time_step_seconds <= 0.04 * result.minimum_pair_dynamical_time_seconds);
        assert_eq!(result.limiting_pair_ids.len(), 2);
        assert!(result.limiting_pair_ids.iter().any(|id| id == "star"));
    }

    #[test]
    fn rejects_integrations_that_exceed_pair_evaluation_budget() {
        let migration = migration_fixture();
        let error = integrate_migrated_system(
            &migration, "star", 1.98847e30, "budget", 1.0e15, 1.0, 512,
        ).unwrap_err();
        assert!(error.contains("computational budget"));
    }
}
