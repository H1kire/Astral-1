//! Versioned public contracts for the complete PSFE formation pipeline.
//!
//! These types define the stable boundary shared by native Rust, WebAssembly
//! and the TypeScript client. Solver internals must use typed Rust structures;
//! JSON is only used at the API boundary and for archived stage payloads.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

pub const PSFE_SCHEMA_VERSION: u32 = 1;

/// Caller-supplied material/orbital closure parameters for detected collisions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionImpactSettings {
    pub target_body_id: String,
    pub disruption_specific_energy_j_per_kg: f64,
    pub parent_semi_major_axis_m: f64,
    pub debris_bulk_density_kg_m3: f64,
    pub ejecta_speed_fraction_of_escape: Option<f64>,
    /// Optional explicit remnant radius required to materialize a post-impact N-body state.
    #[serde(default)]
    pub post_impact_remnant_radius_m: Option<f64>,
    /// Optional explicit Cartesian satellite state; scalar satellite diagnostics are never converted into an orbit.
    #[serde(default)]
    pub post_impact_satellite_body: Option<crate::n_body::NBody>,
    /// Optional resolved Cartesian debris particles. When supplied, they must account
    /// for the complete unresolved debris mass and its centre-of-mass linear momentum.
    #[serde(default)]
    pub post_impact_debris_bodies: Vec<crate::n_body::NBody>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FormationRequest {
    pub schema_version: u32,
    pub seed: String,
    pub model_version: String,
    pub star: StellarInput,
    pub disk: DiskInput,
    pub scenario: ScenarioInput,
    /// Explicit collision events supplied by an upstream encounter detector or caller.
    #[serde(default)]
    pub impact_events: Vec<crate::impact::GiantImpactInput>,
    /// Optional physical region definitions for residual planetesimal reservoirs.
    #[serde(default)]
    pub small_body_regions: Vec<crate::small_bodies::RegionInput>,
    /// Optional measured/modelled physical radii for collision-aware N-body encounters.
    /// The stellar radius is taken from `star`; planet radii must be supplied by the caller.
    #[serde(default)]
    pub collision_radii_m: BTreeMap<String, f64>,
    /// Optional explicit impact closure parameters keyed by target body.
    #[serde(default)]
    pub collision_impact_settings: Vec<CollisionImpactSettings>,
    /// Optional explicitly parameterized satellite capture, ring and tidal lifecycle stages.
    /// The main formation pipeline owns circumplanetary-disk satellite formation.
    #[serde(default)]
    pub satellite_lifecycle: Option<crate::satellite_system_pipeline::SatelliteSystemPipelineInput>,
    #[serde(default)]
    pub solvers: SolverSettings,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StellarInput {
    pub id: String,
    pub mass_kg: f64,
    pub radius_m: f64,
    pub luminosity_w: f64,
    pub metallicity_solar: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiskInput {
    pub id: String,
    pub mass_kg: f64,
    pub inner_radius_m: f64,
    pub outer_radius_m: f64,
    pub characteristic_radius_m: f64,
    pub metallicity_dex: f64,
    pub alpha_viscosity: f64,
    pub gas_to_dust_ratio: f64,
    pub dust_stokes_number: Option<f64>,
    pub photoevaporation_rate_kg_per_second: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ScenarioInput {
    pub id: String,
    pub disk_lifetime_seconds: f64,
    pub solid_growth_duration_seconds: f64,
    pub embryo_accretion_duration_seconds: f64,
    pub endpoint_age_seconds: f64,
    pub encounter_integration_seconds: f64,
    pub maximum_embryos: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct SolverSettings {
    pub radial_cells: usize,
    pub azimuthal_cells: usize,
    pub cfl: f64,
    pub maximum_time_step_seconds: f64,
    pub enable_hydrodynamics: bool,
    pub enable_migration: bool,
    pub enable_encounters: bool,
}

impl Default for SolverSettings {
    fn default() -> Self {
        Self {
            radial_cells: 128,
            // Match the TypeScript PSFE reference hydrodynamics mesh.
            azimuthal_cells: 8,
            cfl: 0.25,
            maximum_time_step_seconds: f64::MAX,
            enable_hydrodynamics: true,
            enable_migration: true,
            enable_encounters: true,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum FormationStage {
    ValidateInput,
    StellarAndDiskSetup,
    DiskHydrodynamics,
    RadialDiskEvolution,
    DustGrowth,
    PlanetesimalFormation,
    SmallBodyReservoirs,
    EmbryoSeeding,
    SolidAccretion,
    PebbleAccretion,
    GasAccretion,
    OrbitalMigration,
    NBodyEncounters,
    GiantImpactFormation,
    StellarEvolution,
    PlanetaryEvolution,
    SatelliteSystems,
    SatelliteLifecycle,
    Finalization,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FormationProgress {
    pub stage: FormationStage,
    pub completed_steps: u64,
    pub total_steps: Option<u64>,
    pub simulated_time_seconds: f64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConservationDiagnostics {
    pub initial_mass_kg: Option<f64>,
    pub final_mass_kg: Option<f64>,
    pub mass_boundary_loss_kg: Option<f64>,
    pub mass_residual_kg: Option<f64>,
    pub angular_momentum_residual: Option<f64>,
    pub energy_residual_j: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StageDiagnostics {
    pub stage: FormationStage,
    pub wall_time_milliseconds: f64,
    pub step_count: u64,
    pub mesh_cell_count: Option<u64>,
    pub conservation: Option<ConservationDiagnostics>,
    pub warnings: Vec<String>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FormationResultEnvelope {
    pub schema_version: u32,
    pub seed: String,
    pub model_version: String,
    pub completed: bool,
    pub diagnostics: Vec<StageDiagnostics>,
    /// Stage snapshots are retained for audit/parity. They are not solver state.
    pub stage_snapshots: Vec<serde_json::Value>,
    /// Final system payload is populated by the typed final-system DTO layer.
    pub final_system: Option<serde_json::Value>,
    pub caveats: Vec<String>,
}

impl FormationRequest {
    /// Validate boundary-level invariants before allocating solver meshes.
    pub fn validate(&self) -> Result<(), String> {
        if self.schema_version != PSFE_SCHEMA_VERSION {
            return Err(format!(
                "Unsupported PSFE schema version {}; expected {}.",
                self.schema_version, PSFE_SCHEMA_VERSION
            ));
        }
        if self.seed.trim().is_empty() || self.model_version.trim().is_empty() {
            return Err("Formation seed and model version must not be empty.".into());
        }
        if self.star.id.trim().is_empty()
            || self.disk.id.trim().is_empty()
            || self.scenario.id.trim().is_empty()
        {
            return Err("Star, disk and scenario IDs must not be empty.".into());
        }
        positive(self.star.mass_kg, "stellar mass")?;
        positive(self.star.radius_m, "stellar radius")?;
        positive(self.star.luminosity_w, "stellar luminosity")?;
        positive(self.star.metallicity_solar, "stellar metallicity")?;
        positive(self.disk.mass_kg, "disk mass")?;
        positive(self.disk.inner_radius_m, "disk inner radius")?;
        positive(self.disk.outer_radius_m, "disk outer radius")?;
        positive(self.disk.characteristic_radius_m, "disk characteristic radius")?;
        positive(self.disk.alpha_viscosity, "disk alpha viscosity")?;
        positive(self.disk.gas_to_dust_ratio, "gas-to-dust ratio")?;
        non_negative(
            self.disk.photoevaporation_rate_kg_per_second,
            "photoevaporation rate",
        )?;
        if let Some(stokes) = self.disk.dust_stokes_number {
            if !stokes.is_finite() || stokes <= 0.0 || stokes > 1.0 {
                return Err("Dust Stokes number must be in (0, 1].".into());
            }
        }
        if self.disk.inner_radius_m >= self.disk.outer_radius_m
            || self.disk.characteristic_radius_m < self.disk.inner_radius_m
            || self.disk.characteristic_radius_m > self.disk.outer_radius_m
        {
            return Err("Disk radii must satisfy 0 < inner <= characteristic <= outer.".into());
        }
        positive(self.scenario.disk_lifetime_seconds, "disk lifetime")?;
        positive(
            self.scenario.solid_growth_duration_seconds,
            "solid growth duration",
        )?;
        positive(
            self.scenario.embryo_accretion_duration_seconds,
            "embryo accretion duration",
        )?;
        positive(self.scenario.endpoint_age_seconds, "endpoint age")?;
        positive(
            self.scenario.encounter_integration_seconds,
            "encounter integration duration",
        )?;
        for (body_id, radius_m) in &self.collision_radii_m {
            if body_id.trim().is_empty() {
                return Err("Collision-radius body IDs must not be empty.".into());
            }
            positive(*radius_m, &format!("collisionRadiiM.{body_id}"))?;
        }
        if let Some(lifecycle) = self.satellite_lifecycle.as_ref() {
            if lifecycle.circumplanetary_formation.is_some() {
                return Err("satelliteLifecycle.circumplanetaryFormation must be omitted; the main PSFE pipeline derives it from the evolved disk.".into());
            }
        }
        for settings in &self.collision_impact_settings {
            if settings.target_body_id.trim().is_empty() {
                return Err("Collision impact target body ID must not be empty.".into());
            }
            positive(settings.disruption_specific_energy_j_per_kg, "collisionImpactSettings.disruptionSpecificEnergyJPerKg")?;
            positive(settings.parent_semi_major_axis_m, "collisionImpactSettings.parentSemiMajorAxisM")?;
            positive(settings.debris_bulk_density_kg_m3, "collisionImpactSettings.debrisBulkDensityKgM3")?;
            if let Some(fraction) = settings.ejecta_speed_fraction_of_escape {
                if !fraction.is_finite() || !(0.0..=1.0).contains(&fraction) {
                    return Err("collisionImpactSettings.ejectaSpeedFractionOfEscape must be in [0, 1].".into());
                }
            }
            if let Some(radius) = settings.post_impact_remnant_radius_m {
                positive(radius, "collisionImpactSettings.postImpactRemnantRadiusM")?;
            }
            if let Some(satellite) = settings.post_impact_satellite_body.as_ref() {
                if settings.post_impact_remnant_radius_m.is_none() {
                    return Err("postImpactSatelliteBody requires postImpactRemnantRadiusM.".into());
                }
                if satellite.id.trim().is_empty() {
                    return Err("postImpactSatelliteBody.id must not be empty.".into());
                }
                positive(satellite.mass_kg, "collisionImpactSettings.postImpactSatelliteBody.massKg")?;
                if satellite.position_m.iter().chain(satellite.velocity_m_per_second.iter())
                    .any(|value| !value.is_finite()) {
                    return Err("postImpactSatelliteBody Cartesian state must be finite.".into());
                }
            }
        }
        if self.scenario.maximum_embryos == 0 || self.scenario.maximum_embryos > 128 {
            return Err("maximumEmbryos must be in [1, 128].".into());
        }
        if self.solvers.radial_cells < 8
            || self.solvers.azimuthal_cells < 8
            || !self.solvers.cfl.is_finite()
            || self.solvers.cfl <= 0.0
            || self.solvers.cfl > 0.35
            || !self.solvers.maximum_time_step_seconds.is_finite()
            || self.solvers.maximum_time_step_seconds <= 0.0
        {
            return Err("Solver mesh, CFL or maximum timestep settings are invalid.".into());
        }
        Ok(())
    }
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

fn non_negative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{name} must be finite and non-negative."));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> FormationRequest {
        FormationRequest {
            schema_version: PSFE_SCHEMA_VERSION,
            seed: "contract-test-seed".into(),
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
                mass_kg: 9.94235e28,
                inner_radius_m: 1.495978707e10,
                outer_radius_m: 1.495978707e13,
                characteristic_radius_m: 5.2359254745e12,
                metallicity_dex: 0.0,
                alpha_viscosity: 1e-4,
                gas_to_dust_ratio: 100.0,
                dust_stokes_number: Some(0.003),
                photoevaporation_rate_kg_per_second: 6.301e9,
            },
            scenario: ScenarioInput {
                id: "contract-test-scenario".into(),
                disk_lifetime_seconds: 6.31152e13,
                solid_growth_duration_seconds: 1.57788e13,
                embryo_accretion_duration_seconds: 7.8894e13,
                endpoint_age_seconds: 1.441e17,
                encounter_integration_seconds: 1e8,
                maximum_embryos: 48,
            },
            impact_events: Vec::new(),
            small_body_regions: Vec::new(),
            collision_radii_m: BTreeMap::new(),
            collision_impact_settings: Vec::new(),
            satellite_lifecycle: None,
            solvers: SolverSettings::default(),
        }
    }

    #[test]
    fn valid_request_passes_boundary_validation() {
        assert!(request().validate().is_ok());
    }

    #[test]
    fn invalid_disk_geometry_is_rejected() {
        let mut value = request();
        value.disk.characteristic_radius_m = value.disk.outer_radius_m * 2.0;
        assert!(value.validate().unwrap_err().contains("Disk radii"));
    }

    #[test]
    fn non_finite_values_are_rejected() {
        let mut value = request();
        value.star.mass_kg = f64::NAN;
        assert!(value.validate().unwrap_err().contains("stellar mass"));
    }

    fn assert_close(actual: f64, expected: f64) {
        let scale = expected.abs().max(1.0);
        assert!(
            (actual - expected).abs() <= 2.0 * f64::EPSILON * scale,
            "round-trip mismatch: actual={actual:?}, expected={expected:?}"
        );
    }

    #[test]
    fn partial_solver_settings_use_documented_defaults() {
        let mut encoded = serde_json::to_value(request()).unwrap();
        encoded["solvers"] = serde_json::json!({ "radialCells": 256 });
        let decoded: FormationRequest = serde_json::from_value(encoded).unwrap();

        assert_eq!(decoded.solvers.radial_cells, 256);
        assert_eq!(decoded.solvers.azimuthal_cells, SolverSettings::default().azimuthal_cells);
        assert_eq!(decoded.solvers.cfl, SolverSettings::default().cfl);
        assert_eq!(
            decoded.solvers.maximum_time_step_seconds,
            SolverSettings::default().maximum_time_step_seconds
        );
        assert_eq!(
            decoded.solvers.enable_hydrodynamics,
            SolverSettings::default().enable_hydrodynamics
        );
        assert_eq!(decoded.solvers.enable_migration, SolverSettings::default().enable_migration);
        assert_eq!(decoded.solvers.enable_encounters, SolverSettings::default().enable_encounters);
        assert!(decoded.validate().is_ok());
    }

    #[test]
    fn missing_impact_events_default_to_empty_for_older_clients() {
        let mut encoded = serde_json::to_value(request()).unwrap();
        encoded.as_object_mut().unwrap().remove("impactEvents");
        let decoded: FormationRequest = serde_json::from_value(encoded).unwrap();
        assert!(decoded.impact_events.is_empty());
        assert!(decoded.collision_radii_m.is_empty());
        assert!(decoded.collision_impact_settings.is_empty());
        assert!(decoded.validate().is_ok());
    }

    #[test]
    fn collision_impact_settings_require_explicit_physical_parameters() {
        let mut value = request();
        value.collision_impact_settings.push(CollisionImpactSettings {
            target_body_id: "embryo-a".into(),
            disruption_specific_energy_j_per_kg: 1.0e6,
            parent_semi_major_axis_m: 1.0e11,
            debris_bulk_density_kg_m3: 2500.0,
            ejecta_speed_fraction_of_escape: Some(0.5),
            post_impact_remnant_radius_m: Some(6.4e6),
            post_impact_satellite_body: None,
            post_impact_debris_bodies: Vec::new(),
        });
        assert!(value.validate().is_ok());

        value.collision_impact_settings[0].disruption_specific_energy_j_per_kg = 0.0;
        assert!(value.validate().unwrap_err().contains("disruptionSpecificEnergy"));

        value.collision_impact_settings[0].disruption_specific_energy_j_per_kg = 1.0e6;
        value.collision_impact_settings[0].post_impact_remnant_radius_m = None;
        value.collision_impact_settings[0].post_impact_satellite_body = Some(crate::n_body::NBody {
            id: "moon".into(),
            mass_kg: 1.0e20,
            position_m: [1.0e8, 0.0, 0.0],
            velocity_m_per_second: [0.0, 1.0e3, 0.0],
        });
        assert!(value.validate().unwrap_err().contains("requires postImpactRemnantRadiusM"));

        value.collision_impact_settings[0].post_impact_remnant_radius_m = Some(6.4e6);
        value.collision_impact_settings[0].post_impact_satellite_body.as_mut().unwrap().mass_kg = -1.0;
        assert!(value.validate().unwrap_err().contains("postImpactSatelliteBody.massKg"));
    }

    #[test]
    fn request_round_trips_through_versioned_json() {
        let value = request();
        let encoded = serde_json::to_string(&value).unwrap();
        let decoded: FormationRequest = serde_json::from_str(&encoded).unwrap();

        // serde_json's default float parser may differ by one ULP for very
        // large SI values. The wire contract is numerical round-trip, not
        // bitwise equality of every f64.
        assert_eq!(decoded.schema_version, value.schema_version);
        assert_eq!(decoded.seed, value.seed);
        assert_eq!(decoded.model_version, value.model_version);
        assert_eq!(decoded.star.id, value.star.id);
        assert_eq!(decoded.disk.id, value.disk.id);
        assert_eq!(decoded.scenario.id, value.scenario.id);
        assert_eq!(decoded.scenario.maximum_embryos, value.scenario.maximum_embryos);
        assert_close(decoded.star.mass_kg, value.star.mass_kg);
        assert_close(decoded.star.radius_m, value.star.radius_m);
        assert_close(decoded.star.luminosity_w, value.star.luminosity_w);
        assert_close(decoded.star.metallicity_solar, value.star.metallicity_solar);
        assert_close(decoded.disk.mass_kg, value.disk.mass_kg);
        assert_close(decoded.disk.inner_radius_m, value.disk.inner_radius_m);
        assert_close(decoded.disk.outer_radius_m, value.disk.outer_radius_m);
        assert_close(decoded.disk.characteristic_radius_m, value.disk.characteristic_radius_m);
        assert_close(decoded.disk.metallicity_dex, value.disk.metallicity_dex);
        assert_close(decoded.disk.alpha_viscosity, value.disk.alpha_viscosity);
        assert_close(decoded.disk.gas_to_dust_ratio, value.disk.gas_to_dust_ratio);
        assert_close(
            decoded.disk.dust_stokes_number.unwrap(),
            value.disk.dust_stokes_number.unwrap(),
        );
        assert_close(
            decoded.disk.photoevaporation_rate_kg_per_second,
            value.disk.photoevaporation_rate_kg_per_second,
        );
        assert_close(
            decoded.scenario.disk_lifetime_seconds,
            value.scenario.disk_lifetime_seconds,
        );
        assert_close(
            decoded.scenario.solid_growth_duration_seconds,
            value.scenario.solid_growth_duration_seconds,
        );
        assert_close(
            decoded.scenario.embryo_accretion_duration_seconds,
            value.scenario.embryo_accretion_duration_seconds,
        );
        assert_close(
            decoded.scenario.endpoint_age_seconds,
            value.scenario.endpoint_age_seconds,
        );
        assert_close(
            decoded.scenario.encounter_integration_seconds,
            value.scenario.encounter_integration_seconds,
        );
        assert_eq!(decoded.solvers, value.solvers);
        assert!(decoded.validate().is_ok());
    }
}
