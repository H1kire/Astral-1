//! Time-stepped pebble accretion coupled to the live Rust radial disk reservoir.
use std::collections::{HashMap, HashSet};
use serde::Serialize;
use std::time::Instant;
use crate::pebble_accretion::{create_pebble_accretion_requests, PebbleAccretionRequestInput, PebbleCouplingBodyState};
use crate::radial_disk_evolution::{DustTransferRequest, GasAccretionRequest, RadialDiskEvolution};
use crate::orbital_migration::{evolve_orbital_migration_from_state, MigrationBodyInput, MigrationSnapshot, MigrationTrap, OrbitalMigrationInput};
use crate::planetary_atmosphere::{estimate_critical_core_mass_kg, pre_runaway_envelope_to_core_ratio};

const G: f64 = 6.6743e-11;
const KB: f64 = 1.380649e-23;
const MP: f64 = 1.67262192369e-27;
const SECONDS_PER_YEAR: f64 = 365.25 * 24.0 * 60.0 * 60.0;

#[derive(Clone, Debug)]
pub struct PebbleAccretionBodyInput {
    pub id: String,
    pub semi_major_axis_m: f64,
    pub core_mass_kg: f64,
    pub eccentricity: f64,
    pub inclination_rad: f64,
    pub kelvin_helmholtz_timescale_seconds: f64,
}

#[derive(Clone, Debug)]
pub struct LiveMigrationOptions {
    pub inner_radius_m: f64,
    pub outer_radius_m: f64,
    pub maximum_time_step_seconds: f64,
    pub maximum_substeps: usize,
    pub gap_opening_threshold: f64,
    pub inner_edge_trap_strength: f64,
    pub migration_traps: Vec<MigrationTrap>,
    /// Optional conservative disk-gap feedback; disabled in TS-parity mode.
    pub enable_planet_gap_feedback: bool,
}



