//! Time-stepped pebble accretion coupled to the live Rust radial disk reservoir.
use std::collections::{HashMap, HashSet};
use serde::Serialize;
use std::time::Instant;
use crate::pebble_accretion::{create_pebble_accretion_requests, PebbleAccretionRequestInput, PebbleCouplingBodyState};
use crate::radial_disk_evolution::{DustTransferRequest, RadialDiskEvolution};

#[derive(Clone, Debug)]
pub struct PebbleAccretionBodyInput { pub id: String, pub semi_major_axis_m: f64, pub core_mass_kg: f64 }

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PebbleAccretionBodyResult {
    pub id: String,
    pub semi_major_axis_m: f64,
    pub initial_core_mass_kg: f64,
    pub core_mass_kg: f64,
    pub pebble_accreted_mass_kg: f64,
    pub pebble_isolation_mass_kg: f64,
    pub final_stokes_number: f64,
    pub final_accretion_rate_kg_per_second: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PebbleAccretionPipelineResult {
    pub wall_time_milliseconds: f64,
    pub elapsed_time_seconds: f64,
    pub step_count: u64,
    pub initial_disk_dust_mass_kg: f64,
    pub final_disk_dust_mass_kg: f64,
    pub captured_pebble_mass_kg: f64,
    pub dust_mass_conservation_error_kg: f64,
    pub mass_boundary_loss_kg: f64,
    pub bodies: Vec<PebbleAccretionBodyResult>,
    pub final_disk_snapshot: crate::radial_disk_evolution::DiskEvolutionSnapshot,
    pub caveats: Vec<String>,
}

/// Advance the residual disk lifetime while embryos accrete from live annuli.
/// Nominal interval and step ceiling follow the TypeScript coupling defaults.
pub fn evolve_pebble_accretion(
    disk: &mut RadialDiskEvolution,
    stellar_mass_kg: f64,
    alpha_viscosity: f64,
    mean_molecular_weight: f64,
    bodies: &[PebbleAccretionBodyInput],
    duration_seconds: f64,
    coupling_step_seconds: f64,
    maximum_steps: usize,
) -> Result<PebbleAccretionPipelineResult, String> {
    for (name, value) in [
        ("stellarMassKg", stellar_mass_kg), ("alphaViscosity", alpha_viscosity),
        ("meanMolecularWeight", mean_molecular_weight), ("durationSeconds", duration_seconds),
        ("couplingStepSeconds", coupling_step_seconds),
    ] {
        if !value.is_finite() || value <= 0.0 { return Err(format!("{name} must be finite and positive.")); }
    }
    if maximum_steps == 0 || bodies.len() > 128 {
        return Err("Pebble coupling supports at most 128 bodies and requires a positive step limit.".into());
    }
    let mut ids = HashSet::new();
    for body in bodies {
        if body.id.trim().is_empty() || !ids.insert(body.id.clone()) {
            return Err("Pebble coupling body IDs must be non-empty and unique.".into());
        }
        if !body.semi_major_axis_m.is_finite() || body.semi_major_axis_m <= 0.0
            || !body.core_mass_kg.is_finite() || body.core_mass_kg <= 0.0 {
            return Err("Pebble coupling body radii and core masses must be finite and positive.".into());
        }
    }

    let started = Instant::now();
    let initial_summary = disk.summary();
    let initial_disk_dust_mass_kg = initial_summary.dust_mass_kg;
    let nominal_steps = (duration_seconds / coupling_step_seconds).ceil().max(1.0) as usize;
    let step_count = nominal_steps.min(maximum_steps);
    let dt = duration_seconds / step_count as f64;
    let mut states: Vec<PebbleAccretionBodyResult> = bodies.iter().map(|body| PebbleAccretionBodyResult {
        id: body.id.clone(), semi_major_axis_m: body.semi_major_axis_m,
        initial_core_mass_kg: body.core_mass_kg, core_mass_kg: body.core_mass_kg,
        pebble_accreted_mass_kg: 0.0, pebble_isolation_mass_kg: 0.0,
        final_stokes_number: 0.0, final_accretion_rate_kg_per_second: 0.0,
    }).collect();

    for _ in 0..step_count {
        disk.advance(dt)?;
        let snapshot = disk.snapshot();
        let plan = create_pebble_accretion_requests(&PebbleAccretionRequestInput {
            stellar_mass_kg, mean_molecular_weight, alpha_viscosity,
            radial_edges_m: snapshot.radial_edges_m.clone(),
            dust_surface_density_kg_m2: snapshot.dust_surface_density_kg_m2.clone(),
            temperature_k: snapshot.temperature_k.clone(),
            pressure_gradient: snapshot.pressure_gradient.clone(),
            particle_stokes_number: snapshot.dust_stokes_number.clone(),
            bodies: states.iter().map(|body| PebbleCouplingBodyState {
                id: body.id.clone(), semi_major_axis_m: body.semi_major_axis_m,
                core_mass_kg: body.core_mass_kg,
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
    let other_dust_boundary_loss_kg =
        (final_summary.accreted_dust_kg - initial_summary.accreted_dust_kg)
        + (final_summary.photoevaporated_dust_kg - initial_summary.photoevaporated_dust_kg);
    let dust_mass_conservation_error_kg = initial_disk_dust_mass_kg
        - final_summary.dust_mass_kg - captured_pebble_mass_kg - other_dust_boundary_loss_kg;

    Ok(PebbleAccretionPipelineResult {
        wall_time_milliseconds: started.elapsed().as_secs_f64() * 1000.0,
        elapsed_time_seconds: duration_seconds, step_count: step_count as u64,
        initial_disk_dust_mass_kg, final_disk_dust_mass_kg: final_summary.dust_mass_kg,
        captured_pebble_mass_kg, dust_mass_conservation_error_kg,
        mass_boundary_loss_kg: captured_pebble_mass_kg + other_dust_boundary_loss_kg,
        bodies: states, final_disk_snapshot,
        caveats: vec![
            "The radial disk advances before each pebble-demand batch; embryos share finite annular dust inventory.".into(),
            "Pebble isolation uses the bounded analytic fit and live cell pressure gradient, not a resolved multi-fluid streaming-instability solver.".into(),
            "This stage is time-coupled to radial disk evolution; envelope accretion and orbital migration remain separate stages.".into(),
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
    fn advances_disk_and_closes_pebble_mass_ledger() {
        let mut disk = test_disk();
        let result = evolve_pebble_accretion(&mut disk, 1.98847e30, 1e-3, 2.34,
            &[PebbleAccretionBodyInput { id: "embryo-1".into(),
                semi_major_axis_m: 2.0 * 1.495978707e11, core_mass_kg: 5.9722e24 }],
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
