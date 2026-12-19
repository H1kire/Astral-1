//! First executable stage of the versioned PSFE formation pipeline.
//!
//! This deliberately runs only the radial gas/dust disk stage. It does not
//! claim to generate embryos, planets, satellites, or a finalized system.

use std::time::Instant;

use crate::contracts::{
    ConservationDiagnostics, FormationRequest, FormationResultEnvelope, FormationStage,
    StageDiagnostics, PSFE_SCHEMA_VERSION,
};
use crate::radial_disk_evolution::{
    DiskEvolutionOptions, DiskModelParameters, RadialDiskEvolution,
    RadialDiskEvolutionInput, RadialDiskInitial,
};

const RADIAL_DISK_STAGE_ID: &str = "radial-disk-evolution";
const DEFAULT_IRRADIATION_FACTOR: f64 = 0.1;
const DEFAULT_MEAN_MOLECULAR_WEIGHT: f64 = 2.34;
const DEFAULT_WATER_CONDENSATION_TEMPERATURE_K: f64 = 170.0;
const DEFAULT_SURFACE_DENSITY_EXPONENT: f64 = 1.0;
const DEFAULT_MAXIMUM_SUBSTEPS: usize = 200_000;

/// Execute the currently implemented, physically modeled part of PSFE.
///
/// The envelope remains incomplete until the remaining formation stages have
/// real Rust implementations and are connected to this orchestrator.
pub fn run_formation_pipeline(
    request: &FormationRequest,
) -> Result<FormationResultEnvelope, String> {
    request.validate()?;

    let disk_input = RadialDiskEvolutionInput {
        disk: DiskModelParameters {
            stellar_mass_kg: request.star.mass_kg,
            stellar_luminosity_w: request.star.luminosity_w,
            disk_mass_kg: request.disk.mass_kg,
            inner_radius_m: request.disk.inner_radius_m,
            outer_radius_m: request.disk.outer_radius_m,
            characteristic_radius_m: request.disk.characteristic_radius_m,
            surface_density_exponent: DEFAULT_SURFACE_DENSITY_EXPONENT,
            gas_to_dust_ratio: request.disk.gas_to_dust_ratio,
            metallicity_dex: request.disk.metallicity_dex,
            alpha_viscosity: request.disk.alpha_viscosity,
            accretion_rate_kg_per_second: 0.0,
            irradiation_factor: DEFAULT_IRRADIATION_FACTOR,
            mean_molecular_weight: DEFAULT_MEAN_MOLECULAR_WEIGHT,
            stellar_radius_m: request.star.radius_m,
            water_condensation_temperature_k: DEFAULT_WATER_CONDENSATION_TEMPERATURE_K,
            dust_stokes_number: request.disk.dust_stokes_number.unwrap_or(0.01),
        },
        options: DiskEvolutionOptions {
            photoevaporation_rate_kg_per_second:
                request.disk.photoevaporation_rate_kg_per_second,
            photoevaporation_radius_m: None,
            photoevaporation_log_width: 0.35,
            pressure_bumps: Vec::new(),
            maximum_time_step_seconds: request.solvers.maximum_time_step_seconds,
            stability_factor: request.solvers.cfl.min(0.2),
            maximum_substeps: DEFAULT_MAXIMUM_SUBSTEPS,
        },
        initial: RadialDiskInitial::default(),
    };

    let started = Instant::now();
    let mut disk = RadialDiskEvolution::new(disk_input)?;
    let snapshot = disk.advance(request.scenario.disk_lifetime_seconds)?;
    let summary = disk.summary();
    let elapsed_ms = started.elapsed().as_secs_f64() * 1000.0;

    let diagnostics = StageDiagnostics {
        stage: FormationStage::RadialDiskEvolution,
        wall_time_milliseconds: elapsed_ms,
        // One completed stage invocation; the solver's internal adaptive
        // timestep count is not currently exposed by RadialDiskEvolution.
        step_count: 1,
        mesh_cell_count: Some(summary.radial_cell_count as u64),
        conservation: Some(ConservationDiagnostics {
            initial_mass_kg: Some(summary.initial_gas_mass_kg + summary.initial_dust_mass_kg),
            final_mass_kg: Some(summary.gas_mass_kg + summary.dust_mass_kg),
            mass_boundary_loss_kg: Some(
                summary.accreted_gas_kg
                    + summary.accreted_dust_kg
                    + summary.photoevaporated_gas_kg
                    + summary.photoevaporated_dust_kg
                    + summary.planet_accreted_gas_kg
                    + summary.planetesimal_dust_transferred_kg
                    + summary.planet_accreted_dust_kg,
            ),
            mass_residual_kg: Some(
                summary.gas_mass_conservation_error_kg
                    + summary.dust_mass_conservation_error_kg,
            ),
            angular_momentum_residual: None,
            energy_residual_j: None,
        }),
        warnings: Vec::new(),
        caveats: vec![
            "stepCount counts completed stage invocations, not adaptive solver substeps.".into(),
            "The radial solver currently uses its own 128-cell mesh; azimuthalCells is not used by this stage.".into(),
        ],
    };

    Ok(FormationResultEnvelope {
        schema_version: PSFE_SCHEMA_VERSION,
        seed: request.seed.clone(),
        model_version: request.model_version.clone(),
        completed: false,
        diagnostics: vec![diagnostics],
        stage_snapshots: vec![serde_json::json!({
            "stage": RADIAL_DISK_STAGE_ID,
            "snapshot": snapshot,
            "summary": summary,
        })],
        final_system: None,
        caveats: vec![
            "Only radial gas/dust disk evolution is executed by the Rust pipeline.".into(),
            "Dust growth, planetesimal formation, embryo seeding, accretion, migration, N-body encounters, stellar/planetary evolution, satellites and finalization are not yet orchestrated.".into(),
            "The radial disk stage uses explicit documented defaults for physical parameters absent from FormationRequest.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contracts::{DiskInput, ScenarioInput, SolverSettings, StellarInput};

    fn request() -> FormationRequest {
        FormationRequest {
            schema_version: PSFE_SCHEMA_VERSION,
            seed: "pipeline-disk-test".into(),
            model_version: "psfe-rust-v1".into(),
            star: StellarInput {
                id: "test-star".into(),
                mass_kg: 1.98847e30,
                radius_m: 6.957e8,
                luminosity_w: 3.828e26,
                metallicity_solar: 1.0,
            },
            disk: DiskInput {
                id: "test-disk".into(),
                mass_kg: 0.03 * 1.98847e30,
                inner_radius_m: 0.05 * 1.495978707e11,
                outer_radius_m: 100.0 * 1.495978707e11,
                characteristic_radius_m: 30.0 * 1.495978707e11,
                metallicity_dex: 0.0,
                alpha_viscosity: 1e-3,
                gas_to_dust_ratio: 100.0,
                dust_stokes_number: Some(0.01),
                photoevaporation_rate_kg_per_second: 1e10,
            },
            scenario: ScenarioInput {
                id: "test-scenario".into(),
                disk_lifetime_seconds: 1e6,
                solid_growth_duration_seconds: 1e7,
                embryo_accretion_duration_seconds: 1e7,
                endpoint_age_seconds: 1e15,
                encounter_integration_seconds: 1e6,
                maximum_embryos: 32,
            },
            solvers: SolverSettings {
                maximum_time_step_seconds: 1e7,
                ..SolverSettings::default()
            },
        }
    }

    #[test]
    fn pipeline_executes_real_radial_disk_stage_and_reports_incomplete_system() {
        let result = run_formation_pipeline(&request()).unwrap();
        assert!(!result.completed);
        assert!(result.final_system.is_none());
        assert_eq!(result.diagnostics.len(), 1);
        assert_eq!(result.diagnostics[0].stage, FormationStage::RadialDiskEvolution);
        assert_eq!(result.diagnostics[0].mesh_cell_count, Some(128));
        assert_eq!(result.stage_snapshots[0]["stage"], RADIAL_DISK_STAGE_ID);
        assert!(result.diagnostics[0]
            .conservation
            .as_ref()
            .unwrap()
            .mass_residual_kg
            .unwrap()
            .abs()
            < 1e-8 * result.diagnostics[0]
                .conservation
                .as_ref()
                .unwrap()
                .initial_mass_kg
                .unwrap());
    }

    #[test]
    fn pipeline_rejects_invalid_request_before_running_solver() {
        let mut value = request();
        value.disk.outer_radius_m = value.disk.inner_radius_m;
        assert!(run_formation_pipeline(&value).is_err());
    }
}
