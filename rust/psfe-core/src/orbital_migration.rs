//! Secular Type-I / Type-II orbital migration driven by a frozen radial gas-disk snapshot.
//!
//! This is an intentionally bounded first Rust port: it migrates embryo semimajor
//! axes through a supplied disk snapshot. Resonance capture and coupled disk
//! feedback remain separate follow-up stages.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

const G: f64 = 6.67430e-11;
const KB: f64 = 1.380649e-23;
const MP: f64 = 1.67262192369e-27;
const MU: f64 = 2.34;
const MAX_BODIES: usize = 128;

#[derive(Clone, Debug)]
pub struct MigrationBodyInput {
    pub id: String,
    pub mass_kg: f64,
    pub semi_major_axis_m: f64,
    pub eccentricity: f64,
    pub inclination_rad: f64,
}

#[derive(Clone, Debug)]
pub struct MigrationTrap {
    pub radius_m: f64,
    pub width_m: f64,
    pub strength: f64,
}

#[derive(Clone, Debug)]
pub struct OrbitalMigrationInput {
    pub stellar_mass_kg: f64,
    pub alpha_viscosity: f64,
    pub inner_radius_m: f64,
    pub outer_radius_m: f64,
    pub radial_edges_m: Vec<f64>,
    pub gas_surface_density_kg_m2: Vec<f64>,
    pub temperature_k: Vec<f64>,
    pub bodies: Vec<MigrationBodyInput>,
    pub duration_seconds: f64,
    pub maximum_time_step_seconds: f64,
    pub maximum_substeps: usize,
    pub gap_opening_threshold: f64,
    pub inner_edge_trap_strength: f64,
    pub migration_traps: Vec<MigrationTrap>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigratedBody {
    pub id: String,
    pub mass_kg: f64,
    pub initial_semi_major_axis_m: f64,
    pub semi_major_axis_m: f64,
    pub eccentricity: f64,
    pub inclination_rad: f64,
    pub migration_regime: String,
    pub migration_timescale_seconds: f64,
    pub migration_rate_m_per_second: f64,
    pub gap_opening_parameter: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActiveMigrationResonance {
    pub inner_body_id: String,
    pub outer_body_id: String,
    pub period_ratio: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ResonanceCapture {
    pub inner_body_id: String,
    pub outer_body_id: String,
    pub period_ratio: f64,
    pub resonance: String,
    pub captured_at_seconds: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MigrationSnapshot {
    pub elapsed_time_seconds: f64,
    pub substep_count: u64,
    pub bodies: Vec<MigratedBody>,
    pub initial_orbital_angular_momentum_kg_m2_per_second: f64,
    pub final_orbital_angular_momentum_kg_m2_per_second: f64,
    pub gas_disk_mass_kg: f64,
    pub resonance_captures: Vec<ResonanceCapture>,
    pub active_resonances: Vec<ActiveMigrationResonance>,
    pub resonance_projection_angular_momentum_error_kg_m2_per_second: f64,
    pub caveats: Vec<String>,
}

fn positive(x: f64, name: &str) -> Result<(), String> {
    if x.is_finite() && x > 0.0 { Ok(()) } else { Err(format!("{name} must be finite and positive.")) }
}

fn centres(edges: &[f64]) -> Vec<f64> {
    edges.windows(2).map(|w| (w[0] * w[1]).sqrt()).collect()
}

fn interpolate_log_profile(radius: f64, radii: &[f64], values: &[f64]) -> f64 {
    if radius <= radii[0] { return values[0]; }
    if radius >= radii[radii.len() - 1] { return values[values.len() - 1]; }
    let upper = radii.partition_point(|r| *r < radius).min(radii.len() - 1);
    let lower = upper - 1;
    let x0 = radii[lower].ln();
    let x1 = radii[upper].ln();
    let t = ((radius.ln() - x0) / (x1 - x0)).clamp(0.0, 1.0);
    let lower_value = values[lower];
    let upper_value = values[upper];
    // Preserve vacuum exactly. A logarithmic floor would turn an all-zero
    // gas profile into a tiny positive density and create numerical drift.
    if lower_value <= 0.0 && upper_value <= 0.0 {
        return 0.0;
    }
    if lower_value <= 0.0 || upper_value <= 0.0 {
        return (lower_value + (upper_value - lower_value) * t).max(0.0);
    }
    let a = lower_value.ln();
    let b = upper_value.ln();
    (a + (b - a) * t).exp()
}

fn angular_momentum(bodies: &[MigratedBody], stellar_mass: f64) -> f64 {
    bodies.iter().map(|b| b.mass_kg * (G * stellar_mass * b.semi_major_axis_m).sqrt()
        * (1.0 - b.eccentricity * b.eccentricity).sqrt() * b.inclination_rad.cos()).sum()
}

fn period_ratio(inner_a: f64, outer_a: f64) -> f64 { (outer_a / inner_a).powf(1.5) }

fn project_resonant_pair(inner: &MigratedBody, outer: &MigratedBody, target_ratio: f64, stellar_mass: f64) -> (f64, f64, f64) {
    let before = angular_momentum(std::slice::from_ref(inner), stellar_mass)
        + angular_momentum(std::slice::from_ref(outer), stellar_mass);
    let ratio_a = target_ratio.powf(2.0 / 3.0);
    let factor = (G * stellar_mass).sqrt();
    let denominator = factor * (
        inner.mass_kg * (1.0 - inner.eccentricity.powi(2)).sqrt() * inner.inclination_rad.cos()
        + outer.mass_kg * ratio_a.sqrt() * (1.0 - outer.eccentricity.powi(2)).sqrt() * outer.inclination_rad.cos()
    );
    if !denominator.is_finite() || denominator <= 0.0 { return (f64::NAN, f64::NAN, f64::NAN); }
    let inner_a = (before / denominator).powi(2);
    let outer_a = inner_a * ratio_a;
    let projected = factor * inner_a.sqrt() * (
        inner.mass_kg * (1.0 - inner.eccentricity.powi(2)).sqrt() * inner.inclination_rad.cos()
        + outer.mass_kg * ratio_a.sqrt() * (1.0 - outer.eccentricity.powi(2)).sqrt() * outer.inclination_rad.cos()
    );
    (inner_a, outer_a, projected - before)
}

struct DiskSample {
    sigma: f64,
    sound_speed: f64,
    omega: f64,
    scale_height: f64,
    density_slope: f64,
}

fn sample_disk(
    radius: f64,
    edges: &[f64],
    centres: &[f64],
    gas: &[f64],
    temperature: &[f64],
    stellar_mass: f64,
) -> DiskSample {
    // TypeScript localGasFractionAtRadius() locates one finite-volume cell and
    // multiplies its live Sigma by the analytic reference Sigma at the body
    // radius. The factors cancel, leaving this cell's piecewise-constant Sigma.
    let cell = edges.partition_point(|edge| *edge <= radius)
        .saturating_sub(1).min(gas.len() - 1);
    let sigma = gas[cell];
    // Temperature, scale height and Omega come from the static analytic disk
    // stateAt(radius), while only gas Sigma evolves with the live disk clock.
    let temp = interpolate_log_profile(radius, centres, temperature);
    let sound = (KB * temp / (MU * MP)).sqrt();
    let omega = (G * stellar_mass / radius.powi(3)).sqrt();
    let h = sound / omega;
    // Match TypeScript's cell-centered reconstruction exactly: use the cells
    // immediately inside/outside the planet's containing finite-volume cell.
    let inner_cell = cell.saturating_sub(1);
    let outer_cell = (cell + 1).min(gas.len() - 1);
    let slope = if inner_cell == outer_cell
        || gas[inner_cell] <= 0.0 || gas[outer_cell] <= 0.0 {
        0.0
    } else {
        -(gas[outer_cell].ln() - gas[inner_cell].ln())
            / (centres[outer_cell].ln() - centres[inner_cell].ln())
    };
    DiskSample { sigma, sound_speed: sound, omega, scale_height: h, density_slope: slope }
}

/// Linear wave damping for low-eccentricity, low-inclination Type-I bodies.
/// The coefficients follow the standard locally isothermal wave-timescale
/// scaling; they are not applied to gap-opening Type-II bodies.
fn type_i_damping_timescales(
    body_mass_kg: f64,
    radius: f64,
    sample: &DiskSample,
    stellar_mass_kg: f64,
) -> Option<(f64, f64)> {
    if sample.sigma <= 0.0 || body_mass_kg <= 0.0 {
        return None;
    }
    let aspect = sample.scale_height / radius;
    let wave_time = (stellar_mass_kg / body_mass_kg)
        * (stellar_mass_kg / (sample.sigma * radius * radius).max(1.0))
        * aspect.powi(4)
        / sample.omega;
    if !wave_time.is_finite() || wave_time <= 0.0 {
        return None;
    }
    Some((wave_time / 0.780, wave_time / 0.544))
}

fn migration_rate(
    body: &MigrationBodyInput,
    radius: f64,
    input: &OrbitalMigrationInput,
    edges: &[f64],
    centres: &[f64],
    gas: &[f64],
    temperature: &[f64],
) -> (f64, f64, &'static str, f64) {
    let sample = sample_disk(radius, edges, centres, gas, temperature, input.stellar_mass_kg);
    let aspect = sample.scale_height / radius;
    let hill = radius * (body.mass_kg / (3.0 * input.stellar_mass_kg)).cbrt();
    let mass_ratio = body.mass_kg / input.stellar_mass_kg;
    let gap = 0.75 * sample.scale_height / hill
        + 50.0 * input.alpha_viscosity * aspect * aspect / mass_ratio;
    if sample.sigma <= 0.0 {
        return (0.0, f64::MAX, if gap < input.gap_opening_threshold { "type-II" } else { "type-I" }, gap);
    }
    let viscosity = input.alpha_viscosity * sample.sound_speed * sample.scale_height;
    let (base, timescale, regime) = if gap < input.gap_opening_threshold {
        let viscous_time = radius * radius / viscosity.max(1e-300);
        let local_disk_mass = 4.0 * std::f64::consts::PI * sample.sigma * radius * radius;
        let inertia = (body.mass_kg / local_disk_mass.max(1.0)).max(1.0);
        let t = viscous_time * inertia;
        (-radius / t, t, "type-II")
    } else {
        let coefficient = (2.7 + 1.1 * sample.density_slope).max(0.5);
        let t = (input.stellar_mass_kg / body.mass_kg)
            * (input.stellar_mass_kg / (sample.sigma * radius * radius).max(1.0))
            * aspect * aspect / (coefficient * sample.omega);
        (-radius / t, t, "type-I")
    };
    // A reduced-order inner truncation-edge trap. It is not an MHD cavity model.
    let edge_sample = sample_disk(input.inner_radius_m, edges, centres, gas, temperature, input.stellar_mass_kg);
    let trap_width = edge_sample.scale_height.max(input.inner_radius_m * 1e-4);
    let trap_radius = (input.inner_radius_m + 2.0 * trap_width).min(input.outer_radius_m);
    let offset = (radius - trap_radius) / trap_width;
    let regime_scale = if regime == "type-II" { 0.75 } else { 1.0 };
    let inner_trap = if offset.abs() <= 4.0 {
        -offset * (-0.5 * offset * offset).exp()
            * input.inner_edge_trap_strength * regime_scale * radius / timescale
    } else { 0.0 };
    let mut rate = base + inner_trap;
    for trap in &input.migration_traps {
        let trap_offset = (radius - trap.radius_m) / trap.width_m;
        if trap_offset.abs() > 4.0 { continue; }
        let restoring_shape = -trap_offset * (-0.5 * trap_offset * trap_offset).exp();
        rate += restoring_shape * trap.strength * regime_scale * radius / timescale;
    }
    let effective_time = if rate.abs() > 0.0 { radius / rate.abs() } else { timescale };
    (rate, effective_time, regime, gap)
}

pub fn evolve_orbital_migration(input: &OrbitalMigrationInput) -> Result<MigrationSnapshot, String> {
    evolve_orbital_migration_from_state(input, None)
}

/// Continue migration from the preceding disk-coupled interval, retaining resonant locks.
pub fn evolve_orbital_migration_from_state(
    input: &OrbitalMigrationInput,
    previous: Option<&MigrationSnapshot>,
) -> Result<MigrationSnapshot, String> {
    positive(input.stellar_mass_kg, "stellar mass")?;
    positive(input.alpha_viscosity, "alpha viscosity")?;
    positive(input.inner_radius_m, "inner disk radius")?;
    positive(input.outer_radius_m, "outer disk radius")?;
    positive(input.duration_seconds, "migration duration")?;
    positive(input.maximum_time_step_seconds, "maximum migration timestep")?;
    positive(input.gap_opening_threshold, "gap opening threshold")?;
    if !input.inner_edge_trap_strength.is_finite() || input.inner_edge_trap_strength < 0.0 || input.inner_edge_trap_strength > 10.0 {
        return Err("Inner-edge trap strength must be in [0, 10].".into());
    }
    for (index, trap) in input.migration_traps.iter().enumerate() {
        positive(trap.radius_m, &format!("migrationTraps[{index}].radiusM"))?;
        positive(trap.width_m, &format!("migrationTraps[{index}].widthM"))?;
        if trap.radius_m < input.inner_radius_m || trap.radius_m > input.outer_radius_m
            || !trap.strength.is_finite() || !(0.0..=20.0).contains(&trap.strength) {
            return Err(format!("migrationTraps[{index}] is outside its valid range."));
        }
    }
    if input.maximum_substeps == 0 || input.bodies.is_empty() || input.bodies.len() > MAX_BODIES {
        return Err("Migration requires 1..=128 bodies and a positive maximumSubsteps.".into());
    }
    let n = input.gas_surface_density_kg_m2.len();
    if n < 2 || input.temperature_k.len() != n || input.radial_edges_m.len() != n + 1 {
        return Err("Migration disk profiles must have matching N cells and N+1 radial edges.".into());
    }
    if input.radial_edges_m.iter().any(|x| !x.is_finite() || *x <= 0.0)
        || input.radial_edges_m.windows(2).any(|w| w[1] <= w[0])
        || input.gas_surface_density_kg_m2.iter().any(|x| !x.is_finite() || *x < 0.0)
        || input.temperature_k.iter().any(|x| !x.is_finite() || *x <= 0.0) {
        return Err("Migration disk profiles contain invalid values or mesh ordering.".into());
    }
    if input.radial_edges_m[0] > input.inner_radius_m || *input.radial_edges_m.last().unwrap() < input.outer_radius_m {
        return Err("Migration disk mesh does not cover the configured radial domain.".into());
    }
    let centres = centres(&input.radial_edges_m);
    let mut ids = HashSet::new();
    let mut bodies = Vec::with_capacity(input.bodies.len());
    for b in &input.bodies {
        if b.id.trim().is_empty() || !ids.insert(b.id.clone()) { return Err("Migration body IDs must be non-empty and unique.".into()); }
        positive(b.mass_kg, "migration body mass")?;
        positive(b.semi_major_axis_m, "migration semimajor axis")?;
        if b.semi_major_axis_m < input.inner_radius_m || b.semi_major_axis_m > input.outer_radius_m
            || !b.eccentricity.is_finite() || !(0.0..1.0).contains(&b.eccentricity)
            || !b.inclination_rad.is_finite() || !(0.0..std::f64::consts::FRAC_PI_2).contains(&b.inclination_rad) {
            return Err("Migration body orbital elements are outside the supported domain.".into());
        }
        let previous_body = previous.and_then(|snapshot| snapshot.bodies.iter().find(|body| body.id == b.id));
        bodies.push(MigratedBody {
            id: b.id.clone(), mass_kg: b.mass_kg,
            initial_semi_major_axis_m: previous_body.map(|body| body.initial_semi_major_axis_m).unwrap_or(b.semi_major_axis_m),
            semi_major_axis_m: previous_body.map(|body| body.semi_major_axis_m).unwrap_or(b.semi_major_axis_m),
            eccentricity: previous_body.map(|body| body.eccentricity).unwrap_or(b.eccentricity),
            inclination_rad: previous_body.map(|body| body.inclination_rad).unwrap_or(b.inclination_rad),
            migration_regime: String::new(), migration_timescale_seconds: f64::MAX,
            migration_rate_m_per_second: 0.0, gap_opening_parameter: f64::MAX,
        });
    }
    let initial_l = previous.map(|snapshot| snapshot.initial_orbital_angular_momentum_kg_m2_per_second)
        .unwrap_or_else(|| angular_momentum(&bodies, input.stellar_mass_kg));
    let mut active_resonances: Vec<ActiveMigrationResonance> =
        previous.map(|snapshot| snapshot.active_resonances.clone()).unwrap_or_default();
    let mut resonance_captures: Vec<ResonanceCapture> =
        previous.map(|snapshot| snapshot.resonance_captures.clone()).unwrap_or_default();
    let mut locked_body_ids: HashSet<String> = active_resonances.iter()
        .flat_map(|lock| [lock.inner_body_id.clone(), lock.outer_body_id.clone()]).collect();
    let mut projection_error = previous.map(|snapshot| snapshot.resonance_projection_angular_momentum_error_kg_m2_per_second).unwrap_or(0.0);
    let elapsed_offset = previous.map(|snapshot| snapshot.elapsed_time_seconds).unwrap_or(0.0);
    let previous_steps = previous.map(|snapshot| snapshot.substep_count).unwrap_or(0);
    let mut elapsed = 0.0;
    let mut steps = 0usize;
    // With a fully dispersed gas disk, migration torques and orbital damping
    // are exactly zero. Fast-forward the secular clock instead of executing
    // thousands of no-op timesteps for the empty-disk finalization pass.
    let has_gas = input.gas_surface_density_kg_m2.iter().any(|sigma| *sigma > 0.0);
    if !has_gas {
        elapsed = input.duration_seconds;
    }
    while has_gas && elapsed < input.duration_seconds {
        if steps >= input.maximum_substeps { return Err("Orbital migration exceeded maximumSubsteps.".into()); }
        let dt = input.maximum_time_step_seconds.min(input.duration_seconds - elapsed);
        let before: Vec<f64> = bodies.iter().map(|b| b.semi_major_axis_m).collect();
        let mut rates = vec![0.0; bodies.len()];
        for (index, body) in bodies.iter_mut().enumerate() {
            let source = &input.bodies[index];
            let (rate, _, _, gap) = migration_rate(source, before[index], input, &input.radial_edges_m, &centres, &input.gas_surface_density_kg_m2, &input.temperature_k);
            rates[index] = rate;
            // Apply linear eccentricity/inclination damping only while the body
            // remains in the Type-I regime. The disk snapshot is frozen.
            if gap >= input.gap_opening_threshold {
                let sample = sample_disk(
                    before[index],
                    &input.radial_edges_m,
                    &centres,
                    &input.gas_surface_density_kg_m2,
                    &input.temperature_k,
                    input.stellar_mass_kg,
                );
                if let Some((eccentricity_time, inclination_time)) =
                    type_i_damping_timescales(
                        body.mass_kg,
                        before[index],
                        &sample,
                        input.stellar_mass_kg,
                    )
                {
                    body.eccentricity *= (-dt / eccentricity_time).exp();
                    body.inclination_rad *= (-dt / inclination_time).exp();
                }
            }
            let exponent = (rate * dt / before[index]).clamp(-20.0, 20.0);
            let predicted = (before[index] * exponent.exp()).clamp(input.inner_radius_m, input.outer_radius_m);
            let (predicted_rate, _, _, _) = migration_rate(source, predicted, input, &input.radial_edges_m, &centres, &input.gas_surface_density_kg_m2, &input.temperature_k);
            let mut next = predicted;
            let (low_rate, high_rate) = if before[index] < predicted { (rate, predicted_rate) } else { (predicted_rate, rate) };
            if predicted != before[index] && low_rate > 0.0 && high_rate < 0.0 {
                let mut low = before[index].min(predicted);
                let mut high = before[index].max(predicted);
                for _ in 0..40 {
                    let mid = (low * high).sqrt();
                    let (mid_rate, _, _, _) = migration_rate(source, mid, input, &input.radial_edges_m, &centres, &input.gas_surface_density_kg_m2, &input.temperature_k);
                    if mid_rate > 0.0 { low = mid; } else { high = mid; }
                }
                next = (low * high).sqrt();
            }
            body.semi_major_axis_m = next;
        }
        // First-order resonance capture is a secular lock, matching the TypeScript
        // model's angular-momentum-preserving projection (not phase-resolved dynamics).
        let mut ordered: Vec<usize> = (0..bodies.len()).collect();
        ordered.sort_by(|a, b| bodies[*a].semi_major_axis_m.total_cmp(&bodies[*b].semi_major_axis_m));
        for pair in ordered.windows(2) {
            let (inner_index, outer_index) = (pair[0], pair[1]);
            let inner_id = bodies[inner_index].id.clone();
            let outer_id = bodies[outer_index].id.clone();
            if locked_body_ids.contains(&inner_id) || locked_body_ids.contains(&outer_id) { continue; }
            let previous_ratio = period_ratio(before[inner_index], before[outer_index]);
            let current_ratio = period_ratio(bodies[inner_index].semi_major_axis_m, bodies[outer_index].semi_major_axis_m);
            // TypeScript computes the fractional migration rates against
            // the already-updated axes for this substep, not the pre-step axes.
            let inner_rate = rates[inner_index] / bodies[inner_index].semi_major_axis_m;
            let outer_rate = rates[outer_index] / bodies[outer_index].semi_major_axis_m;
            if !(outer_rate < inner_rate && current_ratio <= previous_ratio) { continue; }
            let targets = [(2.0, "2:1"), (1.5, "3:2"), (4.0 / 3.0, "4:3"), (1.25, "5:4")];
            let target = targets.iter().find(|(ratio, _)|
                previous_ratio > *ratio && current_ratio <= *ratio * 1.02 && current_ratio >= *ratio * 0.98
            );
            if let Some((ratio, label)) = target {
                let (inner_a, outer_a, error) = project_resonant_pair(&bodies[inner_index], &bodies[outer_index], *ratio, input.stellar_mass_kg);
                if inner_a.is_finite() && outer_a.is_finite() && inner_a >= input.inner_radius_m && outer_a <= input.outer_radius_m {
                    bodies[inner_index].semi_major_axis_m = inner_a;
                    bodies[outer_index].semi_major_axis_m = outer_a;
                    projection_error += error;
                    locked_body_ids.insert(inner_id.clone());
                    locked_body_ids.insert(outer_id.clone());
                    active_resonances.push(ActiveMigrationResonance { inner_body_id: inner_id.clone(), outer_body_id: outer_id.clone(), period_ratio: *ratio });
                    resonance_captures.push(ResonanceCapture { inner_body_id: inner_id, outer_body_id: outer_id, period_ratio: *ratio, resonance: (*label).into(), captured_at_seconds: elapsed_offset + elapsed + dt });
                }
            }
        }
        // Resonant pairs share subsequent disk-driven angular-momentum changes.
        let mut retained_locks = Vec::with_capacity(active_resonances.len());
        for lock in active_resonances.drain(..) {
            let inner_index = bodies.iter().position(|body| body.id == lock.inner_body_id);
            let outer_index = bodies.iter().position(|body| body.id == lock.outer_body_id);
            if let (Some(i), Some(o)) = (inner_index, outer_index) {
                let (inner_a, outer_a, error) = project_resonant_pair(&bodies[i], &bodies[o], lock.period_ratio, input.stellar_mass_kg);
                if inner_a.is_finite() && outer_a.is_finite() && inner_a >= input.inner_radius_m && outer_a <= input.outer_radius_m {
                    bodies[i].semi_major_axis_m = inner_a;
                    bodies[o].semi_major_axis_m = outer_a;
                    projection_error += error;
                    retained_locks.push(lock);
                } else {
                    locked_body_ids.remove(&lock.inner_body_id);
                    locked_body_ids.remove(&lock.outer_body_id);
                }
            }
        }
        active_resonances = retained_locks;
        elapsed += dt;
        steps += 1;
    }
    for (index, body) in bodies.iter_mut().enumerate() {
        let source = &input.bodies[index];
        let (rate, timescale, regime, gap) = migration_rate(source, body.semi_major_axis_m, input, &input.radial_edges_m, &centres, &input.gas_surface_density_kg_m2, &input.temperature_k);
        body.migration_rate_m_per_second = rate;
        body.migration_timescale_seconds = timescale;
        body.migration_regime = regime.into();
        body.gap_opening_parameter = gap;
    }
    let final_l = angular_momentum(&bodies, input.stellar_mass_kg);
    let gas_disk_mass = input.gas_surface_density_kg_m2.iter().enumerate().map(|(i,sigma)| {
        sigma * std::f64::consts::PI * (input.radial_edges_m[i+1].powi(2) - input.radial_edges_m[i].powi(2))
    }).sum();
    Ok(MigrationSnapshot {
        elapsed_time_seconds: elapsed_offset + elapsed, substep_count: previous_steps + steps as u64, bodies,
        initial_orbital_angular_momentum_kg_m2_per_second: initial_l,
        final_orbital_angular_momentum_kg_m2_per_second: final_l,
        gas_disk_mass_kg: gas_disk_mass,
        resonance_captures,
        active_resonances,
        resonance_projection_angular_momentum_error_kg_m2_per_second: projection_error,
        caveats: vec![
            "First-order resonance capture uses a secular angular-momentum projection; resonant angles and phase-resolved N-body dynamics are not integrated.".into(),
            "This interval uses the current radial gas snapshot; callers may continue it at subsequent disk timesteps while retaining active resonance locks.".into(),
            "Type-I/Type-II torques and the inner-edge trap are reduced-order prescriptions, not a hydrodynamic planet-disk interaction solution.".into(),
            "Type-I eccentricity and inclination damping use linear wave-timescale closures; they are applied only to non-gap-opening bodies and are not valid for highly eccentric or inclined orbits.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input() -> OrbitalMigrationInput {
        let n = 32;
        let inner: f64 = 0.05 * 1.495978707e11;
        let outer: f64 = 100.0 * 1.495978707e11;
        let edges: Vec<f64> = (0..=n).map(|i| inner * (outer / inner).powf(i as f64 / n as f64)).collect();
        OrbitalMigrationInput {
            stellar_mass_kg: 1.98847e30, alpha_viscosity: 1e-3,
            inner_radius_m: inner, outer_radius_m: outer,
            radial_edges_m: edges, gas_surface_density_kg_m2: vec![100.0; n],
            temperature_k: vec![150.0; n],
            bodies: vec![MigrationBodyInput {
                id: "embryo-1".into(), mass_kg: 5.9722e24,
                semi_major_axis_m: 1.0 * 1.495978707e11,
                eccentricity: 0.01, inclination_rad: 0.001,
            }],
            duration_seconds: 1.0e5 * 365.25 * 86400.0,
            maximum_time_step_seconds: 1.0e9,
            maximum_substeps: 20_000, gap_opening_threshold: 1.0,
            inner_edge_trap_strength: 4.0,
            migration_traps: Vec::new(),
        }
    }
    #[test]
    fn continued_disk_coupling_retains_active_resonance_lock() {
        let mut seed = input();
        let au = 1.495978707e11;
        seed.bodies.push(MigrationBodyInput {
            id: "outer-embryo".into(), mass_kg: 8.0 * 5.9722e24,
            semi_major_axis_m: au * 1.5_f64.powf(2.0 / 3.0),
            eccentricity: 0.0, inclination_rad: 0.0,
        });
        seed.duration_seconds = 1.0e5;
        let mut previous = evolve_orbital_migration(&seed).unwrap();
        previous.bodies[0].semi_major_axis_m = au;
        previous.bodies[1].semi_major_axis_m = au * 1.5_f64.powf(2.0 / 3.0);
        previous.active_resonances = vec![ActiveMigrationResonance {
            inner_body_id: "embryo-1".into(),
            outer_body_id: "outer-embryo".into(),
            period_ratio: 1.5,
        }];
        let mut next = seed.clone();
        next.duration_seconds = 1.0e5;
        next.bodies[0].semi_major_axis_m = previous.bodies[0].semi_major_axis_m;
        next.bodies[1].semi_major_axis_m = previous.bodies[1].semi_major_axis_m;
        let continued = evolve_orbital_migration_from_state(&next, Some(&previous)).unwrap();
        assert_eq!(continued.active_resonances.len(), 1);
        assert_eq!(continued.resonance_captures.len(), previous.resonance_captures.len());
        let inner = continued.bodies.iter().find(|body| body.id == "embryo-1").unwrap();
        let outer = continued.bodies.iter().find(|body| body.id == "outer-embryo").unwrap();
        let ratio = period_ratio(inner.semi_major_axis_m, outer.semi_major_axis_m);
        assert!((ratio - 1.5).abs() < 1e-8, "resonance ratio drifted to {ratio}");
        assert!((continued.elapsed_time_seconds - previous.elapsed_time_seconds - next.duration_seconds).abs() < 1e-6);
    }

    #[test]
    fn type_i_migration_moves_low_mass_body_inward_without_changing_mass_or_shape() {
        let value = input();
        let result = evolve_orbital_migration(&value).unwrap();
        let body = &result.bodies[0];
        assert!(body.semi_major_axis_m < body.initial_semi_major_axis_m);
        assert_eq!(body.mass_kg, value.bodies[0].mass_kg);
        assert!(body.eccentricity < value.bodies[0].eccentricity);
        assert!(body.inclination_rad < value.bodies[0].inclination_rad);
        assert_eq!(body.migration_regime, "type-I");
    }
    #[test]
    fn gap_opening_body_uses_planet_dominated_type_ii_migration() {
        let mut value = input();
        value.bodies[0].mass_kg = 1.0e-3 * value.stellar_mass_kg;
        let result = evolve_orbital_migration(&value).unwrap();
        let body = &result.bodies[0];

        assert_eq!(body.migration_regime, "type-II");
        assert!(body.gap_opening_parameter < value.gap_opening_threshold);
        assert!(body.migration_timescale_seconds.is_finite());
        assert!(body.migration_timescale_seconds > 0.0);
        assert_eq!(body.mass_kg, value.bodies[0].mass_kg);
    }

    #[test]
    fn planet_dominated_type_ii_migration_slows_with_planet_mass() {
        let mut lower_mass = input();
        lower_mass.bodies[0].mass_kg = 1.0e-3 * lower_mass.stellar_mass_kg;
        let lower_result = evolve_orbital_migration(&lower_mass).unwrap();

        let mut higher_mass = lower_mass.clone();
        higher_mass.bodies[0].mass_kg *= 2.0;
        let higher_result = evolve_orbital_migration(&higher_mass).unwrap();

        let lower = &lower_result.bodies[0];
        let higher = &higher_result.bodies[0];
        assert_eq!(lower.migration_regime, "type-II");
        assert_eq!(higher.migration_regime, "type-II");
        assert!(
            higher.migration_timescale_seconds > lower.migration_timescale_seconds,
            "planet-dominated Type-II migration should slow as planet inertia increases"
        );
        assert!(higher.migration_rate_m_per_second.abs() < lower.migration_rate_m_per_second.abs());
    }

    #[test]
    fn type_i_gas_damping_reduces_eccentricity_and_inclination() {
        let value = input();
        let result = evolve_orbital_migration(&value).unwrap();
        let body = &result.bodies[0];
        assert!(body.eccentricity < value.bodies[0].eccentricity);
        assert!(body.inclination_rad < value.bodies[0].inclination_rad);
        assert!(body.eccentricity >= 0.0);
        assert!(body.inclination_rad >= 0.0);
    }

    #[test]
    fn empty_gas_profile_produces_no_migration() {
        let mut value = input();
        value.gas_surface_density_kg_m2.fill(0.0);
        let result = evolve_orbital_migration(&value).unwrap();
        assert_eq!(result.bodies[0].semi_major_axis_m, value.bodies[0].semi_major_axis_m);
        assert_eq!(result.bodies[0].migration_rate_m_per_second, 0.0);
        assert_eq!(result.elapsed_time_seconds, value.duration_seconds);
        assert_eq!(result.substep_count, 0,
            "a fully dispersed gas disk must fast-forward without no-op migration steps");
    }
    #[test]
    fn migration_converges_when_maximum_timestep_is_halved() {
        let mut coarse = input();
        coarse.duration_seconds = 2.0e6 * 365.25 * 86400.0;
        coarse.maximum_time_step_seconds = 2.0e9;
        coarse.maximum_substeps = 100_000;
        let coarse_result = evolve_orbital_migration(&coarse).unwrap();

        let mut fine = coarse.clone();
        fine.maximum_time_step_seconds = 1.0e9;
        let fine_result = evolve_orbital_migration(&fine).unwrap();

        let a_coarse = coarse_result.bodies[0].semi_major_axis_m;
        let a_fine = fine_result.bodies[0].semi_major_axis_m;
        let relative_difference = (a_coarse - a_fine).abs() / a_fine;
        assert!(
            relative_difference < 2.0e-4,
            "migration should converge under timestep refinement: coarse={a_coarse}, fine={a_fine}, relative={relative_difference}"
        );
    }

    #[test]
    fn invalid_and_duplicate_body_inputs_are_rejected() {
        let mut value = input();
        value.bodies.push(value.bodies[0].clone());
        assert!(evolve_orbital_migration(&value).is_err());
        let mut value = input();
        value.bodies[0].eccentricity = 1.0;
        assert!(evolve_orbital_migration(&value).is_err());
    }
    #[test]
    fn resonant_pair_projection_preserves_angular_momentum_and_period_ratio() {
        let mut value = input();
        let base = value.bodies[0].clone();
        let mut inner = MigratedBody {
            id: "inner".into(), mass_kg: 2.0e25,
            initial_semi_major_axis_m: 1.0 * 1.495978707e11,
            semi_major_axis_m: 1.0 * 1.495978707e11,
            eccentricity: 0.02, inclination_rad: 0.003,
            migration_regime: "type-I".into(), migration_timescale_seconds: 1.0e12,
            migration_rate_m_per_second: 0.0, gap_opening_parameter: 2.0,
        };
        let mut outer = inner.clone();
        outer.id = "outer".into();
        outer.mass_kg = 3.0e25;
        outer.initial_semi_major_axis_m = 1.8 * 1.495978707e11;
        outer.semi_major_axis_m = outer.initial_semi_major_axis_m;
        let before = angular_momentum(&[inner.clone(), outer.clone()], value.stellar_mass_kg);
        let (inner_a, outer_a, reported_error) =
            project_resonant_pair(&inner, &outer, 1.5, value.stellar_mass_kg);
        assert!(inner_a > 0.0 && outer_a > inner_a);
        let expected = 1.5_f64.powf(2.0 / 3.0);
        assert!(((outer_a / inner_a) - expected).abs() < 1.0e-12);
        inner.semi_major_axis_m = inner_a;
        outer.semi_major_axis_m = outer_a;
        let after = angular_momentum(&[inner, outer], value.stellar_mass_kg);
        assert!((after - before).abs() / before < 1.0e-12);
        assert!(reported_error.abs() / before < 1.0e-12);
        value.bodies[0] = base;
    }

    #[test]
    fn mesh_profile_mismatch_is_rejected() {
        let mut value = input();
        value.temperature_k.pop();
        assert!(evolve_orbital_migration(&value).is_err());
    }
}