#[derive(Clone, Debug)]
pub struct PebbleCouplingOptions {
    pub maximum_transport_stokes_number: f64,
    pub shared_throughput: bool,
    pub global_flow_budget_fraction: f64,
    pub runaway_accretion_exponent: f64,
    pub maximum_envelope_to_core_ratio: f64,
}
impl Default for PebbleCouplingOptions {
    fn default() -> Self {
        Self {
            maximum_transport_stokes_number: 0.01,
            shared_throughput: false,
            global_flow_budget_fraction: 1.0,
            runaway_accretion_exponent: 0.0,
            maximum_envelope_to_core_ratio: 0.1,
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PebbleAccretionBodyResult {
    pub id: String,
    pub semi_major_axis_m: f64,
    pub eccentricity: f64,
    pub inclination_rad: f64,
    pub initial_core_mass_kg: f64,
    pub core_mass_kg: f64,
    pub pebble_accreted_mass_kg: f64,
    pub pebble_isolation_mass_kg: f64,
    pub final_stokes_number: f64,
    pub final_accretion_rate_kg_per_second: f64,
    pub initial_envelope_mass_kg: f64,
    pub envelope_mass_kg: f64,
    pub captured_gas_mass_kg: f64,
    pub requested_gas_mass_kg: f64,
    pub initial_kelvin_helmholtz_timescale_seconds: f64,
    pub final_kelvin_helmholtz_timescale_seconds: f64,
    pub final_gap_supply_reduction_factor: f64,
    pub final_accretion_rate_gas_kg_per_second: f64,
    pub mean_local_gas_inventory_kg: f64,
    pub mean_disk_temperature_k: f64,
    pub minimum_disk_temperature_k: f64,
    pub maximum_disk_temperature_k: f64,
    pub mean_shared_cell_gas_demand_kg: f64,
    pub mean_local_gas_supply_fraction: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PebbleMigrationHistoryBody {
    pub id: String,
    pub semi_major_axis_m: f64,
    pub core_mass_kg: f64,
    pub envelope_mass_kg: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PebbleMigrationHistoryPoint {
    pub step_index: u64,
    pub elapsed_time_seconds: f64,
    pub bodies: Vec<PebbleMigrationHistoryBody>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PebbleAccretionPipelineResult {
    pub wall_time_milliseconds: f64,
    pub gas_wall_time_milliseconds: f64,
    pub elapsed_time_seconds: f64,
    pub disk_lifetime_seconds: f64,
    pub step_count: u64,
    pub initial_disk_gas_mass_kg: f64,
    pub final_disk_gas_mass_kg: f64,
    pub initial_disk_dust_mass_kg: f64,
    pub final_disk_dust_mass_kg: f64,
    pub captured_pebble_mass_kg: f64,
    pub requested_gas_mass_kg: f64,
    pub captured_gas_mass_kg: f64,
    pub global_disk_flow_budget_kg: f64,
    pub global_flow_requested_mass_kg: f64,
    pub global_flow_rejected_demand_kg: f64,
    pub global_flow_limited_step_count: u64,
    pub peak_inward_disk_flow_rate_kg_per_second: f64,
    pub shared_throughput: bool,
    pub gas_mass_conservation_error_kg: f64,
    pub dust_mass_conservation_error_kg: f64,
    pub mass_boundary_loss_kg: f64,
    pub bodies: Vec<PebbleAccretionBodyResult>,
    pub final_disk_snapshot: crate::radial_disk_evolution::DiskEvolutionSnapshot,
    pub migration_snapshot: Option<MigrationSnapshot>,
    pub migration_history: Vec<PebbleMigrationHistoryPoint>,
    pub caveats: Vec<String>,
}

/// Advance the residual disk lifetime while embryos accrete from live annuli.
/// Nominal interval and step ceiling follow the TypeScript coupling defaults.
pub fn evolve_pebble_accretion(
    disk: &mut RadialDiskEvolution, stellar_mass_kg: f64, alpha_viscosity: f64,
    mean_molecular_weight: f64, bodies: &[PebbleAccretionBodyInput],
    duration_seconds: f64, coupling_step_seconds: f64, maximum_steps: usize,
) -> Result<PebbleAccretionPipelineResult, String> {
    evolve_pebble_accretion_with_migration(disk, stellar_mass_kg, alpha_viscosity,
        mean_molecular_weight, bodies, duration_seconds, coupling_step_seconds, maximum_steps, None)
}

pub fn evolve_pebble_accretion_with_migration(
    disk: &mut RadialDiskEvolution, stellar_mass_kg: f64, alpha_viscosity: f64,
    mean_molecular_weight: f64, bodies: &[PebbleAccretionBodyInput],
    duration_seconds: f64, coupling_step_seconds: f64, maximum_steps: usize,
    migration_options: Option<&LiveMigrationOptions>,
) -> Result<PebbleAccretionPipelineResult, String> {
    evolve_pebble_accretion_with_migration_and_options(
        disk, stellar_mass_kg, alpha_viscosity, mean_molecular_weight, bodies,
        duration_seconds, coupling_step_seconds, maximum_steps, migration_options,
        &PebbleCouplingOptions::default(),
    )
}

pub fn evolve_pebble_accretion_with_migration_and_options(
    disk: &mut RadialDiskEvolution, stellar_mass_kg: f64, alpha_viscosity: f64,
    mean_molecular_weight: f64, bodies: &[PebbleAccretionBodyInput],
    duration_seconds: f64, coupling_step_seconds: f64, maximum_steps: usize,
    migration_options: Option<&LiveMigrationOptions>,
    coupling_options: &PebbleCouplingOptions,
) -> Result<PebbleAccretionPipelineResult, String> {
    for (name, value) in [
        ("stellarMassKg", stellar_mass_kg), ("alphaViscosity", alpha_viscosity),
        ("meanMolecularWeight", mean_molecular_weight), ("durationSeconds", duration_seconds),
        ("couplingStepSeconds", coupling_step_seconds),
    ] {
        if !value.is_finite() || value <= 0.0 { return Err(format!("{name} must be finite and positive.")); }
    }
    if maximum_steps == 0 {
        return Err("Pebble coupling requires a positive step limit.".into());
    }
    let mut ids = HashSet::new();
    for body in bodies {
        if body.id.trim().is_empty() || !ids.insert(body.id.clone()) {
            return Err("Pebble coupling body IDs must be non-empty and unique.".into());
        }
        if !body.semi_major_axis_m.is_finite() || body.semi_major_axis_m <= 0.0
            || !body.core_mass_kg.is_finite() || body.core_mass_kg <= 0.0
            || !body.eccentricity.is_finite() || !(0.0..1.0).contains(&body.eccentricity)
            || !body.inclination_rad.is_finite() || !(0.0..std::f64::consts::FRAC_PI_2).contains(&body.inclination_rad)
            || !body.kelvin_helmholtz_timescale_seconds.is_finite()
            || body.kelvin_helmholtz_timescale_seconds <= 0.0 {
            return Err("Pebble coupling body radii and core masses must be finite and positive.".into());
        }
    }

    let started = Instant::now();
    let initial_summary = disk.summary();
    let initial_snapshot = disk.snapshot();
    let initial_dust_growth_stokes_number = initial_snapshot.dust_stokes_number.clone();
    let initial_disk_dust_mass_kg = initial_summary.dust_mass_kg;
    let nominal_steps = (duration_seconds / coupling_step_seconds).ceil().max(1.0) as usize;
    let step_count = nominal_steps.min(maximum_steps);
    let dt = duration_seconds / step_count as f64;
    let mut states: Vec<PebbleAccretionBodyResult> = bodies.iter().map(|body| PebbleAccretionBodyResult {
        id: body.id.clone(), semi_major_axis_m: body.semi_major_axis_m,
        eccentricity: body.eccentricity, inclination_rad: body.inclination_rad,
        initial_core_mass_kg: body.core_mass_kg, core_mass_kg: body.core_mass_kg,
        pebble_accreted_mass_kg: 0.0, pebble_isolation_mass_kg: 0.0,
        final_stokes_number: 0.0, final_accretion_rate_kg_per_second: 0.0,
        initial_envelope_mass_kg: 0.0, envelope_mass_kg: 0.0, captured_gas_mass_kg: 0.0,
        requested_gas_mass_kg: 0.0,
        initial_kelvin_helmholtz_timescale_seconds: body.kelvin_helmholtz_timescale_seconds,
        final_kelvin_helmholtz_timescale_seconds: body.kelvin_helmholtz_timescale_seconds,
        final_gap_supply_reduction_factor: 1.0, final_accretion_rate_gas_kg_per_second: 0.0,
        mean_local_gas_inventory_kg: 0.0, mean_disk_temperature_k: 0.0,
        minimum_disk_temperature_k: f64::INFINITY, maximum_disk_temperature_k: 0.0,
        mean_shared_cell_gas_demand_kg: 0.0, mean_local_gas_supply_fraction: 0.0,
    }).collect();
    let mut requested_gas_mass_kg = 0.0;
    let mut gas_wall_time_milliseconds = 0.0;
    if !coupling_options.maximum_transport_stokes_number.is_finite()
        || coupling_options.maximum_transport_stokes_number <= 0.0
        || coupling_options.maximum_transport_stokes_number > 1.0
        || !coupling_options.global_flow_budget_fraction.is_finite()
        || coupling_options.global_flow_budget_fraction <= 0.0
        || coupling_options.global_flow_budget_fraction > 1.0
        || !coupling_options.runaway_accretion_exponent.is_finite()
        || coupling_options.runaway_accretion_exponent < 0.0
        || !coupling_options.maximum_envelope_to_core_ratio.is_finite()
        || coupling_options.maximum_envelope_to_core_ratio <= 0.0 {
        return Err("Pebble coupling options contain an invalid Stokes cap, flow budget, or runaway exponent.".into());
    }
    let mut migration_state: Option<MigrationSnapshot> = None;
    let mut global_disk_flow_budget_kg = 0.0;
    let mut global_flow_requested_mass_kg = 0.0;
    let mut global_flow_rejected_demand_kg = 0.0;
    let mut global_flow_limited_step_count = 0_u64;
    let mut peak_inward_disk_flow_rate_kg_per_second: f64 = 0.0;
    let mut migration_history = Vec::with_capacity(step_count);

    for step_index in 0..step_count {
        disk.advance(dt)?;
        let snapshot = disk.snapshot();
        // TypeScript keeps the DustGrowthSnapshot Stokes profile fixed for
        // the whole gas/pebble coupling run. Only the live dust surface density
        // evolves; recomputing Stokes from each depleted disk snapshot changes
        // per-embryo capture weights and breaks matched-seed parity.
        let transport_stokes_number = initial_dust_growth_stokes_number.iter()
            .map(|value| value.min(coupling_options.maximum_transport_stokes_number))
            .collect::<Vec<_>>();
        let plan = create_pebble_accretion_requests(&PebbleAccretionRequestInput {
            stellar_mass_kg, mean_molecular_weight, alpha_viscosity,
            radial_edges_m: snapshot.radial_edges_m.clone(),
            dust_surface_density_kg_m2: snapshot.dust_surface_density_kg_m2.clone(),
            temperature_k: snapshot.temperature_k.clone(),
            particle_stokes_number: transport_stokes_number,
            bodies: states.iter().map(|body| PebbleCouplingBodyState {
                id: body.id.clone(), semi_major_axis_m: body.semi_major_axis_m,
                core_mass_kg: body.core_mass_kg,
                // TypeScript evaluates the unperturbed pressure slope at the embryo radius,
                // not at the center of the containing finite-volume cell.
                unperturbed_pressure_gradient: disk.unperturbed_pressure_gradient_at(body.semi_major_axis_m)
                    .expect("validated embryo radius must have a pressure-gradient value"),
            }).collect(),
            duration_seconds: dt, feeding_zone_hill_radii: Some(2.5),
            minimum_stokes_number: Some(1e-5),
        })?;
        let owner_by_request: HashMap<String, String> = plan.request_owners.iter()
            .map(|owner| (owner.request_id.clone(), owner.body_id.clone())).collect();
        let allocation = disk.accrete_dust_at_cells(plan.requests.iter().map(|request| DustTransferRequest {
            id: request.id.clone(), cell_index: request.cell_index,
            requested_mass_kg: request.requested_mass_kg,
        }).collect())?;
        let mut accepted_by_body: HashMap<String, f64> = HashMap::new();
        for item in allocation.allocations {
            if let Some(owner) = owner_by_request.get(&item.id) {
                *accepted_by_body.entry(owner.clone()).or_insert(0.0) += item.accreted_mass_kg;
            }
        }
        for state in &mut states {
            let accepted = accepted_by_body.get(&state.id).copied().unwrap_or(0.0);
            state.core_mass_kg += accepted;
            state.pebble_accreted_mass_kg += accepted;
        }
        // Gas-envelope growth uses the same live disk clock and finite local
        // annulus as pebble accretion. All embryos request simultaneously.
        let gas_step_started = Instant::now();
        let gas_snapshot = disk.snapshot();
        let mut gas_requests = Vec::with_capacity(states.len());
        let mut step_requested_gas_mass_kg = 0.0;
        let mut step_peak_flow_rate_kg_per_second: f64 = 0.0;
        for state in &mut states {
            let cell = gas_snapshot.radial_edges_m.windows(2).position(|edge|
                state.semi_major_axis_m >= edge[0] && state.semi_major_axis_m < edge[1]
            ).unwrap_or(gas_snapshot.radial_edges_m.len().saturating_sub(2));
            let sigma = gas_snapshot.gas_surface_density_kg_m2[cell];
            let temperature = gas_snapshot.temperature_k[cell];
            let local_gas_inventory = sigma * std::f64::consts::PI
                * (gas_snapshot.radial_edges_m[cell + 1].powi(2)
                    - gas_snapshot.radial_edges_m[cell].powi(2));
            let completed_steps = step_index as f64;
            state.mean_local_gas_inventory_kg =
                (state.mean_local_gas_inventory_kg * completed_steps + local_gas_inventory)
                    / (completed_steps + 1.0);
            state.mean_disk_temperature_k =
                (state.mean_disk_temperature_k * completed_steps + temperature)
                    / (completed_steps + 1.0);
            state.minimum_disk_temperature_k =
                state.minimum_disk_temperature_k.min(temperature);
            state.maximum_disk_temperature_k =
                state.maximum_disk_temperature_k.max(temperature);
            let mean_molecular_mass = mean_molecular_weight * MP;
            let sound_speed = (KB * temperature / mean_molecular_mass).sqrt();
            let omega = (G * stellar_mass_kg / state.semi_major_axis_m.powi(3)).sqrt();
            let scale_height = sound_speed / omega;
            let aspect_ratio = scale_height / state.semi_major_axis_m;
            let flux = 0.5 * (gas_snapshot.gas_radial_flux_kg_per_second[cell]
                + gas_snapshot.gas_radial_flux_kg_per_second[cell + 1]).max(0.0);
            let planet_mass = state.core_mass_kg + state.envelope_mass_kg;
            let mass_ratio = planet_mass / stellar_mass_kg;
            let gap_parameter = mass_ratio.powi(2)
                / (alpha_viscosity * aspect_ratio.max(1e-6).powi(5));
            let gap_reduction = 1.0 / (1.0 + 0.04 * gap_parameter);
            state.final_gap_supply_reduction_factor = gap_reduction;
            let gap_sigma = sigma * gap_reduction;
            let hill_radius = state.semi_major_axis_m * (mass_ratio / 3.0).cbrt();
            let hill_to_height = hill_radius / scale_height;
            let machida_3d = 0.83 * omega * gap_sigma * scale_height.powi(2)
                * hill_to_height.powf(4.5);
            let machida_2d = 0.14 * omega * gap_sigma * scale_height.powi(2);
            let supply_rate = machida_3d.min(machida_2d).min(flux).max(0.0);
            state.final_accretion_rate_gas_kg_per_second = supply_rate;
            step_peak_flow_rate_kg_per_second = step_peak_flow_rate_kg_per_second.max(flux);
            let runaway_factor = 1.0 / (1.0 + state.envelope_mass_kg / state.core_mass_kg)
                .powf(coupling_options.runaway_accretion_exponent);
            let kh = (state.initial_kelvin_helmholtz_timescale_seconds
                * (state.initial_core_mass_kg / state.core_mass_kg).powi(3)
                * runaway_factor)
                .max(1.0e4 * SECONDS_PER_YEAR);
            state.final_kelvin_helmholtz_timescale_seconds = kh;
            let critical_core_mass = estimate_critical_core_mass_kg(temperature, 2.0);
            let effective_envelope_ratio = pre_runaway_envelope_to_core_ratio(
                state.core_mass_kg, critical_core_mass, coupling_options.maximum_envelope_to_core_ratio,
            );
            let envelope_room = (state.core_mass_kg * effective_envelope_ratio
                - state.envelope_mass_kg).max(0.0);
            let kh_demand = envelope_room * (1.0 - (-dt / kh).exp());
            let requested = kh_demand.min(supply_rate * dt);
            requested_gas_mass_kg += requested;
            step_requested_gas_mass_kg += requested;
            gas_requests.push(GasAccretionRequest {
                id: state.id.clone(), radius_m: state.semi_major_axis_m,
                requested_mass_kg: requested,
            });
        }
        peak_inward_disk_flow_rate_kg_per_second =
            peak_inward_disk_flow_rate_kg_per_second.max(step_peak_flow_rate_kg_per_second);
        global_flow_requested_mass_kg += step_requested_gas_mass_kg;
        let shared_flow_budget_kg = step_peak_flow_rate_kg_per_second
            * dt * coupling_options.global_flow_budget_fraction;
        global_disk_flow_budget_kg += shared_flow_budget_kg;
        let shared_flow_scale = if coupling_options.shared_throughput && step_requested_gas_mass_kg > 0.0 {
            (shared_flow_budget_kg / step_requested_gas_mass_kg).min(1.0)
        } else { 1.0 };
        if shared_flow_scale < 1.0 {
            global_flow_limited_step_count += 1;
            global_flow_rejected_demand_kg += step_requested_gas_mass_kg * (1.0 - shared_flow_scale);
        }
        for request in &mut gas_requests {
            request.requested_mass_kg *= shared_flow_scale;
            if let Some(state) = states.iter_mut().find(|state| state.id == request.id) {
                state.requested_gas_mass_kg += request.requested_mass_kg;
            }
        }
        // Mirror the disk allocator's exact per-cell pro-rata supply constraint.
        for state in &mut states {
            let cell = gas_snapshot.radial_edges_m.windows(2).position(|edge|
                state.semi_major_axis_m >= edge[0] && state.semi_major_axis_m < edge[1]
            ).unwrap_or(gas_snapshot.radial_edges_m.len().saturating_sub(2));
            let shared_demand = gas_requests.iter().filter(|request| {
                let request_cell = gas_snapshot.radial_edges_m.windows(2).position(|edge|
                    request.radius_m >= edge[0] && request.radius_m < edge[1]
                ).unwrap_or(gas_snapshot.radial_edges_m.len().saturating_sub(2));
                request_cell == cell
            }).map(|request| request.requested_mass_kg).sum::<f64>();
            let available = gas_snapshot.gas_surface_density_kg_m2[cell]
                * std::f64::consts::PI
                * (gas_snapshot.radial_edges_m[cell + 1].powi(2)
                    - gas_snapshot.radial_edges_m[cell].powi(2));
            let supply_fraction = if shared_demand > 0.0 {
                (available / shared_demand).min(1.0)
            } else { 1.0 };
            let completed_steps = step_index as f64;
            state.mean_shared_cell_gas_demand_kg =
                (state.mean_shared_cell_gas_demand_kg * completed_steps + shared_demand)
                    / (completed_steps + 1.0);
            state.mean_local_gas_supply_fraction =
                (state.mean_local_gas_supply_fraction * completed_steps + supply_fraction)
                    / (completed_steps + 1.0);
        }
        let gas_allocation = disk.accrete_gas_at_radii(gas_requests)?;
        let gas_by_id: HashMap<String, f64> = gas_allocation.allocations.into_iter()
            .map(|allocation| (allocation.id, allocation.accreted_mass_kg)).collect();
        for state in &mut states {
            let accepted = gas_by_id.get(&state.id).copied().unwrap_or(0.0);
            state.envelope_mass_kg += accepted;
            state.captured_gas_mass_kg += accepted;
        }

        // Match TypeScript operator splitting: migrate only after pebble and gas
        // sinks have been allocated from the current pre-migration annuli.
        if let Some(options) = migration_options.filter(|_| !states.is_empty()) {
            let live_disk = disk.snapshot();
            let reference_temperature = live_disk.radial_edges_m.windows(2)
                .map(|edge| disk.reference_temperature_components_at((edge[0] * edge[1]).sqrt()).map(|state| state.1))
                .collect::<Result<Vec<_>, _>>()?;
            let migration = evolve_orbital_migration_from_state(&OrbitalMigrationInput {
                stellar_mass_kg, alpha_viscosity,
                // Disk evolution owns the live finite-volume mesh. Its exact
                // boundaries can differ slightly from the nominal input radii.
                inner_radius_m: live_disk.radial_edges_m[0],
                outer_radius_m: *live_disk.radial_edges_m.last()
                    .ok_or_else(|| "Live migration disk mesh is empty.".to_string())?,
                radial_edges_m: live_disk.radial_edges_m.clone(),
                gas_surface_density_kg_m2: live_disk.gas_surface_density_kg_m2.clone(),
                temperature_k: reference_temperature,
                bodies: states.iter().map(|body| MigrationBodyInput {
                    id: body.id.clone(), mass_kg: body.core_mass_kg + body.envelope_mass_kg,
                    semi_major_axis_m: body.semi_major_axis_m,
                    eccentricity: body.eccentricity, inclination_rad: body.inclination_rad,
                }).collect(),
                duration_seconds: dt,
                maximum_time_step_seconds: options.maximum_time_step_seconds.min((dt / 4.0).max(1.0)),
                maximum_substeps: options.maximum_substeps,
                gap_opening_threshold: options.gap_opening_threshold,
                inner_edge_trap_strength: options.inner_edge_trap_strength,
                migration_traps: options.migration_traps.clone(),
            }, migration_state.as_ref())?;
            for migrated in &migration.bodies {
                if let Some(body) = states.iter_mut().find(|body| body.id == migrated.id) {
                    body.semi_major_axis_m = migrated.semi_major_axis_m;
                    // The TypeScript coupling consumes migration's eccentricity/inclination
                    // damping for the current interval but does not persist those fields in
                    // the body state. Preserve the pre-coupling values for parity.

                }
            }
            if options.enable_planet_gap_feedback {
                disk.apply_planet_gap_feedback(
                    &states.iter().map(|body| (body.semi_major_axis_m, body.core_mass_kg + body.envelope_mass_kg)).collect::<Vec<_>>(),
                    alpha_viscosity, dt,
                )?;
            }
            migration_state = Some(migration);
        }
        migration_history.push(PebbleMigrationHistoryPoint {
            step_index: (step_index + 1) as u64,
            elapsed_time_seconds: (step_index + 1) as f64 * dt,
            bodies: states.iter().map(|body| PebbleMigrationHistoryBody {
                id: body.id.clone(),
                semi_major_axis_m: body.semi_major_axis_m,
                core_mass_kg: body.core_mass_kg,
                envelope_mass_kg: body.envelope_mass_kg,
            }).collect(),
        });
        gas_wall_time_milliseconds += gas_step_started.elapsed().as_secs_f64() * 1000.0;
        for diagnostic in plan.diagnostics {
            if let Some(state) = states.iter_mut().find(|state| state.id == diagnostic.body_id) {
                state.pebble_isolation_mass_kg = diagnostic.pebble_isolation_mass_kg;
                state.final_stokes_number = diagnostic.stokes_number;
                state.final_accretion_rate_kg_per_second = diagnostic.accretion_rate_kg_per_second;
            }
        }
    }

    let final_disk_snapshot = disk.snapshot();
    let final_summary = disk.summary();
    let captured_pebble_mass_kg = final_summary.planet_accreted_dust_kg - initial_summary.planet_accreted_dust_kg;
    let captured_gas_mass_kg = final_summary.planet_accreted_gas_kg - initial_summary.planet_accreted_gas_kg;
    let other_gas_boundary_loss_kg =
        (final_summary.accreted_gas_kg - initial_summary.accreted_gas_kg)
        + (final_summary.photoevaporated_gas_kg - initial_summary.photoevaporated_gas_kg);
    let gas_mass_conservation_error_kg = initial_summary.gas_mass_kg
        - final_summary.gas_mass_kg - captured_gas_mass_kg - other_gas_boundary_loss_kg;
    let other_dust_boundary_loss_kg =
        (final_summary.accreted_dust_kg - initial_summary.accreted_dust_kg)
        + (final_summary.photoevaporated_dust_kg - initial_summary.photoevaporated_dust_kg);
    let dust_mass_conservation_error_kg = initial_disk_dust_mass_kg
        - final_summary.dust_mass_kg - captured_pebble_mass_kg - other_dust_boundary_loss_kg;

    Ok(PebbleAccretionPipelineResult {
        wall_time_milliseconds: started.elapsed().as_secs_f64() * 1000.0,
        gas_wall_time_milliseconds,
        elapsed_time_seconds: duration_seconds, disk_lifetime_seconds: duration_seconds,
        step_count: step_count as u64,
        initial_disk_gas_mass_kg: initial_summary.gas_mass_kg,
        final_disk_gas_mass_kg: final_summary.gas_mass_kg,
        initial_disk_dust_mass_kg, final_disk_dust_mass_kg: final_summary.dust_mass_kg,
        captured_pebble_mass_kg, requested_gas_mass_kg, captured_gas_mass_kg,
        global_disk_flow_budget_kg, global_flow_requested_mass_kg,
        global_flow_rejected_demand_kg, global_flow_limited_step_count,
        peak_inward_disk_flow_rate_kg_per_second,
        shared_throughput: coupling_options.shared_throughput,
        gas_mass_conservation_error_kg, dust_mass_conservation_error_kg,
        mass_boundary_loss_kg: captured_pebble_mass_kg + other_dust_boundary_loss_kg,
        bodies: states, final_disk_snapshot, migration_snapshot: migration_state,
        migration_history,
        caveats: vec![
            "The radial disk advances before each pebble-demand batch; embryos share finite annular dust inventory.".into(),
            "Pebble isolation uses the bounded analytic fit and live cell pressure gradient, not a resolved multi-fluid streaming-instability solver.".into(),
            "Pebble accretion, gas-envelope growth, orbital migration and planet-driven gap feedback advance on the same live disk clock; migration state and active first-order resonance locks persist between coupling intervals.".into(),
            "Conservative planet-driven gap feedback is an optional reduced-order extension and is disabled in TypeScript-parity mode; the local gas-accretion gap-depletion factor remains active.".into(),
            "Gas capture follows the TypeScript Machida 3D/2D and Kelvin–Helmholtz closure; when enabled, all embryos share one global inward-flow budget before finite-annulus allocation.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::radial_disk_evolution::{DiskEvolutionOptions, DiskModelParameters, RadialDiskEvolutionInput, RadialDiskInitial};

    fn test_disk() -> RadialDiskEvolution {
        RadialDiskEvolution::new(RadialDiskEvolutionInput {
            disk: DiskModelParameters {
                stellar_mass_kg: 1.98847e30, stellar_luminosity_w: 3.828e26,
                disk_mass_kg: 0.03 * 1.98847e30, inner_radius_m: 0.05 * 1.495978707e11,
                outer_radius_m: 100.0 * 1.495978707e11, characteristic_radius_m: 30.0 * 1.495978707e11,
                surface_density_exponent: 1.0, gas_to_dust_ratio: 100.0, metallicity_dex: 0.0,
                alpha_viscosity: 1e-3, accretion_rate_kg_per_second: 0.0, irradiation_factor: 0.1,
                mean_molecular_weight: 2.34, stellar_radius_m: 6.957e8,
                water_condensation_temperature_k: 170.0, dust_stokes_number: 0.01,
            },
            options: DiskEvolutionOptions {
                photoevaporation_rate_kg_per_second: 0.0, photoevaporation_radius_m: None,
                photoevaporation_log_width: 0.35, pressure_bumps: Vec::new(),
                maximum_time_step_seconds: 1e9, stability_factor: 0.2, maximum_substeps: 200_000,
            },
            initial: RadialDiskInitial::default(),
        }).unwrap()
    }

    #[test]
    fn live_migration_persists_inside_disk_growth_and_returns_resonance_state() {
        let mut disk = test_disk();
        let result = evolve_pebble_accretion_with_migration(
            &mut disk, 1.98847e30, 1e-3, 2.34,
            &[PebbleAccretionBodyInput {
                id: "migrating-embryo".into(),
                semi_major_axis_m: 2.0 * 1.495978707e11,
                core_mass_kg: 5.9722e24,
                eccentricity: 0.01, inclination_rad: 0.002,
                kelvin_helmholtz_timescale_seconds: 1.0e6 * SECONDS_PER_YEAR,
            }],
            2.0e9, 1.0e9, 8,
            Some(&LiveMigrationOptions {
                inner_radius_m: 0.05 * 1.495978707e11,
                outer_radius_m: 100.0 * 1.495978707e11,
                maximum_time_step_seconds: 2.5e8,
                maximum_substeps: 128,
                gap_opening_threshold: 1.0,
                inner_edge_trap_strength: 4.0,
                migration_traps: Vec::new(),
                enable_planet_gap_feedback: false,
            }),
        ).unwrap();
        let migration = result.migration_snapshot.expect("live migration snapshot");
        assert!((migration.elapsed_time_seconds - 2.0e9).abs() < 1e-6);
        // 2.0e9 s at <= 2.5e8 s per migration substep requires at least 8 substeps.
        assert!(migration.substep_count >= 8);
        assert_eq!(migration.bodies.len(), 1);
        assert!(result.bodies[0].semi_major_axis_m.is_finite());
        assert!(result.bodies[0].semi_major_axis_m > 0.0);
        assert!(result.dust_mass_conservation_error_kg.abs()
            <= result.initial_disk_dust_mass_kg.max(1.0) * 2e-9);
        assert!(result.gas_mass_conservation_error_kg.abs()
            <= result.initial_disk_gas_mass_kg.max(1.0) * 2e-9);
    }

    #[test]
    fn advances_disk_and_closes_pebble_mass_ledger() {
        let mut disk = test_disk();
        let result = evolve_pebble_accretion(&mut disk, 1.98847e30, 1e-3, 2.34,
            &[PebbleAccretionBodyInput { id: "embryo-1".into(),
                semi_major_axis_m: 2.0 * 1.495978707e11, core_mass_kg: 5.9722e24,
                eccentricity: 0.0, inclination_rad: 0.0,
                kelvin_helmholtz_timescale_seconds: 1.0e6 * SECONDS_PER_YEAR }],
            2.0e9, 1.0e9, 8).unwrap();
        assert_eq!(result.step_count, 2);
        assert_eq!(result.bodies.len(), 1);
        assert!(result.final_disk_dust_mass_kg >= 0.0);
        assert!(result.captured_pebble_mass_kg >= 0.0);
        assert!(result.dust_mass_conservation_error_kg.abs()
            <= result.initial_disk_dust_mass_kg.max(1.0) * 2e-9);
        assert!(result.bodies[0].core_mass_kg >= result.bodies[0].initial_core_mass_kg);
    }
}
