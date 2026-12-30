//! Executable Rust PSFE formation pipeline.
//!
//! The orchestrator runs the currently integrated disk, solid/gas accretion,
//! migration, N-body, stellar, planetary and satellite stages. A finalized
//! stellar system is returned whenever stellar evolution completes, even if
//! no planetary body survives. Planetless stars are valid physical outcomes.

use std::time::Instant;

use crate::contracts::{
    ConservationDiagnostics, FormationRequest, FormationResultEnvelope, FormationStage,
    StageDiagnostics, PSFE_SCHEMA_VERSION,
};
use crate::radial_disk_evolution::{
    DiskEvolutionOptions, DiskModelParameters, RadialDiskEvolution,
    RadialDiskEvolutionInput, RadialDiskInitial,
};
use crate::dust_growth::{evolve_dust, DustGrowthInput};
use crate::planetesimal_formation::{
    default_conversion_timescale_seconds, form_planetesimals, PlanetesimalFormationInput,
};
use crate::embryo_seeding::{
    default_minimum_seed_mass_kg, default_target_seed_mass_kg, seed_embryos,
    EmbryoSeedingInput,
};
use crate::radial_disk_evolution::{
    DustTransferRequest, GasAccretionRequest as DiskGasAccretionRequest,
};
use crate::planetary_atmosphere::{estimate_critical_core_mass_kg, pre_runaway_envelope_to_core_ratio};
use crate::gas_accretion::{
    default_kelvin_helmholtz_normalization_seconds, default_maximum_envelope_to_core_ratio,
    default_reference_core_mass_kg, plan_gas_accretion, GasAccretionEmbryoInput,
    GasAccretionInput, AccretedGasEmbryo, GasAccretionSnapshot,
};
use crate::solid_accretion::{
    accrete_solids, default_capture_timescale_seconds, default_feeding_zone_hill_radii,
    SolidAccretionEmbryoInput, SolidAccretionInput,
};
use crate::orbital_migration::{
    evolve_orbital_migration, MigrationBodyInput, MigrationTrap, OrbitalMigrationInput,
};
use crate::migration_nbody::integrate_migrated_system;
use crate::impact::{simulate_giant_impact_and_satellite, GiantImpactSatelliteResult};
use crate::pebble_accretion_pipeline::{
    evolve_pebble_accretion_with_migration_and_options, LiveMigrationOptions,
    PebbleAccretionBodyInput, PebbleAccretionPipelineResult, PebbleCouplingOptions,
};
use crate::planetary_postprocessing::{
    post_process_planetary_system, PlanetaryPostProcessingInput, PostProcessingComposition,
    PostProcessingEmbryo,
};
use crate::stellar_evolution::{evolve_star_to_endpoint, StellarEvolutionInput};
use crate::stellar_tracks::{evolve_stellar_track, assess_planetary_body_environment, stellar_mass_loss_orbit_response, stellar_kick_orbit_response, apply_engulfment_mass_to_track, StellarTrackInput};
use crate::circumplanetary_hydrodynamics_2d::{CircumplanetaryGasAccretionFrame, CircumplanetaryHydro2DInput};
use crate::circumplanetary_formation::{
    form_circumplanetary_satellite_systems, CircumplanetaryFormationInput,
    CircumplanetaryParent,
};
use crate::circumplanetary_small_bodies::{
    build_circumplanetary_small_body_population, CircumplanetarySmallBodyInput,
};
use crate::polar_hydrodynamics::{
    PolarHydroConfig, PolarHydroInitial, PolarProtoplanetaryHydro,
};
use crate::small_bodies::{build_reservoirs, DynamicalPlanetInput, ReservoirInput};
use crate::satellite_system_pipeline::{
    run_satellite_system_pipeline_with_seeded_satellites, SatelliteLifecycleRecord,
    SatelliteSystemPipelineInput, SatelliteSystemPipelineResult,
    CircumplanetaryHydro2DRequest, CircumplanetaryDust2DRequest,
};

const RADIAL_DISK_STAGE_ID: &str = "radial-disk-evolution";
const DEFAULT_IRRADIATION_FACTOR: f64 = 0.1;
const DEFAULT_MEAN_MOLECULAR_WEIGHT: f64 = 2.34;
const DEFAULT_WATER_CONDENSATION_TEMPERATURE_K: f64 = 170.0;
const DEFAULT_SURFACE_DENSITY_EXPONENT: f64 = 1.0;
const DEFAULT_MAXIMUM_SUBSTEPS: usize = 200_000;
const DEFAULT_FRAGMENTATION_VELOCITY_M_PER_SECOND: f64 = 10.0;
const DEFAULT_MIGRATION_SUBSTEPS: usize = 20_000;
const DEFAULT_MIGRATION_STEP_COUNT: f64 = 512.0;
const DEFAULT_GAP_OPENING_THRESHOLD: f64 = 1.0;

const DEFAULT_INNER_EDGE_TRAP_STRENGTH: f64 = 4.0;

const BOLTZMANN: f64 = 1.380649e-23;
const PROTON_MASS: f64 = 1.67262192369e-27;
const STEFAN_BOLTZMANN: f64 = 5.670374419e-8;

#[derive(Clone, Copy)]
struct OsculatingOrbit {
    semi_major_axis_m: Option<f64>,
    eccentricity: f64,
    inclination_rad: f64,
}

fn supplied_cpd_temperature_k(
    lifecycle: Option<&SatelliteSystemPipelineInput>,
    parent_id: &str,
    orbital_radius_m: f64,
) -> Option<f64> {
    if !orbital_radius_m.is_finite() || orbital_radius_m <= 0.0 {
        return None;
    }
    let request = lifecycle?.circumplanetary_hydrodynamics_2d.iter()
        .find(|request| request.parent_id == parent_id)?;
    let azimuthal_cells = request.input.azimuthal_cells;
    if azimuthal_cells == 0 || request.input.radial_edges_m.len() < 2 {
        return None;
    }
    let radial_cells = request.input.radial_edges_m.len() - 1;
    if request.input.temperature_k.len() != radial_cells.checked_mul(azimuthal_cells)? {
        return None;
    }
    let radial_index = request.input.radial_edges_m.windows(2)
        .position(|edges| orbital_radius_m >= edges[0] && orbital_radius_m <= edges[1])?;
    let start = radial_index.checked_mul(azimuthal_cells)?;
    let end = start.checked_add(azimuthal_cells)?;
    let ring_temperatures = request.input.temperature_k.get(start..end)?;
    if ring_temperatures.is_empty()
        || ring_temperatures.iter().any(|temperature| !temperature.is_finite() || *temperature <= 0.0) {
        return None;
    }
    let mean = ring_temperatures.iter().sum::<f64>() / ring_temperatures.len() as f64;
    if mean.is_finite() && mean > 0.0 { Some(mean) } else { None }
}

fn satellite_subsurface_ocean_screen(
    profile: &crate::planetary_interior_phases::PlanetaryInteriorPhaseProfile,
    body_radius_m: f64,
    water_ice_fraction_of_volatile_inventory: f64,
) -> serde_json::Value {
    use crate::planetary_interior_phases::InteriorPhaseKind;

    let volatile_samples = profile.samples.iter()
        .filter(|sample| sample.layer == crate::planetary_physics::InteriorLayerKind::VolatileRichLayer)
        .collect::<Vec<_>>();
    let liquid_water_samples = volatile_samples.iter().copied()
        .filter(|sample| sample.dominant_phase == InteriorPhaseKind::LiquidWater)
        .collect::<Vec<_>>();
    let outer_liquid_radius_m = liquid_water_samples.iter()
        .map(|sample| sample.radius_m).fold(0.0_f64, f64::max);
    let overlying_ice_samples = volatile_samples.iter().copied()
        .filter(|sample| sample.radius_m > outer_liquid_radius_m
            && matches!(sample.dominant_phase,
                InteriorPhaseKind::LowPressureWaterIce
                | InteriorPhaseKind::HighPressureWaterIceVi
                | InteriorPhaseKind::HighPressureWaterIceVii))
        .collect::<Vec<_>>();
    let water_dominated = water_ice_fraction_of_volatile_inventory >= 0.5;

    if water_dominated && !liquid_water_samples.is_empty() && !overlying_ice_samples.is_empty() {
        let inner_radius_m = liquid_water_samples.iter()
            .map(|sample| sample.radius_m).fold(f64::INFINITY, f64::min);
        serde_json::json!({
            "status": "candidate",
            "innerRadiusM": inner_radius_m,
            "outerRadiusM": outer_liquid_radius_m,
            "estimatedThicknessM": (outer_liquid_radius_m - inner_radius_m).max(0.0),
            "depthBelowSurfaceM": (body_radius_m - outer_liquid_radius_m).max(0.0),
            "liquidWaterSampleCount": liquid_water_samples.len(),
            "overlyingIceSampleCount": overlying_ice_samples.len(),
            "waterIceFractionOfVolatileInventory": water_ice_fraction_of_volatile_inventory,
            "basis": "static-pressure-temperature-phase-screening"
        })
    } else {
        let reason = if !water_dominated {
            "volatile-inventory-not-water-dominated"
        } else {
            "no-liquid-layer-under-overlying-ice"
        };
        serde_json::json!({
            "status": "not-indicated",
            "reason": reason,
            "liquidWaterSampleCount": liquid_water_samples.len(),
            "overlyingIceSampleCount": overlying_ice_samples.len(),
            "waterIceFractionOfVolatileInventory": water_ice_fraction_of_volatile_inventory,
            "screeningThresholdWaterIceFraction": 0.5,
            "basis": "static-pressure-temperature-phase-screening"
        })
    }
}

fn json_vec3(value: &serde_json::Value, key: &str) -> Option<[f64; 3]> {
    let values = value.get(key)?.as_array()?;
    if values.len() != 3 { return None; }
    Some([
        values[0].as_f64()?,
        values[1].as_f64()?,
        values[2].as_f64()?,
    ])
}

fn nbody_osculating_orbit(
    encounter_stage: Option<&serde_json::Value>,
    star_id: &str,
    planet_id: &str,
) -> Option<OsculatingOrbit> {
    let bodies = encounter_stage?
        .get("snapshot")?
        .get("integration")?
        .get("bodies")?
        .as_array()?;
    let star = bodies.iter().find(|body| body.get("id").and_then(serde_json::Value::as_str) == Some(star_id))?;
    let planet = bodies.iter().find(|body| body.get("id").and_then(serde_json::Value::as_str) == Some(planet_id))?;
    let star_mass = star.get("massKg")?.as_f64()?;
    let planet_mass = planet.get("massKg")?.as_f64()?;
    let star_position = json_vec3(star, "positionM")?;
    let planet_position = json_vec3(planet, "positionM")?;
    let star_velocity = json_vec3(star, "velocityMPerSecond")?;
    let planet_velocity = json_vec3(planet, "velocityMPerSecond")?;
    let r = [
        planet_position[0] - star_position[0],
        planet_position[1] - star_position[1],
        planet_position[2] - star_position[2],
    ];
    let v = [
        planet_velocity[0] - star_velocity[0],
        planet_velocity[1] - star_velocity[1],
        planet_velocity[2] - star_velocity[2],
    ];
    let radius = (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
    if !radius.is_finite() || radius <= 0.0 { return None; }
    let mu = 6.67430e-11 * (star_mass + planet_mass);
    let h = [
        r[1] * v[2] - r[2] * v[1],
        r[2] * v[0] - r[0] * v[2],
        r[0] * v[1] - r[1] * v[0],
    ];
    let h_squared = h[0] * h[0] + h[1] * h[1] + h[2] * h[2];
    let h_magnitude = h_squared.sqrt();
    let speed_squared = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    let specific_energy = 0.5 * speed_squared - mu / radius;
    let v_cross_h = [
        v[1] * h[2] - v[2] * h[1],
        v[2] * h[0] - v[0] * h[2],
        v[0] * h[1] - v[1] * h[0],
    ];
    let e_vector = [
        v_cross_h[0] / mu - r[0] / radius,
        v_cross_h[1] / mu - r[1] / radius,
        v_cross_h[2] / mu - r[2] / radius,
    ];
    let eccentricity = (e_vector[0] * e_vector[0]
        + e_vector[1] * e_vector[1]
        + e_vector[2] * e_vector[2]).sqrt();
    let inclination_rad = if h_magnitude > 0.0 {
        (-h[1] / h_magnitude).clamp(-1.0, 1.0).acos()
    } else { 0.0 };
    Some(OsculatingOrbit {
        semi_major_axis_m: if specific_energy < 0.0 {
            Some(-mu / (2.0 * specific_energy))
        } else { None },
        eccentricity,
        inclination_rad,
    })
}

/// TypeScript-compatible FNV-1a seed hash used by deterministic zonal flows.
fn hash_seed(seed: &str) -> u32 {
    let mut hash = 2_166_136_261_u32;
    for byte in seed.bytes() {
        hash ^= byte as u32;
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

fn disk_temperature_at(radius_m: f64, disk: &DiskModelParameters) -> f64 {
    let irradiation_fourth = disk.irradiation_factor * disk.stellar_luminosity_w
        / (4.0 * std::f64::consts::PI * STEFAN_BOLTZMANN * radius_m.powi(2));
    let boundary = (1.0 - (disk.stellar_radius_m / radius_m).sqrt()).max(0.0);
    let viscous_fourth = if disk.accretion_rate_kg_per_second > 0.0 {
        3.0 * 6.67430e-11 * disk.stellar_mass_kg * disk.accretion_rate_kg_per_second
            * boundary
            / (8.0 * std::f64::consts::PI * STEFAN_BOLTZMANN * radius_m.powi(3))
    } else { 0.0 };
    (irradiation_fourth.max(0.0) + viscous_fourth.max(0.0)).powf(0.25)
}

fn gas_scale_height_at(radius_m: f64, disk: &DiskModelParameters) -> f64 {
    let temperature = disk_temperature_at(radius_m, disk);
    let sound_speed = (BOLTZMANN * temperature
        / (disk.mean_molecular_weight * PROTON_MASS)).sqrt();
    let omega = (6.67430e-11 * disk.stellar_mass_kg / radius_m.powi(3)).sqrt();
    sound_speed / omega
}

/// Reproduce the reference engine's condensation-front and seed-dependent
/// turbulent zonal-flow pressure structures; no planetary orbits are injected.
fn derive_physical_pressure_bumps(
    disk: &DiskModelParameters,
    seed: &str,
) -> Result<Vec<crate::radial_disk_evolution::PressureBump>, String> {
    if seed.trim().is_empty() {
        return Err("Pressure-bump generation requires a non-empty formation seed.".into());
    }
    let inner = disk.inner_radius_m;
    let outer = disk.outer_radius_m;
    let inner_temperature = disk_temperature_at(inner, disk);
    let outer_temperature = disk_temperature_at(outer, disk);
    let log_span = (outer / inner).ln();
    let log_cell_ratio = log_span / 128.0;
    let minimum_width_factor = 2.0 * (log_cell_ratio.exp() - 1.0);
    let turbulence_amplitude = (0.25 + 0.1 * (1.0 / disk.alpha_viscosity).log10()).min(0.9);
    let fronts = [
        (170.0, 1.0), (90.0, 0.9), (70.0, 0.85), (30.0, 0.75), (20.0, 0.7),
    ];
    let mut bumps = Vec::new();
    for (temperature_k, relative_amplitude) in fronts {
        if temperature_k >= inner_temperature || temperature_k <= outer_temperature {
            continue;
        }
        let mut low = inner;
        let mut high = outer;
        for _ in 0..64 {
            let middle = (low * high).sqrt();
            if disk_temperature_at(middle, disk) > temperature_k {
                low = middle;
            } else {
                high = middle;
            }
        }
        let radius = (low * high).sqrt();
        let width = (2.5 * gas_scale_height_at(radius, disk))
            .max(minimum_width_factor * radius);
        bumps.push(crate::radial_disk_evolution::PressureBump {
            radius_m: radius,
            width_m: width,
            amplitude: turbulence_amplitude * relative_amplitude,
        });
    }

    let count = ((log_span * 1.5).round() as usize).clamp(6, 9);
    let mut state = hash_seed(&format!("{seed}|zonal-flow"));
    let mut random = || -> f64 {
        state ^= state.wrapping_shl(13);
        state ^= state >> 17;
        state ^= state.wrapping_shl(5);
        state as f64 / 4_294_967_296.0
    };
    let amplitude_base = (0.35 + 0.1 * (1.0 / disk.alpha_viscosity).log10()).min(0.95);
    for ordinal in 0..count {
        let jitter = (random() - 0.5) * 0.3;
        let fraction = ((ordinal as f64 + 0.5 + jitter) / count as f64).clamp(0.03, 0.97);
        let radius = inner * (fraction * log_span).exp();
        let width = (1.5 * gas_scale_height_at(radius, disk))
            .max(minimum_width_factor * radius);
        bumps.push(crate::radial_disk_evolution::PressureBump {
            radius_m: radius,
            width_m: width,
            amplitude: amplitude_base * (0.8 + 0.4 * random()),
        });
    }
    bumps.sort_by(|a, b| a.radius_m.total_cmp(&b.radius_m));
    Ok(bumps)
}

/// Copy the final orbit from the executed tidal lifecycle back into the
/// canonical formed-moon records used by the final planetary system.
fn circumplanetary_disk_snapshot_elapsed_seconds(
    pebble: Option<&PebbleAccretionPipelineResult>,
    fallback_seconds: f64,
) -> f64 {
    pebble.map(|result| result.elapsed_time_seconds)
        .unwrap_or(fallback_seconds)
        .max(1.0)
}

/// Convert the incoming circumstellar Stokes number to the denser CPD
/// using Epstein-regime St ∝ 1/Σ_g for the same physical grain population.
fn circumplanetary_epstein_stokes_number(
    incoming_stokes: f64,
    circumstellar_gas_surface_density_kg_m2: f64,
    circumplanetary_gas_surface_density_kg_m2: f64,
) -> Result<f64, String> {
    if !incoming_stokes.is_finite() || incoming_stokes < 0.0
        || !circumstellar_gas_surface_density_kg_m2.is_finite()
        || circumstellar_gas_surface_density_kg_m2 <= 0.0
        || !circumplanetary_gas_surface_density_kg_m2.is_finite()
        || circumplanetary_gas_surface_density_kg_m2 <= 0.0 {
        return Err("CPD Stokes conversion requires finite non-negative incoming Stokes number and positive gas surface densities.".into());
    }
    let local = incoming_stokes * circumstellar_gas_surface_density_kg_m2
        / circumplanetary_gas_surface_density_kg_m2;
    if !local.is_finite() || local > 1.0e4 {
        return Err(format!("Converted CPD Stokes number {local} is outside the supported Epstein-drag range."));
    }
    Ok(local)
}

fn apply_tidal_lifecycle_to_satellites(
    parent_id: &str,
    parent_mass_kg: f64,
    satellites: &mut [crate::satellite_formation::FormedSatellite],
    lifecycle: Option<&SatelliteSystemPipelineResult>,
) {
    let Some(lifecycle) = lifecycle else { return; };
    for moon in satellites {
        let Some(record) = lifecycle.satellites.iter().find(|record| {
            record.id == moon.id && record.parent_id == parent_id
        }) else { continue; };
        // The lifecycle is authoritative for accreted mass/radius as well as
        // N-body/tidal orbital state; propagate solid growth to final-system DTOs.
        moon.mass_kg = record.mass_kg;
        moon.physical_radius_m = record.physical_radius_m;
        // N-body-derived final elements take precedence over the initial Keplerian orbit.
        // Keep the prior period for unbound/near-parabolic states rather than creating NaN.
        if record.final_semi_major_axis_m.is_finite() && record.final_semi_major_axis_m > 0.0 {
            moon.semi_major_axis_m = record.final_semi_major_axis_m;
            moon.orbital_period_seconds = 2.0 * std::f64::consts::PI
                * (moon.semi_major_axis_m.powi(3)
                    / (6.67430e-11 * (parent_mass_kg + moon.mass_kg))).sqrt();
        }
        moon.eccentricity = record.eccentricity;
    }
}

/// Execute the currently implemented, physically modeled part of PSFE.
///
/// The envelope remains incomplete until the remaining formation stages have
/// real Rust implementations and are connected to this orchestrator.
pub fn run_formation_pipeline(
    request: &FormationRequest,
) -> Result<FormationResultEnvelope, String> {
    run_formation_pipeline_internal(request, 0.0, default_maximum_envelope_to_core_ratio(), default_maximum_envelope_to_core_ratio())
}

/// Run PSFE with a controlled envelope-growth feedback exponent.
pub fn run_formation_pipeline_with_runaway_accretion_exponent(
    request: &FormationRequest,
    runaway_accretion_exponent: f64,
) -> Result<FormationResultEnvelope, String> {
    run_formation_pipeline_internal(request, runaway_accretion_exponent, default_maximum_envelope_to_core_ratio(), default_maximum_envelope_to_core_ratio())
}

/// Run PSFE with explicit gas-envelope feedback and a shared envelope limit for all gas sinks.
pub fn run_formation_pipeline_with_gas_parameters(
    request: &FormationRequest,
    runaway_accretion_exponent: f64,
    maximum_envelope_to_core_ratio: f64,
) -> Result<FormationResultEnvelope, String> {
    run_formation_pipeline_internal(
        request, runaway_accretion_exponent,
        maximum_envelope_to_core_ratio, maximum_envelope_to_core_ratio,
    )
}

fn run_formation_pipeline_internal(
    request: &FormationRequest,
    runaway_accretion_exponent: f64,
    maximum_envelope_to_core_ratio: f64,
    fallback_maximum_envelope_to_core_ratio: f64,
) -> Result<FormationResultEnvelope, String> {
    if !runaway_accretion_exponent.is_finite() || runaway_accretion_exponent < 0.0 {
        return Err("Runaway accretion exponent must be finite and non-negative.".into());
    }
    if !maximum_envelope_to_core_ratio.is_finite() || maximum_envelope_to_core_ratio <= 0.0
        || !fallback_maximum_envelope_to_core_ratio.is_finite()
        || fallback_maximum_envelope_to_core_ratio <= 0.0 {
        return Err("Maximum envelope-to-core ratios must be finite and positive.".into());
    }
    request.validate()?;

    // The star evolves while its protoplanetary disk is still present.
    // The disk-era gravitational parameter uses the time-averaged assembled
    // stellar mass; endpoint stellar/planetary evolution below returns to the
    // final assembled mass and then applies the stellar mass-loss response.
    // Ten-cloud acceptance is intentionally triggered for this coupling:
    // it checks that the changed central mass does not destabilize population statistics.
    // Integrate the pre-main-sequence/MS track over the disk lifetime and use
    // its time-averaged luminosity as the irradiation boundary for this
    // stationary 1D/2D disk solver.
    let stellar_disk_irradiation = crate::stellar_tracks::build_stellar_disk_irradiation_history(
        &request.star.id,
        request.star.mass_kg,
        request.star.metallicity_solar,
        request.scenario.disk_lifetime_seconds,
        32,
    )?;

    let disk_input = RadialDiskEvolutionInput {
        disk: DiskModelParameters {
            stellar_mass_kg: stellar_disk_irradiation.average_stellar_mass_kg,
            stellar_luminosity_w: stellar_disk_irradiation.average_luminosity_w,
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

    // Resolve an initial inner-orbit interval in 2-D, then hand its azimuthal
    // averages to the long-timescale conservative 1-D radial disk solver.
    let mut disk_input = disk_input;
    // Match TypeScript's physical condensation fronts and deterministic zonal
    // flows. These structures concentrate dust; they are not hand-placed orbits.
    disk_input.options.pressure_bumps =
        derive_physical_pressure_bumps(&disk_input.disk, &request.seed)?;
    let physical_migration_traps = disk_input.options.pressure_bumps.iter().map(|bump| MigrationTrap {
        radius_m: bump.radius_m,
        width_m: bump.width_m,
        strength: (bump.amplitude * 3.0).clamp(4.0, 8.0),
    }).collect::<Vec<_>>();
    let mut disk = RadialDiskEvolution::new(disk_input.clone())?;
    let pre_hydro_snapshot = disk.snapshot();
    let mut hydrodynamics_diagnostics: Option<StageDiagnostics> = None;
    let mut hydrodynamics_snapshot: Option<serde_json::Value> = None;
    let initial_snapshot;
    let started = Instant::now();
    let mut radial_started = Instant::now();

    if request.solvers.enable_hydrodynamics {
        let radial_cells = pre_hydro_snapshot.gas_surface_density_kg_m2.len();
        let azimuthal_cells = request.solvers.azimuthal_cells;
        let radii = pre_hydro_snapshot.radial_edges_m.windows(2)
            .map(|edge| (edge[0] * edge[1]).sqrt())
            .collect::<Vec<_>>();
        let surface_profiles = radii.iter()
            .map(|radius| disk.surface_density_at(*radius))
            .collect::<Result<Vec<_>, _>>()?;
        let temperature_components = radii.iter()
            .map(|radius| disk.temperature_components_at(*radius))
            .collect::<Result<Vec<_>, _>>()?;
        let gas_orbital_velocity = radii.iter()
            .map(|radius| disk.gas_orbital_velocity_at(*radius))
            .collect::<Result<Vec<_>, _>>()?;
        let gas_surface_density = surface_profiles.iter().map(|profile| profile.0).collect::<Vec<_>>();
        let dust_surface_density = surface_profiles.iter().map(|profile| profile.1).collect::<Vec<_>>();
        let irradiation_temperature = temperature_components.iter().map(|profile| profile.0).collect::<Vec<_>>();
        let total_temperature = temperature_components.iter().map(|profile| profile.1).collect::<Vec<_>>();
        let inner_orbital_period = 2.0 * std::f64::consts::PI
            * (request.disk.inner_radius_m.powi(3)
                / (6.67430e-11 * stellar_disk_irradiation.average_stellar_mass_kg)).sqrt();
        let hydro_duration = request.scenario.solid_growth_duration_seconds
            .min(inner_orbital_period);

        let hydro_config = PolarHydroConfig {
            radial_cells,
            azimuthal_cells,
            inner_radius_m: request.disk.inner_radius_m,
            outer_radius_m: request.disk.outer_radius_m,
            stellar_mass_kg: stellar_disk_irradiation.average_stellar_mass_kg,
            adiabatic_index: 1.4,
            cfl: request.solvers.cfl.min(0.25),
            density_floor_kg_m2: 1e-12,
            pressure_floor_pa: 1e-12,
            maximum_time_step_seconds: request.solvers.maximum_time_step_seconds,
            alpha_viscosity: request.disk.alpha_viscosity,
            cooling_time_orbits: 1.0,
            irradiation_temperature_k: irradiation_temperature.iter().copied().sum::<f64>() / radial_cells as f64,
            irradiation_temperature_profile_k: irradiation_temperature,
            dust_stokes_number: request.disk.dust_stokes_number.unwrap_or(0.01),
            gas_to_dust_ratio: request.disk.gas_to_dust_ratio,
        };
        let hydro_initial = PolarHydroInitial {
            surface_density_kg_m2: gas_surface_density[0],
            temperature_k: total_temperature[0],
            surface_density_profile_kg_m2: gas_surface_density,
            temperature_profile_k: total_temperature,
            radial_velocity_m_per_second: 0.0,
            azimuthal_velocity_m_per_second: gas_orbital_velocity[0],
            radial_velocity_profile_m_per_second: vec![0.0; radial_cells],
            azimuthal_velocity_profile_m_per_second: gas_orbital_velocity.clone(),
            dust_surface_density_profile_kg_m2: dust_surface_density,
            dust_radial_velocity_profile_m_per_second: vec![0.0; radial_cells],
            dust_azimuthal_velocity_profile_m_per_second: gas_orbital_velocity,
            mean_molecular_weight: DEFAULT_MEAN_MOLECULAR_WEIGHT,
        };
        let mut hydro = PolarProtoplanetaryHydro::new(hydro_config, hydro_initial)?;
        let hydro_diagnostics = hydro.advance(hydro_duration)?;
        let hydro_snapshot = hydro.snapshot()?;
        hydrodynamics_diagnostics = Some(StageDiagnostics {
            stage: FormationStage::DiskHydrodynamics,
            wall_time_milliseconds: started.elapsed().as_secs_f64() * 1000.0,
            step_count: hydro_diagnostics.substeps as u64,
            mesh_cell_count: Some((radial_cells * azimuthal_cells) as u64),
            conservation: Some(ConservationDiagnostics {
                initial_mass_kg: Some(hydro_diagnostics.initial_gas_mass_kg + hydro_diagnostics.initial_dust_mass_kg),
                final_mass_kg: Some(hydro_diagnostics.gas_mass_kg + hydro_diagnostics.dust_mass_kg),
                mass_boundary_loss_kg: Some(
                    hydro_diagnostics.inner_boundary_mass_loss_kg
                    + hydro_diagnostics.outer_boundary_mass_loss_kg
                    + hydro_diagnostics.inner_dust_boundary_mass_loss_kg
                    + hydro_diagnostics.outer_dust_boundary_mass_loss_kg,
                ),
                mass_residual_kg: Some(
                    hydro_diagnostics.mass_conservation_error_kg
                    + hydro_diagnostics.dust_mass_conservation_error_kg,
                ),
                angular_momentum_residual: None,
                energy_residual_j: Some(hydro_diagnostics.energy_budget_residual_j),
            }),
            warnings: Vec::new(),
            caveats: vec![
                "The 2-D polar solver resolves the initial inner-orbit interval; its azimuthal averages are handed to the long-timescale 1-D radial solver.".into(),
                "This is a staged 2-D-to-1-D handoff, not a fully coupled 2-D planet-disc calculation throughout the disk lifetime.".into(),
            ],
        });
        hydrodynamics_snapshot = Some(serde_json::json!({
            "snapshot": hydro_snapshot.clone(),
            "diagnostics": hydro_diagnostics,
            "handoffDurationSeconds": hydro_duration,
        }));

        radial_started = Instant::now();
        let mut continued_input = disk_input;
        continued_input.initial = RadialDiskInitial {
            gas_surface_density_kg_m2: hydro_snapshot.radial_average_surface_density_kg_m2,
            dust_surface_density_kg_m2: hydro_snapshot.radial_average_dust_surface_density_kg_m2,
            dust_stokes_number: pre_hydro_snapshot.dust_stokes_number.clone(),
        };
        disk = RadialDiskEvolution::new(continued_input)?;
        let remaining_duration = (request.scenario.solid_growth_duration_seconds - hydro_duration).max(0.0);
        initial_snapshot = if remaining_duration > 0.0 {
            disk.advance(remaining_duration)?
        } else {
            disk.snapshot()
        };
    } else {
        radial_started = Instant::now();
        initial_snapshot = disk.advance(request.scenario.solid_growth_duration_seconds)?;
    }

    let radial_summary = disk.summary();
    let radial_elapsed_ms = radial_started.elapsed().as_secs_f64() * 1000.0;

    let radial_diagnostics = StageDiagnostics {
        stage: FormationStage::RadialDiskEvolution,
        wall_time_milliseconds: radial_elapsed_ms,
        step_count: 1,
        mesh_cell_count: Some(radial_summary.radial_cell_count as u64),
        conservation: Some(ConservationDiagnostics {
            initial_mass_kg: Some(radial_summary.initial_gas_mass_kg + radial_summary.initial_dust_mass_kg),
            final_mass_kg: Some(radial_summary.gas_mass_kg + radial_summary.dust_mass_kg),
            mass_boundary_loss_kg: Some(
                radial_summary.accreted_gas_kg
                    + radial_summary.accreted_dust_kg
                    + radial_summary.photoevaporated_gas_kg
                    + radial_summary.photoevaporated_dust_kg
                    + radial_summary.planet_accreted_gas_kg
                    + radial_summary.planetesimal_dust_transferred_kg
                    + radial_summary.planet_accreted_dust_kg,
            ),
            mass_residual_kg: Some(
                radial_summary.gas_mass_conservation_error_kg
                    + radial_summary.dust_mass_conservation_error_kg,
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

    let growth_started = Instant::now();
    let growth = evolve_dust(&DustGrowthInput {
        radial_edges_m: initial_snapshot.radial_edges_m.clone(),
        gas_surface_density_kg_m2: initial_snapshot.gas_surface_density_kg_m2.clone(),
        dust_surface_density_kg_m2: initial_snapshot.dust_surface_density_kg_m2.clone(),
        temperature_k: initial_snapshot.temperature_k.clone(),
        pressure_gradient: initial_snapshot.pressure_gradient.clone(),
        initial_stokes_number: initial_snapshot.dust_stokes_number.clone(),
        stellar_mass_kg: stellar_disk_irradiation.average_stellar_mass_kg,
        mean_molecular_weight: DEFAULT_MEAN_MOLECULAR_WEIGHT,
        alpha_viscosity: request.disk.alpha_viscosity,
        duration_seconds: request.scenario.solid_growth_duration_seconds,
        fragmentation_velocity_m_per_second: DEFAULT_FRAGMENTATION_VELOCITY_M_PER_SECOND,
    })?;
    disk.set_dust_stokes_profile(growth.cells.iter().map(|cell| cell.stokes_number.min(0.01)).collect())?;
    let grown_snapshot = disk.snapshot();
    let growth_disk_summary = disk.summary();
    let growth_elapsed_ms = growth_started.elapsed().as_secs_f64() * 1000.0;
    let growth_diagnostics = StageDiagnostics {
        stage: FormationStage::DustGrowth,
        wall_time_milliseconds: growth_elapsed_ms,
        step_count: 1,
        mesh_cell_count: Some(growth.cells.len() as u64),
        conservation: Some(ConservationDiagnostics {
            initial_mass_kg: Some(growth.initial_dust_mass_kg),
            final_mass_kg: Some(growth.final_dust_mass_kg),
            mass_boundary_loss_kg: Some(0.0),
            mass_residual_kg: Some(growth.final_dust_mass_kg - growth.initial_dust_mass_kg),
            angular_momentum_residual: None,
            energy_residual_j: None,
        }),
        warnings: Vec::new(),
        caveats: growth.caveats.clone(),
    };

    let planetesimal_started = Instant::now();
    let planetesimal_model = form_planetesimals(&PlanetesimalFormationInput {
        radial_edges_m: grown_snapshot.radial_edges_m.clone(),
        gas_surface_density_kg_m2: grown_snapshot.gas_surface_density_kg_m2.clone(),
        dust_surface_density_kg_m2: grown_snapshot.dust_surface_density_kg_m2.clone(),
        stokes_number: grown_snapshot.dust_stokes_number.clone(),
        pressure_gradient: grown_snapshot.pressure_gradient.clone(),
        alpha_viscosity: request.disk.alpha_viscosity,
        duration_seconds: request.scenario.solid_growth_duration_seconds,
        // Match the TypeScript streaming-instability calibration for the
        // reference engine: lower Stokes/metallicity thresholds and dust-ring
        // shoulders down to a pressure slope of -5.
        midplane_metallicity_threshold: 0.015,
        minimum_stokes_number: 5e-5,
        maximum_stokes_number: 1.0,
        conversion_timescale_seconds: 1.0e6 * 365.25 * 24.0 * 60.0 * 60.0,
        minimum_pressure_gradient: -5.0,
    })?;
    let transfer_requests = planetesimal_model.cells.iter().enumerate()
        .filter(|(_, cell)| cell.requested_planetesimal_mass_kg > 0.0)
        .map(|(index, cell)| DustTransferRequest {
            id: format!("streaming-instability-cell-{index}"),
            cell_index: index,
            requested_mass_kg: cell.requested_planetesimal_mass_kg,
        })
        .collect();
    let planetesimal_transfer = disk.transfer_dust_to_planetesimals_at_cells(transfer_requests)?;
    let planetesimal_disk_snapshot = disk.snapshot();
    let planetesimal_summary = disk.summary();
    let formed_mass = planetesimal_transfer.total_accreted_mass_kg;
    let planetesimal_elapsed_ms = planetesimal_started.elapsed().as_secs_f64() * 1000.0;
    let planetesimal_diagnostics = StageDiagnostics {
        stage: FormationStage::PlanetesimalFormation,
        wall_time_milliseconds: planetesimal_elapsed_ms,
        step_count: 1,
        mesh_cell_count: Some(planetesimal_model.cells.len() as u64),
        conservation: Some(ConservationDiagnostics {
            initial_mass_kg: Some(planetesimal_model.initial_solid_mass_kg),
            final_mass_kg: Some(planetesimal_disk_snapshot.dust_mass_kg),
            mass_boundary_loss_kg: Some(formed_mass),
            mass_residual_kg: Some(
                planetesimal_model.initial_solid_mass_kg
                    - planetesimal_disk_snapshot.dust_mass_kg
                    - formed_mass,
            ),
            angular_momentum_residual: None,
            energy_residual_j: None,
        }),
        warnings: Vec::new(),
        caveats: planetesimal_model.caveats.clone(),
    };

    let embryo_started = Instant::now();
    let mut planetesimal_mass_by_cell_kg = vec![0.0; grown_snapshot.radial_edges_m.len() - 1];
    for allocation in &planetesimal_transfer.allocations {
        planetesimal_mass_by_cell_kg[allocation.cell_index] += allocation.accreted_mass_kg;
    }
    let embryo_seeding = seed_embryos(&EmbryoSeedingInput {
        radial_edges_m: grown_snapshot.radial_edges_m.clone(),
        planetesimal_mass_by_cell_kg,
        maximum_embryos: request.scenario.maximum_embryos,
        minimum_seed_mass_kg: default_minimum_seed_mass_kg(),
        target_seed_mass_kg: default_target_seed_mass_kg(),
        maximum_cell_mass_fraction: 0.2,
        minimum_spacing_mutual_hill_radii: 8.0,
        stellar_mass_kg: stellar_disk_irradiation.average_stellar_mass_kg,
    })?;
    let embryo_elapsed_ms = embryo_started.elapsed().as_secs_f64() * 1000.0;
    let embryo_diagnostics = StageDiagnostics {
        stage: FormationStage::EmbryoSeeding,
        wall_time_milliseconds: embryo_elapsed_ms,
        step_count: embryo_seeding.embryos.len() as u64,
        mesh_cell_count: Some(embryo_seeding.remaining_mass_by_cell_kg.len() as u64),
        conservation: Some(ConservationDiagnostics {
            initial_mass_kg: Some(embryo_seeding.initial_planetesimal_mass_kg),
            final_mass_kg: Some(embryo_seeding.remaining_planetesimal_mass_kg),
            mass_boundary_loss_kg: Some(embryo_seeding.seeded_embryo_mass_kg),
            mass_residual_kg: Some(
                embryo_seeding.initial_planetesimal_mass_kg
                    - embryo_seeding.remaining_planetesimal_mass_kg
                    - embryo_seeding.seeded_embryo_mass_kg,
            ),
            angular_momentum_residual: None,
            energy_residual_j: None,
        }),
        warnings: Vec::new(),
        caveats: embryo_seeding.caveats.clone(),
    };

    let solid_accretion_started = Instant::now();
    let solid_accretion = accrete_solids(&SolidAccretionInput {
        radial_edges_m: grown_snapshot.radial_edges_m.clone(),
        planetesimal_mass_by_cell_kg: embryo_seeding.remaining_mass_by_cell_kg.clone(),
        embryos: embryo_seeding.embryos.iter().map(|embryo| SolidAccretionEmbryoInput {
            id: embryo.id.clone(),
            orbital_radius_m: embryo.orbital_radius_m,
            mass_kg: embryo.mass_kg,
        }).collect(),
        stellar_mass_kg: stellar_disk_irradiation.average_stellar_mass_kg,
        duration_seconds: request.scenario.embryo_accretion_duration_seconds,
        capture_timescale_seconds: default_capture_timescale_seconds(),
        feeding_zone_hill_radii: default_feeding_zone_hill_radii(),
    })?;
    let solid_accretion_elapsed_ms =
        solid_accretion_started.elapsed().as_secs_f64() * 1000.0;
    let solid_accretion_diagnostics = StageDiagnostics {
        stage: FormationStage::SolidAccretion,
        wall_time_milliseconds: solid_accretion_elapsed_ms,
        step_count: solid_accretion.embryos.len() as u64,
        mesh_cell_count: Some(solid_accretion.remaining_mass_by_cell_kg.len() as u64),
        conservation: Some(ConservationDiagnostics {
            initial_mass_kg: Some(solid_accretion.initial_planetesimal_mass_kg),
            final_mass_kg: Some(solid_accretion.remaining_planetesimal_mass_kg),
            mass_boundary_loss_kg: Some(solid_accretion.accreted_solid_mass_kg),
            mass_residual_kg: Some(
                solid_accretion.initial_planetesimal_mass_kg                    - solid_accretion.remaining_planetesimal_mass_kg
                    - solid_accretion.accreted_solid_mass_kg,
            ),
            angular_momentum_residual: None,
            energy_residual_j: None,
        }),
        warnings: Vec::new(),
        caveats: solid_accretion.caveats.clone(),
    };

    // Advance the residual disk lifetime through the live pebble/dust sink.
    let remaining_disk_lifetime_seconds = (
        request.scenario.disk_lifetime_seconds - request.scenario.solid_growth_duration_seconds
    ).max(0.0);
    let live_migration_options = if request.solvers.enable_migration {
        Some(LiveMigrationOptions {
            inner_radius_m: request.disk.inner_radius_m,
            outer_radius_m: request.disk.outer_radius_m,
            maximum_time_step_seconds: request.solvers.maximum_time_step_seconds,
            maximum_substeps: DEFAULT_MIGRATION_SUBSTEPS,
            gap_opening_threshold: DEFAULT_GAP_OPENING_THRESHOLD,
            inner_edge_trap_strength: DEFAULT_INNER_EDGE_TRAP_STRENGTH,
            migration_traps: physical_migration_traps.clone(),
            enable_planet_gap_feedback: false,
        })
    } else { None };
    let mut pebble_accretion_result: Option<PebbleAccretionPipelineResult> =
        if remaining_disk_lifetime_seconds > 0.0 {
            Some(evolve_pebble_accretion_with_migration_and_options(
                &mut disk, stellar_disk_irradiation.average_stellar_mass_kg, request.disk.alpha_viscosity,
                DEFAULT_MEAN_MOLECULAR_WEIGHT,
                &solid_accretion.embryos.iter().map(|embryo| PebbleAccretionBodyInput {
                    id: embryo.id.clone(), semi_major_axis_m: embryo.orbital_radius_m,
                    core_mass_kg: embryo.final_mass_kg,
                    // Preserve the embryo's dynamically stirred state from solid accretion;
                    // TypeScript forwards these values into live disk migration.
                    eccentricity: embryo.eccentricity,
                    inclination_rad: embryo.inclination_rad,
                    // TypeScript reference: 1e7 yr * (Mcore / 5 Mearth)^-3
                    // = 1.25e9 yr * (Mcore / Mearth)^-3.
                    kelvin_helmholtz_timescale_seconds:
                        1.25 * default_kelvin_helmholtz_normalization_seconds()
                            / (embryo.final_mass_kg / default_reference_core_mass_kg()).powi(3),
                }).collect::<Vec<_>>(),
                remaining_disk_lifetime_seconds,
                25_000.0 * 365.25 * 24.0 * 60.0 * 60.0, 256,
                live_migration_options.as_ref(),
                &PebbleCouplingOptions {
                    maximum_transport_stokes_number: 0.01,
                    shared_throughput: true,
                    global_flow_budget_fraction: 0.25,
                    runaway_accretion_exponent,
                    maximum_envelope_to_core_ratio,
                },
            )?)
        } else { None };
    let pebble_accretion_diagnostics = pebble_accretion_result.as_ref().map(|result| StageDiagnostics {
        stage: FormationStage::PebbleAccretion,
        wall_time_milliseconds: result.wall_time_milliseconds,
        step_count: result.step_count,
        mesh_cell_count: Some(result.final_disk_snapshot.dust_surface_density_kg_m2.len() as u64),
        conservation: Some(ConservationDiagnostics {
            initial_mass_kg: Some(result.initial_disk_dust_mass_kg),
            final_mass_kg: Some(result.final_disk_dust_mass_kg),
            mass_boundary_loss_kg: Some(result.mass_boundary_loss_kg),
            mass_residual_kg: Some(result.dust_mass_conservation_error_kg),
            angular_momentum_residual: None, energy_residual_j: None,
        }),
        warnings: Vec::new(), caveats: result.caveats.clone(),
    });
    let gas_accretion_started = Instant::now();
    let gas_mass_before_accretion_kg = pebble_accretion_result.as_ref()
        .map(|result| result.initial_disk_gas_mass_kg)
        .unwrap_or_else(|| disk.summary().gas_mass_kg);
    let gas_accretion_snapshot = if let Some(result) = pebble_accretion_result.as_ref() {
        GasAccretionSnapshot {
            requested_gas_mass_kg: result.requested_gas_mass_kg,
            accreted_gas_mass_kg: result.captured_gas_mass_kg,
            remaining_disk_gas_mass_kg: result.final_disk_gas_mass_kg,
            embryos: result.bodies.iter().map(|body| AccretedGasEmbryo {
                id: body.id.clone(),
                core_mass_kg: body.core_mass_kg,
                initial_core_mass_kg: body.initial_core_mass_kg,
                final_core_mass_kg: body.core_mass_kg,
                initial_envelope_mass_kg: body.initial_envelope_mass_kg,
                final_envelope_mass_kg: body.envelope_mass_kg,
                mean_local_gas_inventory_kg: Some(body.mean_local_gas_inventory_kg),
                mean_disk_temperature_k: Some(body.mean_disk_temperature_k),
                minimum_disk_temperature_k: Some(body.minimum_disk_temperature_k),
                maximum_disk_temperature_k: Some(body.maximum_disk_temperature_k),
                mean_shared_cell_gas_demand_kg: Some(body.mean_shared_cell_gas_demand_kg),
                mean_local_gas_supply_fraction: Some(body.mean_local_gas_supply_fraction),
                kelvin_helmholtz_timescale_seconds:
                    body.final_kelvin_helmholtz_timescale_seconds,
                requested_gas_mass_kg: body.requested_gas_mass_kg,
                accreted_gas_mass_kg: body.captured_gas_mass_kg,
                final_mass_kg: body.core_mass_kg + body.envelope_mass_kg,
                envelope_to_core_ratio: body.envelope_mass_kg / body.core_mass_kg,
            }).collect(),
            caveats: vec![
                "Gas envelopes grew inside the live pebble/disk coupling loop; no second post-coupling gas sink was applied.".into(),
                "The coupled gas model uses local annular supply and the TypeScript Machida/Kelvin–Helmholtz prescription; global shared-throughput competition between all embryos remains a parity item.".into(),
            ],
        }
    } else {
        let gas_plan = plan_gas_accretion(&GasAccretionInput {
            embryos: solid_accretion.embryos.iter().map(|embryo| GasAccretionEmbryoInput {
                id: embryo.id.clone(),
                orbital_radius_m: embryo.orbital_radius_m,
                core_mass_kg: embryo.final_mass_kg,
            }).collect(),
            duration_seconds: request.scenario.embryo_accretion_duration_seconds,
            kelvin_helmholtz_normalization_seconds:
                default_kelvin_helmholtz_normalization_seconds(),
            reference_core_mass_kg: default_reference_core_mass_kg(),
            maximum_envelope_to_core_ratio: fallback_maximum_envelope_to_core_ratio,
        })?;
        let gas_transfer = disk.accrete_gas_at_radii(
            gas_plan.requests.iter().map(|request| DiskGasAccretionRequest {
                id: request.id.clone(),
                radius_m: request.orbital_radius_m,
                requested_mass_kg: request.requested_gas_mass_kg,
            }).collect(),
        )?;
        GasAccretionSnapshot {
            requested_gas_mass_kg: gas_transfer.total_requested_mass_kg,
            accreted_gas_mass_kg: gas_transfer.total_accreted_mass_kg,
            remaining_disk_gas_mass_kg: disk.summary().gas_mass_kg,
            embryos: gas_plan.requests.iter().zip(&gas_transfer.allocations)
                .map(|(request, allocation)| AccretedGasEmbryo {
                    id: request.id.clone(),
                    core_mass_kg: request.core_mass_kg,
                    initial_core_mass_kg: request.core_mass_kg,
                    final_core_mass_kg: request.core_mass_kg,
                    initial_envelope_mass_kg: 0.0,
                    final_envelope_mass_kg: allocation.accreted_mass_kg,
                    mean_local_gas_inventory_kg: None,
                    mean_disk_temperature_k: None,
                    minimum_disk_temperature_k: None,
                    maximum_disk_temperature_k: None,
                    mean_shared_cell_gas_demand_kg: None,
                    mean_local_gas_supply_fraction: None,
                    kelvin_helmholtz_timescale_seconds:
                        request.kelvin_helmholtz_timescale_seconds,
                    requested_gas_mass_kg: request.requested_gas_mass_kg,
                    accreted_gas_mass_kg: allocation.accreted_mass_kg,
                    final_mass_kg: request.core_mass_kg + allocation.accreted_mass_kg,
                    envelope_to_core_ratio:
                        allocation.accreted_mass_kg / request.core_mass_kg,
                }).collect(),
            caveats: gas_plan.caveats.clone(),
        }
    };
    let gas_disk_summary = disk.summary();
    let gas_accretion_elapsed_ms =
        gas_accretion_started.elapsed().as_secs_f64() * 1000.0;
    let gas_accretion_diagnostics = StageDiagnostics {
        stage: FormationStage::GasAccretion,
        wall_time_milliseconds: pebble_accretion_result.as_ref()
            .map(|result| result.gas_wall_time_milliseconds)
            .unwrap_or(gas_accretion_elapsed_ms),
        step_count: pebble_accretion_result.as_ref()
            .map(|result| result.step_count)
            .unwrap_or(gas_accretion_snapshot.embryos.len() as u64),
        mesh_cell_count: Some(grown_snapshot.gas_surface_density_kg_m2.len() as u64),
        conservation: Some(ConservationDiagnostics {
            initial_mass_kg: Some(gas_mass_before_accretion_kg),
            final_mass_kg: Some(gas_disk_summary.gas_mass_kg),
            mass_boundary_loss_kg: Some(gas_accretion_snapshot.accreted_gas_mass_kg),
            mass_residual_kg: Some(
                pebble_accretion_result.as_ref()
                    .map(|result| result.gas_mass_conservation_error_kg)
                    .unwrap_or(
                        gas_mass_before_accretion_kg
                            - gas_disk_summary.gas_mass_kg
                            - gas_accretion_snapshot.accreted_gas_mass_kg,
                    ),
            ),
            angular_momentum_residual: None,
            energy_residual_j: None,
        }),
        warnings: Vec::new(),
        caveats: gas_accretion_snapshot.caveats.clone(),
    };

    // Prefer the migration snapshot produced inside the live disk/pebble/gas loop.
    // The frozen-disk solver below is retained only as a fallback when no residual
    // live-disk coupling interval was available.
    let (migration_diagnostics, migration_stage_snapshot, migration_caveats) =
        if !request.solvers.enable_migration {
            (None, None, vec![
                "Orbital migration was disabled by SolverSettings.enableMigration.".into(),
            ])
        } else if gas_accretion_snapshot.embryos.is_empty() {
            let diagnostic = StageDiagnostics {
                stage: FormationStage::OrbitalMigration,
                wall_time_milliseconds: 0.0,
                step_count: 0,
                mesh_cell_count: Some(grown_snapshot.gas_surface_density_kg_m2.len() as u64),
                conservation: None,
                warnings: vec!["No seeded embryos were available for orbital migration.".into()],
                caveats: vec![
                    "The migration stage was skipped because embryo seeding produced no bodies.".into(),
                ],
            };
            (Some(diagnostic), Some(serde_json::json!({
                "stage": "orbital-migration",
                "skipped": true,
                "reason": "no-seeded-embryos",
            })), Vec::new())
        } else if let Some(live_migration) = pebble_accretion_result.as_ref()
            .and_then(|result| result.migration_snapshot.as_ref()) {
            // TypeScript performs a final full-disk-lifetime migration pass after
            // dispersing the gas disk (initialGasFraction = 0). It keeps the
            // semimajor axes from live coupling and carries forward the embryo
            // eccentricity/inclination from solid accretion into the N-body handoff.
            let migration_started = Instant::now();
            let migration_disk_snapshot = disk.snapshot();
            let migration_mesh_cell_count =
                migration_disk_snapshot.radial_edges_m.len().saturating_sub(1) as u64;
            let migration_bodies = live_migration.bodies.iter().map(|migrated| {
                let source = solid_accretion.embryos.iter()
                    .find(|embryo| embryo.id == migrated.id)
                    .ok_or_else(|| format!("Missing solid-accretion orbital state for {}.", migrated.id))?;
                Ok(MigrationBodyInput {
                    id: migrated.id.clone(),
                    mass_kg: migrated.mass_kg,
                    semi_major_axis_m: migrated.semi_major_axis_m,
                    eccentricity: source.eccentricity,
                    inclination_rad: source.inclination_rad,
                })
            }).collect::<Result<Vec<_>, String>>()?;
            let migration_duration_seconds = request.scenario.disk_lifetime_seconds;
            let migration = evolve_orbital_migration(&OrbitalMigrationInput {
                stellar_mass_kg: stellar_disk_irradiation.average_stellar_mass_kg,
                alpha_viscosity: request.disk.alpha_viscosity,
                // The evolved finite-volume mesh is authoritative: logarithmic
                // edge construction can differ from requested radii by rounding.
                inner_radius_m: migration_disk_snapshot.radial_edges_m[0],
                outer_radius_m: *migration_disk_snapshot.radial_edges_m.last()
                    .ok_or_else(|| "Migration disk mesh is empty.".to_string())?,
                radial_edges_m: migration_disk_snapshot.radial_edges_m,
                // The reference's final migration call explicitly sets
                // initialGasFraction to zero after disk dispersal.
                gas_surface_density_kg_m2: vec![0.0; migration_mesh_cell_count as usize],
                temperature_k: migration_disk_snapshot.temperature_k,
                bodies: migration_bodies,
                duration_seconds: migration_duration_seconds,
                maximum_time_step_seconds: request.solvers.maximum_time_step_seconds.min(1.0e10),
                maximum_substeps: DEFAULT_MIGRATION_SUBSTEPS,
                gap_opening_threshold: DEFAULT_GAP_OPENING_THRESHOLD,
                inner_edge_trap_strength: DEFAULT_INNER_EDGE_TRAP_STRENGTH,
                migration_traps: physical_migration_traps.clone(),
            })?;
            let migration_elapsed_ms = migration_started.elapsed().as_secs_f64() * 1000.0;
            let mut caveats = migration.caveats.clone();
            caveats.push(
                "Final orbital migration mirrors the TypeScript post-dispersal pass: the live-coupling semimajor axes are retained while the cleared gas disk applies no further gas torque.".into()
            );
            let diagnostic = StageDiagnostics {
                stage: FormationStage::OrbitalMigration,
                wall_time_milliseconds: migration_elapsed_ms,
                step_count: migration.substep_count,
                mesh_cell_count: Some(migration_mesh_cell_count),
                conservation: None,
                warnings: Vec::new(),
                caveats: caveats.clone(),
            };
            (Some(diagnostic), Some(serde_json::json!({
                "stage": "orbital-migration",
                "snapshot": migration,
                "coupling": "post-dispersal-zero-gas-migration",
                "liveDiskCouplingSnapshot": live_migration,
            })), caveats)
        } else {
            let migration_started = Instant::now();
            let migration_disk_snapshot = disk.snapshot();
            let migration_mesh_cell_count =
                migration_disk_snapshot.radial_edges_m.len().saturating_sub(1) as u64;
            let migration_duration_seconds = request.scenario.disk_lifetime_seconds
                .min(request.scenario.embryo_accretion_duration_seconds);
            let migration_maximum_step_seconds = request.solvers.maximum_time_step_seconds
                .min(migration_duration_seconds / DEFAULT_MIGRATION_STEP_COUNT);
            let migration = evolve_orbital_migration(&OrbitalMigrationInput {
                stellar_mass_kg: stellar_disk_irradiation.average_stellar_mass_kg,
                alpha_viscosity: request.disk.alpha_viscosity,
                // Use the actual finite-volume boundaries rather than nominal
                // input radii, which can differ by floating-point mesh construction.
                inner_radius_m: migration_disk_snapshot.radial_edges_m[0],
                outer_radius_m: *migration_disk_snapshot.radial_edges_m.last()
                    .ok_or_else(|| "Migration disk mesh is empty.".to_string())?,
                radial_edges_m: migration_disk_snapshot.radial_edges_m,
                gas_surface_density_kg_m2: migration_disk_snapshot.gas_surface_density_kg_m2,
                temperature_k: migration_disk_snapshot.temperature_k,
                bodies: solid_accretion.embryos.iter().zip(&gas_accretion_snapshot.embryos)
                    .map(|(solid_embryo, embryo)| MigrationBodyInput {
                        id: embryo.id.clone(),
                        mass_kg: embryo.final_mass_kg,
                        semi_major_axis_m: solid_embryo.orbital_radius_m,
                        // The current seeding contract has no e/i state. Until
                        // that contract is extended, migration starts circular
                        // and coplanar rather than inventing orbital dispersion.
                        eccentricity: 0.0,
                        inclination_rad: 0.0,
                    }).collect(),
                duration_seconds: migration_duration_seconds,
                maximum_time_step_seconds: migration_maximum_step_seconds,
                maximum_substeps: DEFAULT_MIGRATION_SUBSTEPS,
                gap_opening_threshold: DEFAULT_GAP_OPENING_THRESHOLD,
                inner_edge_trap_strength: DEFAULT_INNER_EDGE_TRAP_STRENGTH,
                migration_traps: physical_migration_traps.clone(),
            })?;
            let migration_elapsed_ms = migration_started.elapsed().as_secs_f64() * 1000.0;
            let mut caveats = migration.caveats.clone();
            caveats.push(
                "This standalone fallback is used only when no residual live-disk coupling interval was available; migration is not coupled to disk dispersal in this fallback.".into()
            );
            caveats.push(
                "Seeded embryos currently have no eccentricity/inclination fields; this stage initializes their migration as circular and coplanar.".into()
            );
            let diagnostic = StageDiagnostics {
                stage: FormationStage::OrbitalMigration,
                wall_time_milliseconds: migration_elapsed_ms,
                step_count: migration.substep_count,
                mesh_cell_count: Some(migration_mesh_cell_count),
                // The disk is frozen, so reporting a closed angular-momentum
                // budget here would be misleading.
                conservation: None,
                warnings: Vec::new(),
                caveats: caveats.clone(),
            };
            (Some(diagnostic), Some(serde_json::json!({
                "stage": "orbital-migration",
                "snapshot": migration,
            })), caveats)
        };

    // A detected contact is converted only when the caller supplied material and
    // orbital closure parameters for an explicitly selected target body.
    let mut detected_impact_closures: Vec<crate::collision_impact::CollisionImpactClosureResult> = Vec::new();
    let mut detected_post_impact_transitions: Vec<crate::post_impact::PostImpactTransitionResult> = Vec::new();
    let mut detected_post_impact_continuations: Vec<crate::post_impact::PostImpactContinuationResult> = Vec::new();
    // Direct gravity starts from the migrated orbital architecture. Random orbital
    // phases are reproducible and isolated from all other PSFE RNG streams.
    let (encounter_diagnostics, encounter_stage_snapshot, encounter_caveats) =
        if !request.solvers.enable_encounters {
            (None, None, vec![
                "N-body encounters were disabled by SolverSettings.enableEncounters.".into(),
            ])
        } else if let Some(migration_snapshot_value) = migration_stage_snapshot.as_ref()
            .and_then(|value| value.get("snapshot")) {
            let migration_snapshot: crate::orbital_migration::MigrationSnapshot =
                serde_json::from_value(migration_snapshot_value.clone())
                    .map_err(|error| format!("Could not decode migration snapshot for N-body hand-off: {error}"))?;
            let encounter_started = Instant::now();
            let mut encounter = integrate_migrated_system(
                &migration_snapshot,
                &request.star.id,
                stellar_disk_irradiation.average_stellar_mass_kg,
                &request.seed,
                request.scenario.encounter_integration_seconds,
                1.0e6,
                100_000,
            )?;
            // Physical collision radii are never inferred from mass alone. The star
            // radius is already part of StellarInput; every planet radius must be
            // explicitly supplied by the upstream structure model/caller.
            let mut collision_radii = request.collision_radii_m.clone();
            collision_radii.insert(request.star.id.clone(), request.star.radius_m);
            let has_complete_collision_radii = encounter.initial_state.bodies.iter()
                .all(|body| collision_radii.contains_key(&body.id));
            let collision_detection = if has_complete_collision_radii {
                let bodies = encounter.initial_state.bodies.iter().map(|body| {
                    let radius = collision_radii.get(&body.id).copied()
                        .ok_or_else(|| format!("Missing physical radius for N-body body '{}'.", body.id))?;
                    Ok(crate::collision::CollisionBody {
                        body: body.clone(),
                        physical_radius_m: radius,
                    })
                }).collect::<Result<Vec<_>, String>>()?;
                let result = crate::n_body::integrate_n_body_with_collision_detection(
                    &crate::n_body::CollisionAwareNBodyInput {
                        bodies,
                        time_step_seconds: encounter.time_step_seconds,
                        steps: encounter.integration.steps_completed,
                    },
                )?;
                encounter.integration = result.integration.clone();
                Some(result)
            } else {
                None
            };
            let elapsed_ms = encounter_started.elapsed().as_secs_f64() * 1000.0;
            let mut encounter_caveats = encounter.caveats.clone();
            if let Some(result) = &collision_detection {
                encounter_caveats.extend(result.integration.caveats.clone());
                if result.halted_by_collision {
                    if let Some(collision) = result.first_collision.as_ref() {
                        if let Some(settings) = request.collision_impact_settings.iter().find(|settings| {
                            settings.target_body_id == collision.body_a_id
                                || settings.target_body_id == collision.body_b_id
                        }) {
                            let closure = crate::collision_impact::resolve_collision_with_impact_closure(
                                &crate::collision_impact::CollisionImpactClosureInput {
                                    collision: collision.clone(),
                                    target_body_id: settings.target_body_id.clone(),
                                    disruption_specific_energy_j_per_kg: settings.disruption_specific_energy_j_per_kg,
                                    parent_semi_major_axis_m: settings.parent_semi_major_axis_m,
                                    stellar_mass_kg: stellar_disk_irradiation.average_stellar_mass_kg,
                                    debris_bulk_density_kg_m3: settings.debris_bulk_density_kg_m3,
                                    ejecta_speed_fraction_of_escape: settings.ejecta_speed_fraction_of_escape,
                                },
                            )?;
                            detected_impact_closures.push(closure.clone());

                            // Materialize the post-impact state only when the caller supplies
                            // the remnant radius and, when needed, an explicit satellite Cartesian state.
                            if let Some(remnant_radius_m) = settings.post_impact_remnant_radius_m {
                                let satellite_mass = closure.impact_and_satellite.satellite_formation.satellite_mass_kg;
                                let satellite_tolerance = closure.impact_and_satellite.impact.total_mass_before_kg.abs().max(1.0) * 1.0e-10;
                                let satellite_requires_state = satellite_mass > satellite_tolerance;
                                let satellite_state_supplied = settings.post_impact_satellite_body.is_some();
                                if satellite_requires_state != satellite_state_supplied {
                                    encounter_caveats.push(
                                        "Post-impact transition was not materialized: postImpactSatelliteBody must be supplied exactly when the satellite ledger contains a non-zero resolved satellite mass.".into()
                                    );
                                } else {
                                    let remnant_id = format!("{}-{}-remnant", collision.body_a_id, collision.body_b_id);
                                    let transition = crate::post_impact::transition_to_post_impact_state(
                                        &crate::post_impact::PostImpactTransitionInput {
                                            pre_impact_bodies: encounter.integration.bodies.clone(),
                                            impact: closure.clone(),
                                            remnant_id,
                                            remnant_radius_m,
                                            satellite_body: settings.post_impact_satellite_body.clone(),
                                            debris_bodies: settings.post_impact_debris_bodies.clone(),
                                        },
                                    )?;
                                    let unresolved_mass = transition.unresolved_debris_mass_kg;
                                    let mass_tolerance = transition.total_mass_before_kg.abs().max(1.0) * 1.0e-10;
                                    detected_post_impact_transitions.push(transition.clone());

                                    if unresolved_mass <= mass_tolerance {
                                        let remaining_seconds = (
                                            request.scenario.encounter_integration_seconds
                                                - encounter.integration.elapsed_time_seconds
                                        ).max(0.0);
                                        let remaining_steps = (remaining_seconds / encounter.time_step_seconds).floor() as u64;
                                        if remaining_steps > 0 {
                                            let continuation = crate::post_impact::continue_post_impact_nbody(
                                                &crate::post_impact::PostImpactContinuationInput {
                                                    transition,
                                                    time_step_seconds: encounter.time_step_seconds,
                                                    steps: remaining_steps,
                                                },
                                            )?;
                                            detected_post_impact_continuations.push(continuation);
                                        } else {
                                            encounter_caveats.push(
                                                "Post-impact state was built, but no complete N-body timestep remained in the requested encounter interval.".into()
                                            );
                                        }
                                    } else {
                                        encounter_caveats.push(format!(
                                            "Post-impact state was built with {:.6e} kg unresolved debris; N-body continuation is withheld because the current solver cannot gravitationally evolve that debris ledger.",
                                            unresolved_mass
                                        ));
                                    }
                                }
                            } else {
                                encounter_caveats.push(
                                    "Giant-impact closure was computed, but post-impact state materialization requires explicit collisionImpactSettings.postImpactRemnantRadiusM.".into()
                                );
                            }
                        } else {
                            encounter_caveats.push(
                                "A physical-radius contact was detected, but no matching collisionImpactSettings entry was supplied; no impact outcome was inferred.".into()
                            );
                        }
                    }
                }
            } else {
                encounter_caveats.push(
                    "Collision detection was not run: supply physical radii for every migrated planet in collisionRadiiM; the stellar radius is provided by StellarInput.".into()
                );
            }
            let diagnostic = StageDiagnostics {
                stage: FormationStage::NBodyEncounters,
                wall_time_milliseconds: elapsed_ms,
                step_count: encounter.integration.steps_completed,
                mesh_cell_count: Some(encounter.integration.bodies.len() as u64),
                conservation: Some(ConservationDiagnostics {
                    initial_mass_kg: Some(encounter.initial_state.total_mass_kg),
                    final_mass_kg: Some(encounter.initial_state.total_mass_kg),
                    mass_boundary_loss_kg: Some(0.0),
                    mass_residual_kg: Some(0.0),
                    angular_momentum_residual: Some(
                        (encounter.integration.final_angular_momentum_kg_m2_per_second.iter()
                            .zip(encounter.integration.initial_angular_momentum_kg_m2_per_second.iter())
                            .map(|(a,b)| (a-b).powi(2)).sum::<f64>()).sqrt()
                    ),
                    energy_residual_j: Some(
                        encounter.integration.final_energy_j - encounter.integration.initial_energy_j
                    ),
                }),
                warnings: Vec::new(),
                caveats: encounter_caveats.clone(),
            };
            let caveats = encounter_caveats;
            (Some(diagnostic), Some(serde_json::json!({
                "stage": "n-body-encounters",
                "snapshot": encounter,
                "collisionDetection": collision_detection,
                "detectedImpactClosures": detected_impact_closures.clone(),
                "postImpactTransitions": detected_post_impact_transitions.clone(),
                "postImpactContinuations": detected_post_impact_continuations.clone(),
            })), caveats)
        } else if request.solvers.enable_migration {
            let diagnostic = StageDiagnostics {
                stage: FormationStage::NBodyEncounters,
                wall_time_milliseconds: 0.0,
                step_count: 0,
                mesh_cell_count: None,
                conservation: None,
                warnings: vec!["N-body integration was skipped because migration produced no usable system snapshot.".into()],
                caveats: vec!["The N-body stage requires at least one migrated planet.".into()],
            };
            (Some(diagnostic), Some(serde_json::json!({
                "stage": "n-body-encounters",
                "skipped": true,
                "reason": "no-migrated-system",
            })), Vec::new())
        } else {
            (None, None, vec![
                "N-body integration requires the orbital architecture produced by the migration stage; migration is disabled.".into(),
            ])
        };

    // Explicit collision events are processed after the N-body hand-off.
    // This does not infer collisions: an upstream detector/caller must supply them.
    let impact_started = Instant::now();
    let mut impact_results: Vec<GiantImpactSatelliteResult> = Vec::with_capacity(request.impact_events.len());
    for event in &request.impact_events {
        impact_results.push(simulate_giant_impact_and_satellite(event)?);
    }
    for closure in &detected_impact_closures {
        impact_results.push(closure.impact_and_satellite.clone());
    }
    let impact_elapsed_ms = impact_started.elapsed().as_secs_f64() * 1000.0;
    let impact_diagnostics = if impact_results.is_empty() {
        None
    } else {
        let initial_mass_kg: f64 = impact_results.iter()
            .map(|result| result.impact.total_mass_before_kg).sum();
        let final_mass_kg: f64 = impact_results.iter().map(|result| {
            result.impact.remnant_mass_kg
                + result.satellite_formation.unbound_debris_mass_kg
                + result.satellite_formation.reaccreted_mass_kg
                + result.satellite_formation.ring_mass_kg
                + result.satellite_formation.satellite_mass_kg
                + result.satellite_formation.residual_debris_mass_kg
                + result.satellite_formation.unstable_debris_mass_kg
        }).sum();
        Some(StageDiagnostics {
            stage: FormationStage::GiantImpactFormation,
            wall_time_milliseconds: impact_elapsed_ms,
            step_count: impact_results.len() as u64,
            mesh_cell_count: None,
            conservation: Some(ConservationDiagnostics {
                initial_mass_kg: Some(initial_mass_kg),
                final_mass_kg: Some(final_mass_kg),
                mass_boundary_loss_kg: Some(0.0),
                mass_residual_kg: Some(initial_mass_kg - final_mass_kg),
                angular_momentum_residual: None,
                energy_residual_j: None,
            }),
            warnings: Vec::new(),
            caveats: vec![
                "Giant-impact outcomes are produced from explicit events and from N-body contacts only when physical radii and matching caller-supplied collision impact settings are available.".into(),
                "Impact and satellite outcomes use reduced-order closures, not SPH or resolved debris hydrodynamics.".into(),
                "Post-impact remnant states require an explicit remnant radius; formed satellites and debris particles require caller-supplied Cartesian states. N-body continuation runs when all debris mass is represented by resolved particles; otherwise the remaining mass stays in an explicit ledger.".into(),
            ],
        })
    };


    // Finalize the Rust-generated planetary system using the Rust atmosphere,
    // interior, thermal and stellar endpoint models. Rust is the production
    // physics source; regression tests validate deterministic outputs and invariants.
    let finalization_started = Instant::now();
    let stellar_evolution = evolve_star_to_endpoint(&StellarEvolutionInput {
        id: request.star.id.clone(),
        initial_mass_kg: request.star.mass_kg,
        initial_age_seconds: 0.0,
        endpoint_age_seconds: request.scenario.endpoint_age_seconds,
        metallicity_solar: Some(request.star.metallicity_solar),
    })?;

    let mut stellar_track = evolve_stellar_track(&StellarTrackInput {
        id: request.star.id.clone(),
        initial_mass_kg: request.star.mass_kg,
        age_seconds: request.scenario.endpoint_age_seconds,
        metallicity_solar: Some(request.star.metallicity_solar),
        neutron_star_birth_period_seconds: None,
        neutron_star_surface_field_tesla: None,
    })?;
    let mut stellar_evolution_record = serde_json::to_value(&stellar_evolution)
        .map_err(|error| format!("Could not serialize legacy stellar endpoint record: {error}"))?;
    stellar_evolution_record["stellarTrack"] = serde_json::to_value(&stellar_track)
        .map_err(|error| format!("Could not serialize extended stellar track: {error}"))?;
    stellar_evolution_record["stellarDiskIrradiationHistory"] =
        serde_json::to_value(&stellar_disk_irradiation)
            .map_err(|error| format!("Could not serialize stellar disk irradiation history: {error}"))?;
    let stellar_orbit_response = stellar_mass_loss_orbit_response(&stellar_track);
    let mut final_disk_snapshot = disk.snapshot();
    let migration_bodies = migration_stage_snapshot.as_ref()
        .and_then(|stage| stage.get("snapshot"))
        .and_then(|snapshot| snapshot.get("bodies"))
        .and_then(serde_json::Value::as_array);
    let snow_line_m = 2.7 * 1.495978707e11
        * (stellar_disk_irradiation.average_luminosity_w / 3.828e26).sqrt();
    let post_processing_embryos = gas_accretion_snapshot.embryos.iter().map(|gas_body| {
        let solid_body = solid_accretion.embryos.iter()
            .find(|body| body.id == gas_body.id);
        let migrated = migration_bodies.and_then(|bodies| bodies.iter()
            .find(|body| body.get("id").and_then(serde_json::Value::as_str) == Some(gas_body.id.as_str())));
        let semi_major_axis_m = migrated
            .and_then(|body| body.get("semiMajorAxisM").and_then(serde_json::Value::as_f64))
            .or_else(|| solid_body.map(|body| body.orbital_radius_m))
            .unwrap_or(request.disk.characteristic_radius_m);
        let eccentricity = migrated
            .and_then(|body| body.get("eccentricity").and_then(serde_json::Value::as_f64))
            .unwrap_or(0.0);        let inclination_rad = migrated
            .and_then(|body| body.get("inclinationRad").and_then(serde_json::Value::as_f64))
            .unwrap_or(0.0);
        // Composition is a deterministic condensation-zone closure. A richer
        // chemistry/opacity model remains a parity item against the TS reference.
        // Match ProtoplanetaryDisk.stateAt().composition.solids exactly:
        // inside the water snow line: 25% iron, 56.25% silicates, 18.75% carbonaceous;
        // outside: 20% iron, 45% silicates, 20% water ice, 15% carbonaceous.
        let solid_composition = if semi_major_axis_m < snow_line_m {
            PostProcessingComposition {
                iron: 0.25, silicates: 0.5625, water_ice: 0.0, carbonaceous: 0.1875,
            }
        } else {
            PostProcessingComposition {
                iron: 0.20, silicates: 0.45, water_ice: 0.20, carbonaceous: 0.15,
            }
        };
        PostProcessingEmbryo {
            id: gas_body.id.clone(),
            mass_kg: gas_body.core_mass_kg,
            semi_major_axis_m,
            eccentricity,
            inclination_rad,
            solid_composition,
        }
    }).collect::<Vec<_>>();
    let pre_accreted_envelopes = gas_accretion_snapshot.embryos.iter()
        .map(|body| (body.id.clone(), (body.final_mass_kg - body.core_mass_kg).max(0.0)))
        .collect::<std::collections::BTreeMap<_, _>>();
    let planetary_post_processing_input = PlanetaryPostProcessingInput {
        stellar_mass_kg: request.star.mass_kg,
        stellar_metallicity_solar: request.star.metallicity_solar,
        stellar_luminosity_w: stellar_disk_irradiation.average_luminosity_w,
        stellar_age_at_start_seconds: request.scenario.solid_growth_duration_seconds,
        endpoint_age_seconds: request.scenario.endpoint_age_seconds,
        remaining_disk_lifetime_seconds: remaining_disk_lifetime_seconds.max(1.0),
        disk_alpha_viscosity: request.disk.alpha_viscosity,
        radial_edges_m: final_disk_snapshot.radial_edges_m.clone(),
        gas_surface_density_kg_m2: final_disk_snapshot.gas_surface_density_kg_m2.clone(),
        temperature_k: final_disk_snapshot.temperature_k.clone(),
        embryos: post_processing_embryos,
        pre_accreted_envelope_mass_kg_by_body: Some(pre_accreted_envelopes),
    };
    let mut planetary_post_processing =
        post_process_planetary_system(&planetary_post_processing_input)?;

    // Враховуємо максимальний радіус зорі після початку формування планет.
    let stellar_track_at_planetary_start = evolve_stellar_track(&StellarTrackInput {
        id: format!("{}-engulfment-reference", request.star.id),
        initial_mass_kg: request.star.mass_kg,
        age_seconds: planetary_post_processing_input.stellar_age_at_start_seconds,
        metallicity_solar: Some(request.star.metallicity_solar),
        neutron_star_birth_period_seconds: None,
        neutron_star_surface_field_tesla: None,
    })?;
    let maximum_engulfment_is_after_planetary_start =
        stellar_track.maximum_engulfment_age_seconds
            >= planetary_post_processing_input.stellar_age_at_start_seconds;
    let stellar_radius_m = if maximum_engulfment_is_after_planetary_start {
        stellar_track.maximum_engulfment_radius_m
    } else {
        stellar_track_at_planetary_start.radius_m.unwrap_or(0.0)
    };
    let stellar_mass_at_engulfment_radius_kg = if maximum_engulfment_is_after_planetary_start {
        stellar_track.stellar_mass_at_maximum_engulfment_radius_kg
    } else {
        stellar_track_at_planetary_start.current_mass_kg
    };
    // Через адіабатичне розширення орбіти поглинання визначається максимумом добутку R*M,
    // а не найбільшим радіусом без урахування маси зорі в той самий момент.
    let stellar_orbit_factor = if stellar_mass_at_engulfment_radius_kg > 0.0 {
        stellar_track_at_planetary_start.current_mass_kg / stellar_mass_at_engulfment_radius_kg
    } else { 1.0 };
    let mut engulfed_planet_ids = Vec::new();
    let mut engulfed_planet_mass_kg = 0.0;
    let mut engulfed_solid_mass_kg = 0.0;
    let mut engulfed_nebular_gas_kg = 0.0;
    let mut engulfed_cpd_gas_kg = 0.0;
    let mut engulfed_cpd_energy_j = 0.0;
    if stellar_radius_m > 0.0 {
        for body in &planetary_post_processing.bodies {
            let periastron = body.semi_major_axis_m * stellar_orbit_factor
                * (1.0 - body.eccentricity);
            if periastron <= stellar_radius_m {
                engulfed_planet_ids.push(body.id.clone());
                engulfed_planet_mass_kg += body.final_mass_kg;
                engulfed_solid_mass_kg += body.solid_mass_kg;
                engulfed_nebular_gas_kg += body.nebular_gas_captured_kg;
                engulfed_cpd_gas_kg += body.circumplanetary_gas_accreted_kg;
                engulfed_cpd_energy_j += body.circumplanetary_accretion_energy_j;
            }
        }
    }
    if !engulfed_planet_ids.is_empty() {
        planetary_post_processing.bodies.retain(|body|
            !engulfed_planet_ids.iter().any(|id| id == &body.id));
        planetary_post_processing.total_solid_mass_kg =
            (planetary_post_processing.total_solid_mass_kg - engulfed_solid_mass_kg).max(0.0);
        planetary_post_processing.total_final_mass_kg =
            (planetary_post_processing.total_final_mass_kg - engulfed_planet_mass_kg).max(0.0);
        planetary_post_processing.total_gas_captured_kg =
            (planetary_post_processing.total_gas_captured_kg
                - engulfed_nebular_gas_kg).max(0.0);
        planetary_post_processing.total_circumplanetary_gas_accreted_kg =
            (planetary_post_processing.total_circumplanetary_gas_accreted_kg
                - engulfed_cpd_gas_kg).max(0.0);
        planetary_post_processing.total_circumplanetary_accretion_energy_j =
            (planetary_post_processing.total_circumplanetary_accretion_energy_j
                - engulfed_cpd_energy_j).max(0.0);
        planetary_post_processing.mass_transferred_to_star_kg += engulfed_planet_mass_kg;
        planetary_post_processing.caveats.push(format!(
            "{} планет поглинуто під час еволюції фотосфери зорі; {:.6e} кг перенесено до зоряного резервуара маси.",
            engulfed_planet_ids.len(), engulfed_planet_mass_kg
        ));
        let retained_engulfed_mass_kg =
            apply_engulfment_mass_to_track(&mut stellar_track, engulfed_planet_mass_kg)?;
        stellar_evolution_record["finalMassKg"] = serde_json::json!(stellar_track.current_mass_kg);
        stellar_evolution_record["massLostKg"] = serde_json::json!(stellar_track.mass_lost_kg);
        stellar_evolution_record["engulfedPlanetMassKg"] = serde_json::json!(engulfed_planet_mass_kg);
        stellar_evolution_record["retainedEngulfedMassKg"] = serde_json::json!(retained_engulfed_mass_kg);
        stellar_evolution_record["stellarTrack"] = serde_json::to_value(&stellar_track)
            .map_err(|error| format!("Could not serialize stellar track after engulfment: {error}"))?;
        stellar_evolution_record["engulfedPlanetMassKg"] =
            serde_json::json!(engulfed_planet_mass_kg);
        stellar_evolution_record["engulfedPlanetIds"] =
            serde_json::json!(engulfed_planet_ids);
    }

    // Build the residual planetesimal reservoirs after the final planetary bodies
    // have been post-processed. Early embryos that later merge or disappear must not
    // clear the long-lived asteroid/comet reservoirs as if they were surviving planets.
    let small_body_started = Instant::now();
    let small_body_reservoirs = if request.small_body_regions.is_empty() {
        None
    } else {
        let radial_edges_m = grown_snapshot.radial_edges_m.clone();
        let residual_solid_surface_density_kg_m2 =
            solid_accretion.remaining_mass_by_cell_kg.iter().enumerate()
                .map(|(index, mass)| {
                    let inner = radial_edges_m[index];
                    let outer = radial_edges_m[index + 1];
                    mass / (std::f64::consts::PI * (outer * outer - inner * inner))
                })
                .collect::<Vec<_>>();
        Some(build_reservoirs(&ReservoirInput {
            id: format!("{}-small-body-reservoirs", request.scenario.id),
            radial_edges_m,
            residual_solid_surface_density_kg_m2,
            regions: request.small_body_regions.clone(),
            ejected_bodies: None,
            stellar_mass_kg: Some(request.star.mass_kg),
            dynamical_planets: planetary_post_processing.bodies.iter().map(|body| DynamicalPlanetInput {
                id: body.id.clone(),
                mass_kg: body.final_mass_kg,
                semi_major_axis_m: body.semi_major_axis_m,
                eccentricity: body.eccentricity,
            }).collect(),
        })?)
    };
    let small_body_diagnostics = small_body_reservoirs.as_ref().map(|reservoirs| {
        StageDiagnostics {
            stage: FormationStage::SmallBodyReservoirs,
            wall_time_milliseconds: small_body_started.elapsed().as_secs_f64() * 1000.0,
            step_count: reservoirs.reservoirs.len() as u64,
            mesh_cell_count: Some(grown_snapshot.radial_edges_m.len().saturating_sub(1) as u64),
            conservation: Some(ConservationDiagnostics {
                initial_mass_kg: Some(reservoirs.initial_residual_disk_mass_kg),
                final_mass_kg: Some(
                    reservoirs.retained_reservoir_mass_kg
                        + reservoirs.unretained_reservoir_mass_kg
                        + reservoirs.unassigned_disk_mass_kg
                ),
                mass_boundary_loss_kg: Some(reservoirs.dynamically_cleared_mass_kg),
                mass_residual_kg: Some(reservoirs.mass_conservation_error_kg),
                angular_momentum_residual: None,
                energy_residual_j: None,
            }),
            warnings: Vec::new(),
            caveats: reservoirs.caveats.clone(),
        }
    });

    // Match TypeScript: circumplanetary formation consumes the live
    // pre-dispersal gas-coupling snapshot, not the post-dispersal disk state.
    let mut circumplanetary_disk_snapshot = pebble_accretion_result.as_ref()
        .map(|result| result.final_disk_snapshot.clone())
        .unwrap_or_else(|| final_disk_snapshot.clone());
    // Keep the pre-transfer circumstellar gas column for converting incoming
    // grain Stokes numbers into the local CPD Epstein-drag regime.
    let circumstellar_gas_surface_density_before_cpd =
        circumplanetary_disk_snapshot.gas_surface_density_kg_m2.clone();
    let satellite_systems = form_circumplanetary_satellite_systems(&CircumplanetaryFormationInput {
        stellar_mass_kg: request.star.mass_kg,
        mean_molecular_weight: Some(DEFAULT_MEAN_MOLECULAR_WEIGHT),
        feeding_zone_hill_radii: Some(2.5),
        radial_edges_m: circumplanetary_disk_snapshot.radial_edges_m.clone(),
        gas_surface_density_kg_m2: circumplanetary_disk_snapshot.gas_surface_density_kg_m2.clone(),
        dust_surface_density_kg_m2: circumplanetary_disk_snapshot.dust_surface_density_kg_m2.clone(),
        temperature_k: circumplanetary_disk_snapshot.temperature_k.clone(),
        dust_stokes_number: circumplanetary_disk_snapshot.dust_stokes_number.clone(),
        water_snow_line_radius_m: Some(snow_line_m),
        planets: planetary_post_processing.bodies.iter().map(|body| CircumplanetaryParent {
            id: body.id.clone(),
            mass_kg: body.final_mass_kg,
            radius_m: body.physical_radius_m,
            semi_major_axis_m: body.semi_major_axis_m,
            eccentricity: body.eccentricity,
            satellite_bulk_density_kg_m3: None,
        }).collect(),
        // TypeScript uses the elapsed live gas-coupling interval, not the
        // configured full disk lifetime, as the CPD evolution duration.
        disk_lifetime_seconds: pebble_accretion_result.as_ref()
            .map(|result| result.elapsed_time_seconds)
            .unwrap_or(request.scenario.solid_growth_duration_seconds)
            .max(1.0),
        // Do not export sub-kilometre numerical debris as resolved moons.
        // Smaller material remains in the residual CPD/ring small-body reservoirs;
        // this is a physical resolution boundary, not a cap on satellite count.
        minimum_satellite_mass_kg: Some(
            (4.0 / 3.0) * std::f64::consts::PI * 3_000.0 * 1_000.0_f64.powi(3),
        ),
        solid_capture_efficiency: None,
    })?;

    // Build statistical ring/debris populations only from the residual solid mass
    // already closed by the circumplanetary moon-formation ledger. Uncircularized
    // dust remains exclusively in the separate 2D CPD dust/accretion pipeline.
    let mut circumplanetary_small_body_by_parent =
        std::collections::BTreeMap::<String, crate::circumplanetary_small_bodies::CircumplanetarySmallBodyPopulation>::new();
    for cpd_planet in &satellite_systems.planets {
        let Some(formation) = cpd_planet.formation.as_ref() else { continue; };
        let parent = planetary_post_processing.bodies.iter()
            .find(|body| body.id == cpd_planet.parent_id)
            .ok_or_else(|| format!("Missing parent planet '{}' for circumplanetary small-body accounting.", cpd_planet.parent_id))?;
        let icy_regime = parent.semi_major_axis_m > snow_line_m;
        let population = build_circumplanetary_small_body_population(&CircumplanetarySmallBodyInput {
            parent_id: cpd_planet.parent_id.clone(),
            parent_radius_m: formation.parent_radius_m,
            fluid_roche_limit_m: formation.fluid_roche_limit_m,
            stable_outer_radius_m: formation.stable_outer_radius_m.min(formation.hill_radius_m / 3.0),
            bulk_density_kg_m3: if icy_regime { 1_800.0 } else { 3_000.0 },
            material_regime: if icy_regime { "icy-rock-mixed".into() } else { "rocky-silicate-metal-rich".into() },
            initial_disk_solid_mass_kg: formation.initial_disk_solid_mass_kg,
            formed_satellite_mass_kg: formation.formed_satellite_mass_kg,
            ring_reservoir_mass_kg: formation.ring_reservoir_mass_kg,
            remaining_disk_solid_mass_kg: formation.remaining_disk_solid_mass_kg,
        })?;
        circumplanetary_small_body_by_parent.insert(cpd_planet.parent_id.clone(), population);
    }
    let circumplanetary_small_body_populations = circumplanetary_small_body_by_parent
        .values().collect::<Vec<_>>();

    // Debit captured gas and solids from the canonical circumstellar disk state.
    // The corresponding mass is now held in CPD gas, formed moons and the
    // uncircularized CPD dust reservoir; it is not silently duplicated.
    circumplanetary_disk_snapshot.gas_surface_density_kg_m2 =
        satellite_systems.remaining_gas_surface_density_kg_m2.clone();
    circumplanetary_disk_snapshot.dust_surface_density_kg_m2 =
        satellite_systems.remaining_dust_surface_density_kg_m2.clone();
    if let Some(result) = pebble_accretion_result.as_mut() {
        result.final_disk_snapshot.gas_surface_density_kg_m2 =
            satellite_systems.remaining_gas_surface_density_kg_m2.clone();
        result.final_disk_snapshot.dust_surface_density_kg_m2 =
            satellite_systems.remaining_dust_surface_density_kg_m2.clone();
    } else {
        final_disk_snapshot.gas_surface_density_kg_m2 =
            satellite_systems.remaining_gas_surface_density_kg_m2.clone();
        final_disk_snapshot.dust_surface_density_kg_m2 =
            satellite_systems.remaining_dust_surface_density_kg_m2.clone();
    }

    // Seed the optional lifecycle with the moons actually formed from the evolved
    // circumplanetary disk. Their physical state is not reconstructed from caller
    // settings; explicit inputs supply only additional parent/tidal parameters.
    let generated_satellite_records = satellite_systems.planets.iter()
        .flat_map(|planet| planet.satellites.iter().map(move |moon| SatelliteLifecycleRecord {
            id: moon.id.clone(),
            parent_id: planet.parent_id.clone(),
            mass_kg: moon.mass_kg,
            physical_radius_m: moon.physical_radius_m,
            initial_semi_major_axis_m: moon.semi_major_axis_m,
            final_semi_major_axis_m: moon.semi_major_axis_m,
            eccentricity: moon.eccentricity,
            origin: moon.origin.clone(),
            tidal_evolution_index: None,
        }))
        .collect::<Vec<_>>();

    // Build 2D circumplanetary gas/dust initial states from the actual
    // captured CPD reservoirs. The 1D satellite-formation stage has already
    // converted its circularized solid fraction into moons; only its explicitly
    // uncircularized remainder is passed to the 2D dust solver, preventing
    // double-counting the same solids.
    let mut lifecycle_input = request.satellite_lifecycle.clone().unwrap_or_else(|| {
        SatelliteSystemPipelineInput {
            circumplanetary_formation: None,
            satellite_captures: Vec::new(),
            asteroid_captures: Vec::new(),
            encounter_captures: Vec::new(),
            ring_evolutions: Vec::new(),
            tidal_evolutions: Vec::new(),
            circumplanetary_accretion: Vec::new(),
            circumplanetary_disk_evolution: Vec::new(),
            circumplanetary_hydrodynamics_2d: Vec::new(),
            circumplanetary_dust_2d: Vec::new(),
            circumplanetary_solid_accretion: Vec::new(),
            satellite_dynamics: None,
            satellite_collision_resolution: None,
        }
    });
    let mut generated_cpd_count = 0usize;
    for cpd_planet in &satellite_systems.planets {
        if lifecycle_input.circumplanetary_hydrodynamics_2d.iter()
            .any(|request| request.parent_id == cpd_planet.parent_id) {
            continue;
        }
        let Some(parent) = planetary_post_processing.bodies.iter()
            .find(|body| body.id == cpd_planet.parent_id) else { continue; };
        let gas_mass = cpd_planet.captured_gas_mass_kg;
        let dust_mass = cpd_planet.uncircularized_solid_mass_kg;
        // A 2D dust solve requires a non-zero gas background and a material
        // reservoir. If either is absent, the valid outcome is no extra capture.
        if !gas_mass.is_finite() || gas_mass < 0.0
            || !dust_mass.is_finite() || dust_mass < 0.0
            || (gas_mass <= 0.0 && dust_mass <= 0.0) {
            continue;
        }
        let disk_cell = circumplanetary_disk_snapshot.radial_edges_m.windows(2)
            .position(|edge| parent.semi_major_axis_m >= edge[0] && parent.semi_major_axis_m < edge[1])
            .unwrap_or(circumplanetary_disk_snapshot.temperature_k.len().saturating_sub(1));
        let ambient_temperature = *circumplanetary_disk_snapshot.temperature_k.get(disk_cell)
            .ok_or_else(|| format!("No circumstellar temperature cell is available for CPD parent '{}'.", parent.id))?;
        let hill_radius = parent.semi_major_axis_m
            * (parent.final_mass_kg / (3.0 * request.star.mass_kg)).cbrt();
        let parent_density = parent.final_mass_kg
            / ((4.0 / 3.0) * std::f64::consts::PI * parent.physical_radius_m.powi(3));
        let satellite_density = if parent.semi_major_axis_m > snow_line_m { 1800.0 } else { 3000.0 };
        let roche_radius = 2.44 * parent.physical_radius_m
            * (parent_density / satellite_density).cbrt();
        let inner_radius = (1.05 * parent.physical_radius_m).max(1.02 * roche_radius);
        let sound_speed_squared = BOLTZMANN * ambient_temperature
            / (DEFAULT_MEAN_MOLECULAR_WEIGHT * PROTON_MASS);
        // Enforce the thin-disk regime required by the 2D alpha solver:
        // H/r = sqrt(c_s^2 r / GM_p) must remain below unity.
        let thin_disk_outer_limit = 0.8 * 6.67430e-11 * parent.final_mass_kg
            / sound_speed_squared;
        let outer_radius = (hill_radius / 3.0).min(thin_disk_outer_limit);
        if !hill_radius.is_finite() || !inner_radius.is_finite()
            || !outer_radius.is_finite() || outer_radius <= inner_radius {
            continue;
        }
        // Four radial/azimuthal zones retain the minimum supported 2D mesh.
        // Axisymmetric orbital advection is handled without an orbital CFL limit.
        let radial_cells = 4usize;
        let azimuthal_cells = 4usize;
        let radial_edges = (0..=radial_cells).map(|index| {
            inner_radius * (outer_radius / inner_radius).powf(index as f64 / radial_cells as f64)
        }).collect::<Vec<_>>();
        let annulus_area = std::f64::consts::PI * (outer_radius.powi(2) - inner_radius.powi(2));
        let cell_count = radial_cells * azimuthal_cells;
        let gas_sigma = gas_mass / annulus_area;
        let dust_sigma = dust_mass / annulus_area;
        let circumstellar_gas_sigma = *circumstellar_gas_surface_density_before_cpd
            .get(disk_cell)
            .ok_or_else(|| format!("No circumstellar gas-density cell is available for CPD parent '{}'.", parent.id))?;
        // A gas-free CPD has no aerodynamic drag: keep St=0 so the
        // solid solver uses only its explicitly modeled gravitational focusing.
        let local_cpd_stokes = if gas_sigma > 0.0 && circumstellar_gas_sigma > 0.0 {
            circumplanetary_epstein_stokes_number(
                cpd_planet.mean_incoming_stokes_number,
                circumstellar_gas_sigma,
                gas_sigma,
            )?
        } else { 0.0 };
        let temperature = vec![ambient_temperature; cell_count];
        let gas_id = format!("{}-auto-cpd-gas", parent.id);
        let dust_id = format!("{}-auto-cpd-dust", parent.id);
        let cpd_critical_core_mass = estimate_critical_core_mass_kg(ambient_temperature, 2.0);
        let cpd_effective_envelope_ratio = pre_runaway_envelope_to_core_ratio(
            parent.solid_mass_kg, cpd_critical_core_mass, maximum_envelope_to_core_ratio,
        );
        lifecycle_input.circumplanetary_hydrodynamics_2d.push(CircumplanetaryHydro2DRequest {
            parent_id: parent.id.clone(),
            input: CircumplanetaryHydro2DInput {
                id: gas_id.clone(),
                planet_mass_kg: parent.final_mass_kg,
                planet_radius_m: parent.physical_radius_m,
                radial_edges_m: radial_edges,
                azimuthal_cells,
                initial_gas_surface_density_kg_m2: vec![gas_sigma; cell_count],
                temperature_k: temperature.clone(),
                mean_molecular_weight: DEFAULT_MEAN_MOLECULAR_WEIGHT,
                alpha_viscosity: request.disk.alpha_viscosity,
                duration_seconds: circumplanetary_disk_snapshot_elapsed_seconds(
                    pebble_accretion_result.as_ref(), request.scenario.solid_growth_duration_seconds,
                ),
                photoevaporation_rate_kg_m2_s: None,
                planet_accretion_inner_boundary: Some(true),
                maximum_accreted_by_planet_mass_kg: Some((
                    cpd_effective_envelope_ratio * parent.solid_mass_kg
                        - parent.atmosphere.gas_envelope_mass_kg
                ).max(0.0)),
                maximum_time_steps: Some(2_000_000),
            },
        });
        if dust_mass > 0.0 {
            lifecycle_input.circumplanetary_dust_2d.push(CircumplanetaryDust2DRequest {
                id: dust_id,
                parent_id: parent.id.clone(),
                gas_disk_id: gas_id,
                temperature_k: temperature,
                mean_molecular_weight: DEFAULT_MEAN_MOLECULAR_WEIGHT,
                initial_dust_surface_density_kg_m2: vec![dust_sigma; cell_count],
                stokes_number: vec![local_cpd_stokes; cell_count],
                turbulent_schmidt_number: 1.0,
                duration_seconds: circumplanetary_disk_snapshot_elapsed_seconds(
                    pebble_accretion_result.as_ref(), request.scenario.solid_growth_duration_seconds,
                ),
                maximum_time_steps: Some(2_000_000),
            });
        }
        generated_cpd_count += 1;
    }

    // Capture, ring, tidal, 2D gas/dust and solid-growth stages now run in one
    // lifecycle graph seeded by the actual moons from the circumstellar disk.
    let should_run_satellite_lifecycle = request.satellite_lifecycle.is_some()
        || generated_cpd_count > 0;
    let satellite_lifecycle_result: Option<SatelliteSystemPipelineResult> =
        if should_run_satellite_lifecycle {
            Some(run_satellite_system_pipeline_with_seeded_satellites(
                &lifecycle_input, &generated_satellite_records,
            )?)
        } else { None };

    // Close the captured CPD material budget across the 1D moon-forming
    // disk, ring reservoir, 2D dust transport and the satellite-growth sink.
    let auto_cpd_gas_ids = satellite_systems.planets.iter()
        .map(|planet| format!("{}-auto-cpd-gas", planet.parent_id))
        .collect::<std::collections::HashSet<_>>();
    let auto_cpd_dust_ids = satellite_systems.planets.iter()
        .map(|planet| format!("{}-auto-cpd-dust", planet.parent_id))
        .collect::<std::collections::HashSet<_>>();
    let auto_gas_initial_kg: f64 = satellite_lifecycle_result.as_ref()
        .map(|lifecycle| lifecycle.circumplanetary_hydrodynamics_2d.iter()
            .filter(|record| auto_cpd_gas_ids.contains(&record.evolution.id))
            .map(|record| record.evolution.initial_gas_mass_kg).sum())
        .unwrap_or(0.0);
    let auto_gas_final_kg: f64 = satellite_lifecycle_result.as_ref()
        .map(|lifecycle| lifecycle.circumplanetary_hydrodynamics_2d.iter()
            .filter(|record| auto_cpd_gas_ids.contains(&record.evolution.id))
            .map(|record| record.evolution.final_gas_mass_kg).sum())
        .unwrap_or(0.0);
    let auto_gas_accreted_kg: f64 = satellite_lifecycle_result.as_ref()
        .map(|lifecycle| lifecycle.circumplanetary_hydrodynamics_2d.iter()
            .filter(|record| auto_cpd_gas_ids.contains(&record.evolution.id))
            .map(|record| record.evolution.accreted_by_planet_kg).sum())
        .unwrap_or(0.0);
    let auto_gas_photoevaporated_kg: f64 = satellite_lifecycle_result.as_ref()
        .map(|lifecycle| lifecycle.circumplanetary_hydrodynamics_2d.iter()
            .filter(|record| auto_cpd_gas_ids.contains(&record.evolution.id))
            .map(|record| record.evolution.photoevaporated_mass_kg).sum())
        .unwrap_or(0.0);
    // Передаём газ, прошедший внутреннюю границу автоматически созданного CPD, в оболочку родительской планеты.
    let mut cpd_gas_by_parent = std::collections::BTreeMap::<String, f64>::new();
    let mut cpd_gas_history_by_parent = std::collections::BTreeMap::<String, Vec<CircumplanetaryGasAccretionFrame>>::new();
    if let Some(lifecycle) = satellite_lifecycle_result.as_ref() {
        for record in &lifecycle.circumplanetary_hydrodynamics_2d {
            if auto_cpd_gas_ids.contains(&record.evolution.id) && record.evolution.accreted_by_planet_kg > 0.0 {
                *cpd_gas_by_parent.entry(record.parent_id.clone()).or_default() += record.evolution.accreted_by_planet_kg;
            }
        }
    }
    // The CPD inner-boundary gas is delivered to the envelope at this terminal
    // coupling point. Preserve the pre-delivery masses for the already-completed
    // orbital integration: CPD inflow momentum/torques are not resolved here.
    let pre_cpd_planet_masses = planetary_post_processing.bodies.iter()
        .map(|body| (body.id.clone(), body.final_mass_kg))
        .collect::<std::collections::BTreeMap<_, _>>();
    if let Some(lifecycle) = satellite_lifecycle_result.as_ref() {
        for record in &lifecycle.circumplanetary_hydrodynamics_2d {
            if auto_cpd_gas_ids.contains(&record.evolution.id) {
                if cpd_gas_history_by_parent.insert(record.parent_id.clone(), record.evolution.accretion_history.clone()).is_some() {
                    return Err(format!("More than one automatically generated CPD gas history was found for parent '{}'.", record.parent_id));
                }
            }
        }
    }
    crate::planetary_postprocessing::apply_circumplanetary_gas_accretion_history(
        &mut planetary_post_processing,
        &cpd_gas_history_by_parent,
        &cpd_gas_by_parent,
    )?;
    crate::planetary_postprocessing::apply_circumplanetary_gas_accretion(
        &mut planetary_post_processing, &cpd_gas_by_parent,
    )?;
    planetary_post_processing.total_circumplanetary_gas_accreted_kg =
        planetary_post_processing.bodies.iter()
            .map(|body| body.circumplanetary_gas_accreted_kg).sum();
    planetary_post_processing.total_circumplanetary_accretion_energy_j =
        planetary_post_processing.bodies.iter()
            .map(|body| body.circumplanetary_accretion_energy_j).sum();

    let captured_cpd_gas_kg = satellite_systems.total_captured_gas_mass_kg;
    let unprocessed_cpd_gas_kg = (captured_cpd_gas_kg - auto_gas_initial_kg).max(0.0);
    let cpd_gas_remaining_kg = unprocessed_cpd_gas_kg + auto_gas_final_kg;
    let cpd_gas_residual_kg = captured_cpd_gas_kg - unprocessed_cpd_gas_kg
        - auto_gas_final_kg - auto_gas_accreted_kg - auto_gas_photoevaporated_kg;

    let auto_dust_initial_kg: f64 = satellite_lifecycle_result.as_ref()
        .map(|lifecycle| lifecycle.circumplanetary_dust_2d.iter()
            .filter(|record| auto_cpd_dust_ids.contains(&record.id))
            .map(|record| record.evolution.initial_dust_mass_kg).sum())
        .unwrap_or(0.0);
    let auto_dust_final_kg: f64 = satellite_lifecycle_result.as_ref()
        .map(|lifecycle| lifecycle.circumplanetary_dust_2d.iter()
            .filter(|record| auto_cpd_dust_ids.contains(&record.id))
            .map(|record| record.evolution.final_dust_mass_kg).sum())
        .unwrap_or(0.0);
    let auto_dust_accreted_kg: f64 = satellite_lifecycle_result.as_ref()
        .map(|lifecycle| lifecycle.circumplanetary_dust_2d.iter()
            .filter(|record| auto_cpd_dust_ids.contains(&record.id))
            .map(|record| record.evolution.accreted_by_satellites_kg).sum())
        .unwrap_or(0.0);
    let cpd_ring_mass_kg: f64 = satellite_systems.planets.iter()
        .filter_map(|planet| planet.formation.as_ref())
        .map(|formation| formation.ring_reservoir_mass_kg).sum();
    let cpd_remaining_1d_solid_kg: f64 = satellite_systems.planets.iter()
        .filter_map(|planet| planet.formation.as_ref())
        .map(|formation| formation.remaining_disk_solid_mass_kg).sum();
    let cpd_uncircularized_solid_kg: f64 = satellite_systems.planets.iter()
        .map(|planet| planet.uncircularized_solid_mass_kg).sum();
    let cpd_unprocessed_uncircularized_kg =
        (cpd_uncircularized_solid_kg - auto_dust_initial_kg).max(0.0);
    let cpd_uncircularized_remaining_kg =
        cpd_unprocessed_uncircularized_kg + auto_dust_final_kg;
    let cpd_satellite_mass_kg = satellite_systems.total_satellite_mass_kg
        + auto_dust_accreted_kg;
    let captured_cpd_solid_kg = satellite_systems.total_captured_solid_mass_kg;
    let cpd_solid_accounted_kg = cpd_satellite_mass_kg + cpd_ring_mass_kg
        + cpd_remaining_1d_solid_kg + cpd_uncircularized_remaining_kg;
    let cpd_solid_residual_kg = captured_cpd_solid_kg - cpd_solid_accounted_kg;
    let cpd_gas_residual_relative = cpd_gas_residual_kg.abs() / captured_cpd_gas_kg.max(1.0);
    let cpd_solid_residual_relative = cpd_solid_residual_kg.abs() / captured_cpd_solid_kg.max(1.0);
    if cpd_gas_residual_relative > 1.0e-8 || cpd_solid_residual_relative > 1.0e-8 {
        return Err(format!(
            "Integrated CPD material ledger failed: gas residual={:.6e}, solid residual={:.6e}.",
            cpd_gas_residual_relative, cpd_solid_residual_relative
        ));
    }
    let circumplanetary_material_ledger = serde_json::json!({
        "capturedGasMassKg": captured_cpd_gas_kg,
        "unprocessedGasReservoirKg": unprocessed_cpd_gas_kg,
        "remainingGasIn2DCpdKg": auto_gas_final_kg,
        "gasAccretedByParentKg": auto_gas_accreted_kg,
        "gasPhotoevaporatedKg": auto_gas_photoevaporated_kg,
        "gasMassConservationErrorKg": cpd_gas_residual_kg,
        "capturedSolidMassKg": captured_cpd_solid_kg,
        "formedSatelliteMassKg": satellite_systems.total_satellite_mass_kg,
        "solidAccretedBySatellitesKg": auto_dust_accreted_kg,
        "ringReservoirMassKg": cpd_ring_mass_kg,
        "remainingOneDimensionalCpdSolidMassKg": cpd_remaining_1d_solid_kg,
        "uncircularizedSolidRemainingKg": cpd_uncircularized_remaining_kg,
        "solidMassConservationErrorKg": cpd_solid_residual_kg,
        "solidMassAccountedKg": cpd_solid_accounted_kg,
        "status": "closed-with-unprocessed-reservoirs-retained"
    });

    let adiabatic_orbit_expansion_factor = stellar_evolution
        .adiabatic_orbit_expansion_factor;
    let orbital_mass_loss_status = match stellar_orbit_response.get("regime").and_then(serde_json::Value::as_str) {
        Some("adiabatic-isotropic-mass-loss") => "adiabatic-expansion-applied",
        Some("impulsive-core-collapse") if stellar_track.natal_kick_velocity_m_s.is_some() => "impulsive-core-collapse-with-natal-kick",
        Some("impulsive-core-collapse") if stellar_orbit_response.get("bound").and_then(serde_json::Value::as_bool) == Some(false) => "planetary-orbit-unbound-after-core-collapse",
        Some("impulsive-core-collapse") => "impulsive-core-collapse-orbit-adjusted",
        Some("impulsive-core-collapse-with-natal-kick") => "impulsive-core-collapse-with-natal-kick",
        Some("compact-remnant-excluded") => "compact-remnant-excluded-orbit-unresolved",
        _ => "no-stellar-mass-loss",
    };
    // The TypeScript encounter solver starts from post-processed final planet
    // masses, not the earlier gas-coupling masses. Re-run the deterministic
    // N-body handoff with those masses for the final osculating elements.
    // Collision-stopped systems keep the collision-aware encounter result.
    let final_orbit_stage_snapshot = if request.solvers.enable_encounters {
        let collision_halted = encounter_stage_snapshot.as_ref()
            .and_then(|stage| stage.get("collisionDetection"))
            .and_then(|collision| collision.get("haltedByCollision"))
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false);
        if !collision_halted {
            if let Some(migration_value) = migration_stage_snapshot.as_ref()
                .and_then(|stage| stage.get("snapshot")) {
                let mut final_migration: crate::orbital_migration::MigrationSnapshot =
                    serde_json::from_value(migration_value.clone())
                        .map_err(|error| format!("Could not decode final migration state for post-processing N-body handoff: {error}"))?;
                for migrated in &mut final_migration.bodies {
                    if let Some(mass) = pre_cpd_planet_masses.get(&migrated.id) {
                        migrated.mass_kg = *mass;
                    }
                }
                let final_encounter = integrate_migrated_system(
                    &final_migration,
                    &request.star.id,
                    request.star.mass_kg,
                    &request.seed,
                    request.scenario.encounter_integration_seconds,
                    1.0e6,
                    100_000,
                )?;
                Some(serde_json::json!({
                    "stage": "final-n-body-orbit",
                    "snapshot": final_encounter,
                }))
            } else {
                encounter_stage_snapshot.clone()
            }
        } else {
            encounter_stage_snapshot.clone()
        }
    } else {
        encounter_stage_snapshot.clone()
    };

    // Preserve the original CPD annulus provenance for every directly formed moon.
    let satellite_source_annulus = satellite_systems.planets.iter()
        .flat_map(|system| system.satellites.iter())
        .map(|moon| (moon.id.clone(), moon.source_annulus_index))
        .collect::<std::collections::BTreeMap<_, _>>();
    let satellite_formation_inclination = satellite_systems.planets.iter()
        .flat_map(|system| system.satellites.iter())
        .map(|moon| (moon.id.clone(), moon.inclination_rad))
        .collect::<std::collections::BTreeMap<_, _>>();

    // Reuse the same planetary post-processing physics for every final satellite.
    // The satellite's parent-star orbit sets irradiation; the moon's own mass and
    // composition set its interior, atmosphere, material ledger and thermal state.
    let satellite_passports = if let Some(lifecycle) = satellite_lifecycle_result.as_ref() {
        let mut embryos = Vec::with_capacity(lifecycle.satellites.len());
        let mut satellite_cpd_temperature_by_id = std::collections::BTreeMap::new();
        let mut satellite_composition_source_by_id = std::collections::BTreeMap::new();
        for satellite in &lifecycle.satellites {
            // A lifecycle may also contain caller-supplied satellites orbiting an
            // external parent that is not part of this generated stellar system.
            // Keep those records in the lifecycle ledger, but do not invent a parent
            // planet or attach a passport to a missing object.
            let Some(parent) = planetary_post_processing.bodies.iter()
                .find(|body| body.id == satellite.parent_id) else { continue; };
            let cpd_temperature_k = if satellite.origin == "circumplanetary-disk" {
                supplied_cpd_temperature_k(
                    request.satellite_lifecycle.as_ref(),
                    &satellite.parent_id,
                    satellite.initial_semi_major_axis_m,
                )
            } else {
                None
            };
            let ice_fraction = if let Some(temperature_k) = cpd_temperature_k {
                // A 150–190 K transition avoids an artificial discontinuity at
                // the water condensation boundary in the supplied CPD field.
                ((190.0 - temperature_k) / 40.0).clamp(0.0, 1.0)
            } else if parent.semi_major_axis_m < snow_line_m {
                0.0
            } else {
                1.0
            };
            let composition = PostProcessingComposition {
                iron: 0.25 - 0.05 * ice_fraction,
                silicates: 0.5625 - 0.1125 * ice_fraction,
                water_ice: 0.20 * ice_fraction,
                carbonaceous: 0.1875 - 0.0375 * ice_fraction,
            };
            let composition_source = if cpd_temperature_k.is_some() {
                "supplied-circumplanetary-hydrodynamics-temperature"
            } else {
                "parent-star-water-snowline-fallback"
            };
            if let Some(temperature_k) = cpd_temperature_k {
                satellite_cpd_temperature_by_id.insert(satellite.id.clone(), temperature_k);
            }
            satellite_composition_source_by_id.insert(
                satellite.id.clone(), composition_source.to_string(),
            );
            embryos.push(PostProcessingEmbryo {
                id: satellite.id.clone(),
                mass_kg: satellite.mass_kg,
                // Stellar irradiation changes negligibly across the satellite's
                // circumplanetary orbit, so use the parent body's stellar orbit.
                semi_major_axis_m: parent.semi_major_axis_m,
                eccentricity: satellite.eccentricity,
                inclination_rad: satellite_formation_inclination
                    .get(&satellite.id).copied().unwrap_or(0.0),
                solid_composition: composition,
            });
        }
        if embryos.is_empty() {
            std::collections::BTreeMap::new()
        } else {
            let mut input = planetary_post_processing_input.clone();
            input.embryos = embryos;
            // No circumstellar nebular gas is allocated to moons at this terminal
            // stage. Their secondary atmospheres are sourced only by their own
            // volatile inventory and the existing atmosphere-evolution model.
            input.pre_accreted_envelope_mass_kg_by_body =
                Some(std::collections::BTreeMap::new());
            // Satellite secondary atmospheres may use only their own volatile
            // inventory. The cloned circumstellar disk snapshot belongs to the
            // parent planets; leaving it populated here would silently allocate
            // stellar-nebula gas to moons at the parent's stellar orbital radius.
            input.gas_surface_density_kg_m2 = vec![0.0; input.gas_surface_density_kg_m2.len()];
            let snapshot = post_process_planetary_system(&input)?;
            let mut passports = std::collections::BTreeMap::new();
            for satellite in &lifecycle.satellites {
                let (Some(model), Some(parent)) = (
                    snapshot.bodies.iter().find(|body| body.id == satellite.id),
                    planetary_post_processing.bodies.iter()
                        .find(|body| body.id == satellite.parent_id),
                ) else { continue; };
                let generation = crate::planetary_generation_pipeline::run_satellite_planetary_generation_pipeline(model)?;
                let mut caveats = model.caveats.clone();
                caveats.extend(generation.caveats.clone());
                let cpd_temperature_k = satellite_cpd_temperature_by_id
                    .get(&satellite.id).copied();
                let composition_source = satellite_composition_source_by_id
                    .get(&satellite.id).map(String::as_str)
                    .unwrap_or("parent-star-water-snowline-fallback");
                if cpd_temperature_k.is_none() {
                    caveats.push("No matching local 2D circumplanetary temperature field was supplied; this satellite uses the parent-star water-snowline fallback for bulk ice fraction.".into());
                }
                caveats.push("Isotopic chemistry, radial volatile fractionation and species-specific grain sorting in the circumplanetary disk are not yet resolved.".into());
                caveats.push("Satellite-specific tidal heating is not yet coupled into this post-processing pass; the thermal result includes stellar irradiation and the existing internal thermal closure.".into());
                caveats.push("Subsurface-ocean status is a reduced-order static pressure-temperature screening candidate; detailed water phase curves and satellite-specific tidal heating are not yet coupled.".into());
                let stellar_equilibrium_temperature_k = model.atmosphere.equilibrium_temperature_k;
                let stellar_flux_wm2 = stellar_disk_irradiation.average_luminosity_w
                    / (4.0 * std::f64::consts::PI * parent.semi_major_axis_m.powi(2));
                let parent_hill_radius_m = parent.semi_major_axis_m
                    * (parent.final_mass_kg / (3.0 * request.star.mass_kg)).cbrt();
                let crust = generation.structure.crust.clone();
                let atmosphere_profile = generation.atmosphere_clouds.as_ref()
                    .map(|result| result.profile.clone());
                let cloud_condensation = generation.atmosphere_clouds.as_ref()
                    .map(|result| result.condensation.clone());
                let volatile_inventory_fraction = model.solid_composition.water_ice
                    + model.solid_composition.carbonaceous;
                let water_ice_fraction_of_volatile_inventory = if volatile_inventory_fraction > 0.0 {
                    model.solid_composition.water_ice / volatile_inventory_fraction
                } else {
                    0.0
                };
                let subsurface_ocean = satellite_subsurface_ocean_screen(
                    &model.interior_phase_profile,
                    model.physical_radius_m,
                    water_ice_fraction_of_volatile_inventory,
                );
                let ice_shell = if model.solid_composition.water_ice >= 0.05 {
                    model.interior.layers.iter()
                        .find(|layer| layer.kind == crate::planetary_physics::InteriorLayerKind::VolatileRichLayer)
                        .map(|layer| serde_json::json!({
                            "innerRadiusM": layer.inner_radius_m,
                            "outerRadiusM": layer.outer_radius_m,
                            "thicknessM": layer.outer_radius_m - layer.inner_radius_m,
                            "massKg": layer.mass_kg,
                            "meanDensityKgM3": layer.mean_density_kg_m3,
                            "eosMaterials": layer.eos_materials,
                            "waterIceFractionOfVolatileInventory": water_ice_fraction_of_volatile_inventory,
                            "subsurfaceOcean": subsurface_ocean
                        }))
                } else {
                    None
                };
                let calibrated_atmosphere_present = model.surface_environment.as_ref()
                    .map(|surface| surface.atmospheric_calibration.atmosphere_present)
                    .unwrap_or(false);
                let atmosphere_regime = if calibrated_atmosphere_present {
                    "profiled"
                } else if model.atmosphere.atmospheric_mass_kg > 0.0 {
                    "trace"
                } else {
                    "airless"
                };
                let passport = serde_json::json!({
                    "id": model.id,
                    "parentId": satellite.parent_id,
                    "origin": satellite.origin,
                    "sourceAnnulusIndex": satellite_source_annulus.get(&satellite.id),
                    "massKg": model.final_mass_kg,
                    "physicalRadiusM": model.physical_radius_m,
                    "formationPhysicalRadiusM": satellite.physical_radius_m,
                    "bulkDensityKgM3": model.bulk_density_kg_m3,
                    "classification": model.classification,
                    "surfaceEnvironment": model.surface_environment,
                    "solidComposition": model.solid_composition,
                    "compositionSource": composition_source,
                    "cpdTemperatureK": cpd_temperature_k,
                    "layeredMaterialComposition": model.layered_material_composition,
                    "atmosphericElementalInventory": model.atmospheric_elemental_inventory,
                    "materialInventory": model.material_inventory,
                    "structure": model.structure,
                    "planetaryStructure": generation.structure,
                    "crust": crust,
                    "iceShell": ice_shell,
                    "interior": model.interior,
                    "interiorPhaseProfile": model.interior_phase_profile,
                    "generationPipeline": generation,
                    "export": generation.export,
                    "giantStructure": model.giant_structure,
                    "giantEnvelope": model.giant_envelope,
                    "atmosphere": model.atmosphere,
                    "atmosphereRegime": atmosphere_regime,
                    "atmosphereProfile": atmosphere_profile,
                    "cloudCondensation": cloud_condensation,
                    "thermal": model.thermal,
                    "orbitalEnvironment": {
                        "parentMassKg": parent.final_mass_kg,
                        "parentRadiusM": parent.physical_radius_m,
                        "parentSemiMajorAxisM": parent.semi_major_axis_m,
                        "parentHillRadiusM": parent_hill_radius_m,
                        "satelliteSemiMajorAxisM": satellite.final_semi_major_axis_m,
                        "satelliteEccentricity": satellite.eccentricity,
                        "stellarFluxWm2": stellar_flux_wm2,
                        "stellarEquilibriumTemperatureK": stellar_equilibrium_temperature_k,
                        "tidalHeating": "not-yet-coupled"
                    },
                    "caveats": caveats
                });
                passports.insert(satellite.id.clone(), passport);
            }
            passports
        }
    } else {
        std::collections::BTreeMap::new()
    };

    let final_planets = planetary_post_processing.bodies.iter().map(|body| -> Result<serde_json::Value, String> {
        let moons = if let Some(lifecycle) = satellite_lifecycle_result.as_ref() {
            lifecycle.satellites.iter()
                .filter(|satellite| satellite.parent_id == body.id)
                .map(|satellite| {
                    let semi_major_axis_m = satellite.final_semi_major_axis_m;
                    let orbital_period_seconds = 2.0 * std::f64::consts::PI
                        * (semi_major_axis_m.powi(3)
                            / (6.67430e-11 * body.final_mass_kg)).sqrt();
                    let passport_mass_kg = satellite_passports.get(&satellite.id)
                        .and_then(|passport| passport.get("massKg"))
                        .and_then(serde_json::Value::as_f64)
                        .unwrap_or(satellite.mass_kg);
                    let passport_radius_m = satellite_passports.get(&satellite.id)
                        .and_then(|passport| passport.get("physicalRadiusM"))
                        .and_then(serde_json::Value::as_f64)
                        .unwrap_or(satellite.physical_radius_m);
                    serde_json::json!({
                        "id": satellite.id,
                        "massKg": passport_mass_kg,
                        "physicalRadiusM": passport_radius_m,
                        "formationPhysicalRadiusM": satellite.physical_radius_m,
                        "semiMajorAxisM": semi_major_axis_m,
                        "orbitalPeriodSeconds": orbital_period_seconds,
                        "eccentricity": satellite.eccentricity,
                        "inclinationRad": satellite_formation_inclination
                            .get(&satellite.id).copied().unwrap_or(0.0),
                        "origin": satellite.origin,
                        "sourceAnnulusIndex": satellite_source_annulus.get(&satellite.id)
                    })
                })
                .collect::<Vec<_>>()
        } else {
            let mut formed = satellite_systems.planets.iter()
                .find(|system| system.parent_id == body.id)
                .map(|system| system.satellites.clone())
                .unwrap_or_default();
            apply_tidal_lifecycle_to_satellites(
                &body.id, body.final_mass_kg, &mut formed, None,
            );
            formed.into_iter().map(|moon| {
                let satellite_id = moon.id.clone();
                serde_json::to_value(moon)
                    .map_err(|error| format!("Could not serialize satellite '{satellite_id}': {error}"))
            }).collect::<Result<Vec<_>, String>>()?
        };
        let satellite_passports_for_parent = satellite_passports.iter()
            .filter(|(_, passport)| passport.get("parentId")
                .and_then(serde_json::Value::as_str) == Some(body.id.as_str()))
            .map(|(id, passport)| (id.clone(), passport.clone()))
            .collect::<std::collections::BTreeMap<_, _>>();
        // TypeScript final planets use osculating elements derived from the
        // post-encounter Cartesian state, while physical post-processing above
        // intentionally remains based on the pre-encounter migrated orbit.
        let final_orbit = nbody_osculating_orbit(
            final_orbit_stage_snapshot.as_ref(), &request.star.id, &body.id,
        );
        let pre_stellar_axis = final_orbit.and_then(|orbit| orbit.semi_major_axis_m)
            .unwrap_or(body.semi_major_axis_m);
        // Для кожної планети окремо розраховуємо фазу орбіти та реакцію на натальний kick.
        let pre_stellar_eccentricity = final_orbit.map(|orbit| orbit.eccentricity)
            .unwrap_or(body.eccentricity).clamp(0.0, 0.999_999);
        let pre_stellar_inclination = final_orbit.map(|orbit| orbit.inclination_rad)
            .unwrap_or(body.inclination_rad);
        let body_stellar_orbit_response = stellar_kick_orbit_response(
            &stellar_track, &body.id, pre_stellar_axis, pre_stellar_eccentricity,
            pre_stellar_inclination,
            stellar_track_at_planetary_start.current_mass_kg,
        )?;
        let orbit_unbound = body_stellar_orbit_response.get("bound")
            .and_then(serde_json::Value::as_bool) == Some(false);
        let orbit_unresolved = body_stellar_orbit_response.get("bound")
            .map(serde_json::Value::is_null).unwrap_or(false);
        let orbit_expansion_factor = if orbit_unresolved { 1.0 } else {
            body_stellar_orbit_response.get("semiMajorAxisFactor")
                .and_then(serde_json::Value::as_f64)
                .or(adiabatic_orbit_expansion_factor)
                .unwrap_or(1.0)
        };
        let final_semi_major_axis_m = if orbit_unbound || orbit_unresolved { None }
            else { Some(pre_stellar_axis * orbit_expansion_factor) };
        let final_eccentricity = body_stellar_orbit_response.get("eccentricity")
            .and_then(serde_json::Value::as_f64)
            .or_else(|| final_orbit.map(|orbit| orbit.eccentricity))
            .unwrap_or(body.eccentricity);
        let final_inclination_rad = body_stellar_orbit_response.get("inclinationRad")
            .and_then(serde_json::Value::as_f64)
            .or_else(|| final_orbit.map(|orbit| orbit.inclination_rad))
            .unwrap_or(body.inclination_rad);
        let mineralogical_composition = crate::planetary_material_composition::resolve_planetary_material_composition(
            &crate::planetary_material_composition::PlanetaryMaterialCompositionInput {
                body_id: body.id.clone(),
                solid_mass_kg: body.solid_mass_kg,
                solid_composition: crate::planetary_material_composition::SolidMaterialMassFractions {
                    iron: body.solid_composition.iron,
                    silicates: body.solid_composition.silicates,
                    water_ice: body.solid_composition.water_ice,
                    carbonaceous: body.solid_composition.carbonaceous,
                },
            },
        )?;
        let layered_material_composition = &body.layered_material_composition;
        let atmospheric_elemental_composition = &body.atmospheric_elemental_inventory;
        let giant_envelope = &body.giant_envelope;
        Ok(serde_json::json!({
            "id": body.id,
            "name": body.id,
            "massKg": body.final_mass_kg,
            "circumplanetaryGasAccretedKg": body.circumplanetary_gas_accreted_kg,
            "circumplanetaryAccretionEnergyJ": body.circumplanetary_accretion_energy_j,
            "circumplanetaryGasAccretionHistory": body.circumplanetary_gas_accretion_history,
            "physicalRadiusM": body.physical_radius_m,
            "bulkDensityKgM3": body.bulk_density_kg_m3,
            "classification": body.classification,
            "surfaceEnvironment": body.surface_environment,
            "orbital": {
                "preStellarMassLossSemiMajorAxisM": pre_stellar_axis,
                "semiMajorAxisM": final_semi_major_axis_m,
                "stellarMassLossResponse": orbital_mass_loss_status,
                "stellarMassLossOrbitResponse": body_stellar_orbit_response,
                "bound": body_stellar_orbit_response.get("bound").cloned().unwrap_or(serde_json::Value::Null),
                "eccentricity": if orbit_unresolved { None::<f64> } else { Some(final_eccentricity) },
                "inclinationRad": if orbit_unresolved { None::<f64> } else { Some(final_inclination_rad) }
            },
            "solidComposition": body.solid_composition,
            "mineralogicalComposition": mineralogical_composition,
            "layeredMaterialComposition": layered_material_composition,
            "atmosphericElementalComposition": atmospheric_elemental_composition,
            "giantEnvelope": giant_envelope,
            "giantStructure": body.giant_structure,
            "interiorPhaseProfile": body.interior_phase_profile,
            "materialInventory": body.material_inventory,
            "structure": body.structure,
            "interior": body.interior,
            "atmosphere": body.atmosphere,
            "thermal": body.thermal,
            "satellites": moons,
            "satellitePassports": satellite_passports_for_parent,
            "circumplanetarySmallBodyPopulation": circumplanetary_small_body_by_parent.get(&body.id)
        }))
    }).collect::<Result<Vec<_>, String>>()?;
    // Record the actual XUV saturation lifetime carried by the generated
    // planetary and satellite atmosphere snapshots. This makes stellar-activity
    // calibration auditable in cloud-scale acceptance reports, including empty systems.
    let estimated_xuv_saturation_duration_seconds =
        crate::planetary_atmosphere::estimate_xuv_saturation_duration_seconds(request.star.mass_kg);
    let mut resolved_xuv_saturation_durations_seconds = planetary_post_processing.bodies.iter()
        .map(|body| body.atmosphere.xuv_saturation_duration_seconds)
        .chain(satellite_passports.values().filter_map(|passport|
            passport.get("atmosphere")
                .and_then(|atmosphere| atmosphere.get("xuvSaturationDurationSeconds"))
                .and_then(serde_json::Value::as_f64)))
        .collect::<Vec<_>>();
    let resolved_xuv_atmosphere_count = resolved_xuv_saturation_durations_seconds.len();
    if resolved_xuv_saturation_durations_seconds.is_empty() {
        resolved_xuv_saturation_durations_seconds.push(estimated_xuv_saturation_duration_seconds);
    }
    let resolved_xuv_saturation_min_seconds = resolved_xuv_saturation_durations_seconds.iter()
        .copied().fold(f64::INFINITY, f64::min);
    let resolved_xuv_saturation_max_seconds = resolved_xuv_saturation_durations_seconds.iter()
        .copied().fold(0.0_f64, f64::max);
    let xuv_saturation_matches_stellar_mass_estimate = resolved_xuv_saturation_durations_seconds.iter()
        .all(|duration| (*duration - estimated_xuv_saturation_duration_seconds).abs()
            <= estimated_xuv_saturation_duration_seconds * 1.0e-12);
    // A star without planets is still a complete stellar-system result.
    // The planet inventory may legitimately be empty after disk evolution.
    let gas_population_audit = serde_json::json!({
        "stellarActivityAudit": {
            "stellarMassKg": request.star.mass_kg,
            "stellarMassSolar": request.star.mass_kg / 1.98847e30,
            "estimatedXuvSaturationDurationSeconds": estimated_xuv_saturation_duration_seconds,
            "estimatedXuvSaturationDurationMyr": estimated_xuv_saturation_duration_seconds / (1.0e6 * 31_557_600.0),
            "resolvedAtmosphereCount": resolved_xuv_atmosphere_count,
            "minimumResolvedXuvSaturationDurationSeconds": resolved_xuv_saturation_min_seconds,
            "maximumResolvedXuvSaturationDurationSeconds": resolved_xuv_saturation_max_seconds,
            "matchesStellarMassEstimate": xuv_saturation_matches_stellar_mass_estimate
        },
        "diskLifetimeSeconds": request.scenario.disk_lifetime_seconds,
        "embryoCount": gas_accretion_snapshot.embryos.len(),
        "solidCoreMassBeforePebbleGrowthKg": gas_accretion_snapshot.embryos.iter()
            .map(|body| body.initial_core_mass_kg).sum::<f64>(),
        "solidCoreMassAfterPebbleGrowthKg": gas_accretion_snapshot.embryos.iter()
            .map(|body| body.final_core_mass_kg).sum::<f64>(),
        "capturedGasMassKg": gas_accretion_snapshot.embryos.iter()
            .map(|body| body.final_envelope_mass_kg - body.initial_envelope_mass_kg).sum::<f64>(),
        "solidCoreMassBeforeGasAccretionKg": gas_accretion_snapshot.embryos.iter()
            .map(|body| body.final_core_mass_kg).sum::<f64>(),
        "solidCoreMassAfterGasAccretionKg": planetary_post_processing.bodies.iter()
            .map(|body| body.solid_mass_kg).sum::<f64>(),
        "nebularGasCapturedMassKg": planetary_post_processing.bodies.iter()
            .map(|body| body.nebular_gas_captured_kg).sum::<f64>(),
        "circumplanetaryGasAccretedMassKg": planetary_post_processing.bodies.iter()
            .map(|body| body.circumplanetary_gas_accreted_kg).sum::<f64>(),
        "finalHydrogenHeliumEnvelopeMassKg": planetary_post_processing.bodies.iter()
            .map(|body| body.atmosphere.gas_envelope_mass_kg).sum::<f64>(),
        "runawayAccretion": {
            "bodiesStarted": planetary_post_processing.bodies.iter()
                .filter(|body| body.atmosphere.runaway_accretion_started).count(),
            "capturedGasMassKg": planetary_post_processing.bodies.iter()
                .map(|body| body.atmosphere.runaway_gas_captured_kg).sum::<f64>(),
            "criticalCoreMassKg": planetary_post_processing.bodies.iter()
                .map(|body| body.atmosphere.critical_core_mass_kg).collect::<Vec<_>>()
        },
        "planetClassCounts": {
            "rocky": planetary_post_processing.bodies.iter().filter(|body| matches!(&body.classification.classification, crate::planet_classification::PlanetClass::Rocky)).count(),
            "miniNeptune": planetary_post_processing.bodies.iter().filter(|body| matches!(&body.classification.classification, crate::planet_classification::PlanetClass::MiniNeptune)).count(),
            "iceGiant": planetary_post_processing.bodies.iter().filter(|body| matches!(&body.classification.classification, crate::planet_classification::PlanetClass::IceGiant)).count(),
            "gasGiant": planetary_post_processing.bodies.iter().filter(|body| matches!(&body.classification.classification, crate::planet_classification::PlanetClass::GasGiant)).count()
        },
        "surfaceEnvironmentCounts": {
            "withAtmosphere": planetary_post_processing.bodies.iter().filter(|body| body.surface_environment.as_ref().is_some_and(|value| value.atmosphere_present)).count(),
            "denseOrExtremeAtmosphere": planetary_post_processing.bodies.iter().filter(|body| body.surface_environment.as_ref().is_some_and(|value| matches!(value.pressure_regime, crate::planetary_postprocessing::PlanetAtmospherePressureRegime::Dense | crate::planetary_postprocessing::PlanetAtmospherePressureRegime::Extreme))).count(),
            "earthLikeSurfaceCandidates": planetary_post_processing.bodies.iter().filter(|body| body.surface_environment.as_ref().is_some_and(|value| value.earth_like_surface_candidate)).count(),
            "rockyAirless": planetary_post_processing.bodies.iter().filter(|body| matches!(&body.classification.classification, crate::planet_classification::PlanetClass::Rocky) && body.surface_environment.as_ref().is_some_and(|value| !value.atmosphere_present)).count(),
            "rockyThinAtmosphere": planetary_post_processing.bodies.iter().filter(|body| matches!(&body.classification.classification, crate::planet_classification::PlanetClass::Rocky) && body.surface_environment.as_ref().is_some_and(|value| matches!(value.pressure_regime, crate::planetary_postprocessing::PlanetAtmospherePressureRegime::Tenuous | crate::planetary_postprocessing::PlanetAtmospherePressureRegime::Thin))).count(),
            "rockyModerateAtmosphere": planetary_post_processing.bodies.iter().filter(|body| matches!(&body.classification.classification, crate::planet_classification::PlanetClass::Rocky) && body.surface_environment.as_ref().is_some_and(|value| matches!(value.pressure_regime, crate::planetary_postprocessing::PlanetAtmospherePressureRegime::Moderate))).count(),
            "rockyDenseOrExtremeAtmosphere": planetary_post_processing.bodies.iter().filter(|body| matches!(&body.classification.classification, crate::planet_classification::PlanetClass::Rocky) && body.surface_environment.as_ref().is_some_and(|value| matches!(value.pressure_regime, crate::planetary_postprocessing::PlanetAtmospherePressureRegime::Dense | crate::planetary_postprocessing::PlanetAtmospherePressureRegime::Extreme))).count(),
            "rockyTemperateSurfaceCandidates": planetary_post_processing.bodies.iter().filter(|body| matches!(&body.classification.classification, crate::planet_classification::PlanetClass::Rocky) && body.surface_environment.as_ref().is_some_and(|value| value.temperate_surface_candidate)).count(),
            "rockyLiquidWaterCompatible": planetary_post_processing.bodies.iter().filter(|body| matches!(&body.classification.classification, crate::planet_classification::PlanetClass::Rocky) && body.surface_environment.as_ref().is_some_and(|value| value.surface_liquid_water_compatible)).count(),
            "rockyEarthLikeSurfaceCandidates": planetary_post_processing.bodies.iter().filter(|body| matches!(&body.classification.classification, crate::planet_classification::PlanetClass::Rocky) && body.surface_environment.as_ref().is_some_and(|value| value.earth_like_surface_candidate)).count()
        },
        "satelliteAtmosphereAudit": {
            "satellitePassportCount": satellite_passports.len(),
            "withAnyAtmosphereMass": satellite_passports.values().filter(|passport|
                passport.get("atmosphere").and_then(|value| value.get("atmosphericMassKg"))
                    .and_then(serde_json::Value::as_f64).unwrap_or(0.0) > 0.0).count(),
            "withSecondaryAtmosphere": satellite_passports.values().filter(|passport|
                passport.get("atmosphere").and_then(|value| value.get("secondaryAtmosphereMassKg"))
                    .and_then(serde_json::Value::as_f64).unwrap_or(0.0) > 0.0).count(),
            "profiledAtmosphere": satellite_passports.values().filter(|passport|
                passport.get("atmosphereRegime").and_then(serde_json::Value::as_str) == Some("profiled")).count(),
            "traceAtmosphere": satellite_passports.values().filter(|passport|
                passport.get("atmosphereRegime").and_then(serde_json::Value::as_str) == Some("trace")).count(),
            "airless": satellite_passports.values().filter(|passport|
                passport.get("atmosphereRegime").and_then(serde_json::Value::as_str) == Some("airless")).count(),
            "totalAtmosphereMassKg": satellite_passports.values().map(|passport|
                passport.get("atmosphere").and_then(|value| value.get("atmosphericMassKg"))
                    .and_then(serde_json::Value::as_f64).unwrap_or(0.0)).sum::<f64>(),
            "totalSecondaryAtmosphereMassKg": satellite_passports.values().map(|passport|
                passport.get("atmosphere").and_then(|value| value.get("secondaryAtmosphereMassKg"))
                    .and_then(serde_json::Value::as_f64).unwrap_or(0.0)).sum::<f64>(),
            "totalOutgassedVolatileMassKg": satellite_passports.values().map(|passport|
                passport.get("atmosphere").and_then(|value| value.get("outgassedVolatileMassKg"))
                    .and_then(serde_json::Value::as_f64).unwrap_or(0.0)).sum::<f64>(),
            "totalEscapedMassKg": satellite_passports.values().map(|passport|
                passport.get("atmosphere").and_then(|value| value.get("massEscapedKg"))
                    .and_then(serde_json::Value::as_f64).unwrap_or(0.0)).sum::<f64>()
        },
        "finalEnvelopeToCoreRatioCounts": {
            "greaterThan1Percent": planetary_post_processing.bodies.iter()
                .filter(|body| body.atmosphere.gas_envelope_mass_kg / body.solid_mass_kg > 0.01).count(),
            "greaterThan10Percent": planetary_post_processing.bodies.iter()
                .filter(|body| body.atmosphere.gas_envelope_mass_kg / body.solid_mass_kg > 0.10).count(),
            "greaterThan50Percent": planetary_post_processing.bodies.iter()
                .filter(|body| body.atmosphere.gas_envelope_mass_kg / body.solid_mass_kg > 0.50).count(),
            "greaterThan90Percent": planetary_post_processing.bodies.iter()
                .filter(|body| body.atmosphere.gas_envelope_mass_kg / body.solid_mass_kg > 0.90).count()
        },
        "finalBodies": planetary_post_processing.bodies.iter().map(|body| serde_json::json!({
            "id": body.id,
            "planetClass": body.classification.classification,
            "initialSolidMassKg": body.initial_solid_mass_kg,
            "finalSolidMassKg": body.solid_mass_kg,
            "nebularGasCapturedKg": body.nebular_gas_captured_kg,
            "circumplanetaryGasAccretedKg": body.circumplanetary_gas_accreted_kg,
            "finalHydrogenHeliumEnvelopeMassKg": body.atmosphere.gas_envelope_mass_kg,
            "finalTotalAtmosphereMassKg": body.atmosphere.atmospheric_mass_kg,
            "finalEnvelopeToCoreRatio": body.atmosphere.gas_envelope_mass_kg / body.solid_mass_kg,
            "runawayAccretionStarted": body.atmosphere.runaway_accretion_started,
            "runawayGasCapturedKg": body.atmosphere.runaway_gas_captured_kg,
            "criticalCoreMassKg": body.atmosphere.critical_core_mass_kg,
            "finalEnvelopeOpacityFactor": body.atmosphere.final_envelope_opacity_factor,
            "outgassingFraction": body.atmosphere.outgassing_fraction,
            "outgassedVolatileMassKg": body.atmosphere.outgassed_volatile_mass_kg,
            "secondaryAtmosphereMassKg": body.atmosphere.secondary_atmosphere_mass_kg,
            "massEscapedKg": body.atmosphere.mass_escaped_kg,
            "surfaceEnvironment": body.surface_environment,
            "equilibriumTemperatureK": body.atmosphere.equilibrium_temperature_k
        })).collect::<Vec<_>>(),
        "preCpdEnvelopeToCoreRatioCounts": {
            "greaterThan1Percent": gas_accretion_snapshot.embryos.iter()
                .filter(|body| body.final_envelope_mass_kg / body.final_core_mass_kg > 0.01).count(),
            "greaterThan10Percent": gas_accretion_snapshot.embryos.iter()
                .filter(|body| body.final_envelope_mass_kg / body.final_core_mass_kg > 0.10).count(),
            "greaterThan50Percent": gas_accretion_snapshot.embryos.iter()
                .filter(|body| body.final_envelope_mass_kg / body.final_core_mass_kg > 0.50).count(),
            "greaterThan90Percent": gas_accretion_snapshot.embryos.iter()
                .filter(|body| body.final_envelope_mass_kg / body.final_core_mass_kg > 0.90).count()
        },
        "embryos": gas_accretion_snapshot.embryos.iter().map(|body| serde_json::json!({
            "id": body.id,
            "initialCoreMassKg": body.initial_core_mass_kg,
            "finalCoreMassKg": body.final_core_mass_kg,
            "initialEnvelopeMassKg": body.initial_envelope_mass_kg,
            "finalEnvelopeMassKg": body.final_envelope_mass_kg,
            "envelopeToCoreRatio": body.final_envelope_mass_kg / body.final_core_mass_kg,
            "requestedGasMassKg": body.requested_gas_mass_kg,
            "accretedGasMassKg": body.accreted_gas_mass_kg,
            "kelvinHelmholtzTimescaleSeconds": body.kelvin_helmholtz_timescale_seconds,
            "meanLocalGasInventoryKg": body.mean_local_gas_inventory_kg,
            "meanDiskTemperatureK": body.mean_disk_temperature_k,
            "minimumDiskTemperatureK": body.minimum_disk_temperature_k,
            "maximumDiskTemperatureK": body.maximum_disk_temperature_k,
            "meanSharedCellGasDemandKg": body.mean_shared_cell_gas_demand_kg,
            "meanLocalGasSupplyFraction": body.mean_local_gas_supply_fraction
        })).collect::<Vec<_>>()
    });
    let final_system = Some(serde_json::json!({
            "id": request.scenario.id,
            "endpointAgeSeconds": request.scenario.endpoint_age_seconds,
            "stellar": {
                "id": request.star.id,
                "massKg": stellar_evolution.final_mass_kg,
                "radiusM": stellar_evolution.final_radius_m,
                "luminosityW": stellar_evolution.final_luminosity_w,
                "ageSeconds": stellar_evolution.final_age_seconds,
                "evolutionState": stellar_evolution.final_state,
                "remnant": stellar_evolution.remnant,
                "adiabaticOrbitExpansionFactor": stellar_evolution.adiabatic_orbit_expansion_factor,
                "massLossRegime": stellar_evolution.mass_loss_regime
            },
            "planets": final_planets,
            "satelliteSystems": satellite_systems,
            "circumplanetarySmallBodyPopulations": circumplanetary_small_body_populations,
            "satelliteLifecycle": satellite_lifecycle_result,
            "circumplanetaryMaterialLedger": circumplanetary_material_ledger,
            "smallBodyReservoirs": small_body_reservoirs,
            "stellarEvolution": stellar_evolution_record,
            "stellarTrack": stellar_track,
            "planetaryEnvironmentImpacts": final_planets.iter().filter_map(|planet| {
                let id = planet.get("id").and_then(serde_json::Value::as_str)?;
                planet.get("orbital").and_then(|v| v.get("semiMajorAxisM"))
                    .or_else(|| planet.get("semiMajorAxisM")).or_else(|| planet.get("orbitalRadiusM"))
                    .and_then(serde_json::Value::as_f64)?;
                assess_planetary_body_environment(&stellar_track, planet).ok()
                    .map(|impact| serde_json::json!({"planetId": id, "environment": impact}))
            }).collect::<Vec<_>>(),
            "planetaryPostProcessing": planetary_post_processing,
            "gasAccretionPopulationAudit": gas_population_audit
    }));
    let finalization_elapsed_ms = finalization_started.elapsed().as_secs_f64() * 1000.0;
    let stellar_diagnostics = StageDiagnostics {
        stage: FormationStage::StellarEvolution,
        wall_time_milliseconds: 0.0,
        step_count: 1,
        mesh_cell_count: None,
        conservation: None,
        warnings: Vec::new(),
        caveats: stellar_evolution.caveats.clone(),
    };
    let planetary_diagnostics = StageDiagnostics {
        stage: FormationStage::PlanetaryEvolution,
        wall_time_milliseconds: finalization_elapsed_ms,
        step_count: planetary_post_processing.bodies.len() as u64,
        mesh_cell_count: None,
        conservation: Some(ConservationDiagnostics {
            initial_mass_kg: Some(planetary_post_processing.total_solid_mass_kg),
            final_mass_kg: Some(planetary_post_processing.total_final_mass_kg),
            mass_boundary_loss_kg: Some(planetary_post_processing.total_gas_escaped_kg
                + planetary_post_processing.mass_transferred_to_star_kg),
            mass_residual_kg: Some(planetary_post_processing.mass_conservation_error_kg),
            angular_momentum_residual: None,
            energy_residual_j: None,
        }),
        warnings: Vec::new(),
        caveats: planetary_post_processing.caveats.clone(),
    };
    let satellite_diagnostics = StageDiagnostics {
        stage: FormationStage::SatelliteSystems,
        wall_time_milliseconds: 0.0,
        step_count: satellite_systems.satellite_count as u64,
        mesh_cell_count: None,
        conservation: Some(ConservationDiagnostics {
            initial_mass_kg: Some(captured_cpd_solid_kg),
            final_mass_kg: Some(cpd_solid_accounted_kg),
            mass_boundary_loss_kg: Some(0.0),
            mass_residual_kg: Some(cpd_solid_residual_kg),
            angular_momentum_residual: None,
            energy_residual_j: None,
        }),
        warnings: Vec::new(),
        caveats: satellite_systems.caveats.clone(),
    };
    let satellite_lifecycle_diagnostics = satellite_lifecycle_result.as_ref().map(|lifecycle| StageDiagnostics {
        stage: FormationStage::SatelliteLifecycle,
        wall_time_milliseconds: 0.0,
        step_count: (lifecycle.satellites.len()
            + lifecycle.ring_evolutions.len()
            + lifecycle.tidal_evolutions.len()
            + lifecycle.satellite_captures.len()
            + lifecycle.encounter_captures.len()) as u64,
        mesh_cell_count: None,
        conservation: None,
        warnings: Vec::new(),
        caveats: lifecycle.caveats.clone(),
    });
    let finalization_diagnostics = StageDiagnostics {
        stage: FormationStage::Finalization,
        wall_time_milliseconds: finalization_elapsed_ms,
        step_count: final_planets.len() as u64,
        mesh_cell_count: None,
        conservation: None,
        warnings: if final_planets.is_empty() {
            vec!["No planetary embryos survived to finalization; no planets were fabricated.".into()]
        } else { Vec::new() },
        caveats: vec![
            "Solid composition currently uses a deterministic two-zone condensation closure; chemistry-resolved radial composition is not yet connected.".into(),
            "Automatically generated circumplanetary satellites remain a reduced-order disk-formation result; caller-supplied capture, ring and tidal stages execute through the optional satelliteLifecycle branch with an independent source ledger.".into(),
        ],
    };

    let mut diagnostics = Vec::new();
    if let Some(diagnostic) = satellite_lifecycle_diagnostics {
        diagnostics.push(diagnostic);
    }
    if let Some(diagnostic) = hydrodynamics_diagnostics {
        diagnostics.push(diagnostic);
    }
    diagnostics.extend([
        radial_diagnostics, growth_diagnostics, planetesimal_diagnostics,
        embryo_diagnostics, solid_accretion_diagnostics,
    ]);
    if let Some(diagnostic) = small_body_diagnostics { diagnostics.push(diagnostic); }
    if let Some(diagnostic) = pebble_accretion_diagnostics { diagnostics.push(diagnostic); }
    diagnostics.push(gas_accretion_diagnostics);
    if let Some(diagnostic) = migration_diagnostics {
        diagnostics.push(diagnostic);
    }
    if let Some(diagnostic) = encounter_diagnostics {
        diagnostics.push(diagnostic);
    }
    if let Some(diagnostic) = impact_diagnostics {
        diagnostics.push(diagnostic);
    }
    let mut stage_snapshots = Vec::new();
    if let Some(snapshot) = hydrodynamics_snapshot {
        stage_snapshots.push(serde_json::json!({
            "stage": "disk-hydrodynamics",
            "snapshot": snapshot,
        }));
    }
    stage_snapshots.extend([
        serde_json::json!({
            "stage": RADIAL_DISK_STAGE_ID,
            "snapshot": initial_snapshot,
            "summary": radial_summary,
        }),
        serde_json::json!({
            "stage": "dust-growth",
            "snapshot": growth,
            "diskSnapshotAfterGrowth": grown_snapshot,
            "summary": growth_disk_summary,
        }),
        serde_json::json!({
            "stage": "planetesimal-formation",
            "model": planetesimal_model,
            "transfer": planetesimal_transfer,
            "actualFormedMassKg": formed_mass,
            "diskSnapshotAfterFormation": planetesimal_disk_snapshot,
            "summary": planetesimal_summary,
        }),
        serde_json::json!({
            "stage": "embryo-seeding",
            "snapshot": embryo_seeding,
        }),
        serde_json::json!({
            "stage": "solid-accretion",
            "snapshot": solid_accretion,
        }),
    ]);
    if let Some(reservoirs) = small_body_reservoirs.as_ref() {
        stage_snapshots.push(serde_json::json!({
            "stage": "small-body-reservoirs",
            "snapshot": reservoirs,
        }));
    }
    if let Some(result) = pebble_accretion_result {
        stage_snapshots.push(serde_json::json!({ "stage": "pebble-accretion", "snapshot": result }));
    }

    stage_snapshots.push(serde_json::json!({
        "stage": "gas-accretion", "snapshot": gas_accretion_snapshot,
        "diskSummaryAfterAccretion": gas_disk_summary,
    }));
    stage_snapshots.push(serde_json::json!({
        "stage": "gas-accretion-population-audit", "snapshot": gas_population_audit,
    }));
    if let Some(snapshot) = migration_stage_snapshot {
        stage_snapshots.push(snapshot);
    }
    stage_snapshots.push(serde_json::json!({
        "stage": "circumplanetary-satellites",
        "snapshot": satellite_systems,
    }));
    if let Some(snapshot) = encounter_stage_snapshot {
        stage_snapshots.push(snapshot);
    }
    if !impact_results.is_empty() {
        stage_snapshots.push(serde_json::json!({
            "stage": "giant-impact-formation",
            "snapshot": impact_results,
        }));
    }
    stage_snapshots.push(serde_json::json!({
        "stage": "stellar-evolution",
        "snapshot": stellar_evolution,
    }));
    stage_snapshots.push(serde_json::json!({
        "stage": "planetary-evolution",
        "snapshot": planetary_post_processing,
    }));
    stage_snapshots.push(serde_json::json!({
        "stage": "satellite-systems",
        "snapshot": satellite_systems,
    }));
    stage_snapshots.push(serde_json::json!({
        "stage": "circumplanetary-material-ledger",
        "snapshot": circumplanetary_material_ledger,
    }));
    if let Some(lifecycle) = satellite_lifecycle_result.as_ref() {
        stage_snapshots.push(serde_json::json!({
            "stage": "satellite-lifecycle",
            "snapshot": lifecycle,
        }));
    }
    if let Some(system) = final_system.as_ref() {
        stage_snapshots.push(serde_json::json!({
            "stage": "finalization",
            "snapshot": system,
        }));
    }

    let mut pipeline_caveats = vec![
        "Radial gas/dust disk evolution, analytic dust growth and a threshold-based planetesimal conversion stage are executed.".into(),
        "Dust growth and planetesimal conversion are post-disk snapshot closures, not coupled into each hydrodynamic timestep.".into(),
        "Fragmentation velocity is an explicit 10 m/s baseline; composition-dependent icy/silicate thresholds are not yet represented.".into(),
        "The planetesimal stage is streaming-instability-inspired and uses a local threshold proxy; it does not solve multi-fluid streaming instability or gravitational collapse.".into(),
        "Embryos accrete bounded planetesimal mass; the residual disk lifetime advances through a time-stepped finite-reservoir pebble stage. Pebble accretion, envelope growth, orbital migration, resonance state and reduced-order planet-gap feedback are advanced in the same live-disk coupling intervals when a residual disk lifetime and embryos are available. A frozen-snapshot migration fallback is used only when that live interval is unavailable.".into(),
        "The radial disk stage uses explicit documented defaults for physical parameters absent from FormationRequest.".into(),
        "When enabled, 2-D polar hydrodynamics now runs inside the formation timeline for an initial inner-orbit interval and hands azimuthally averaged gas/dust profiles to the long-timescale 1-D radial solver; full-lifetime 2-D coupling remains future work.".into(),
        "Planetary endpoint processing now connects the Rust atmosphere, interior, material, structure, thermal and classification models to the generated embryo population.".into(),
        "The radial solid-composition mapping remains a two-zone condensation approximation; the current matched-seed parity suite checks selected masses, orbital and structural outputs, not a complete composition-dependent disk-chemistry solution.".into(),
        "Captured CPD gas and solids are debited from the circumstellar disk snapshot and retained in CPD, satellite and residual reservoirs with an explicit mass ledger. After capture, the 2D CPD gas calculation is a closed reservoir; continuous external replenishment is not yet coupled.".into(),
    ];
    pipeline_caveats.extend(migration_caveats);
    pipeline_caveats.extend(encounter_caveats);
    if request.impact_events.is_empty() {
        pipeline_caveats.push("Giant-impact/satellite formation was skipped because no explicit impact events were supplied; no collisions or moons are fabricated.".into());
    }

    Ok(FormationResultEnvelope {
        schema_version: PSFE_SCHEMA_VERSION,
        seed: request.seed.clone(),
        model_version: request.model_version.clone(),
        completed: final_system.is_some(),
        diagnostics,
        stage_snapshots,
        final_system,
        caveats: pipeline_caveats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn incoming_epstein_stokes_scales_with_local_cpd_gas_column() {
        let local = circumplanetary_epstein_stokes_number(0.1, 100.0, 10_000.0).unwrap();
        assert!((local - 0.001).abs() < 1.0e-15);
        let denser = circumplanetary_epstein_stokes_number(0.1, 100.0, 100_000.0).unwrap();
        assert!((denser - local / 10.0).abs() < 1.0e-15);
    }

    #[test]
    fn incoming_epstein_stokes_rejects_missing_gas_column() {
        assert!(circumplanetary_epstein_stokes_number(0.1, 0.0, 100.0).is_err());
        assert!(circumplanetary_epstein_stokes_number(0.1, 100.0, 0.0).is_err());
    }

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
            impact_events: Vec::new(),
            scenario: ScenarioInput {
                id: "test-scenario".into(),
                disk_lifetime_seconds: 1e6,
                solid_growth_duration_seconds: 1e7,
                embryo_accretion_duration_seconds: 1e7,
                endpoint_age_seconds: 1e15,
                encounter_integration_seconds: 1e6,
                maximum_embryos: 32,
            },
            small_body_regions: Vec::new(),
            collision_radii_m: std::collections::BTreeMap::new(),
            collision_impact_settings: Vec::new(),
            satellite_lifecycle: None,
            solvers: SolverSettings {
                maximum_time_step_seconds: 1e7,
                ..SolverSettings::default()
            },
        }
    }

    #[test]
    fn pipeline_integrates_explicit_ring_and_satellite_lifecycle_modules() {
        let mut value = request();
        value.satellite_lifecycle = Some(crate::satellite_system_pipeline::SatelliteSystemPipelineInput {
            circumplanetary_formation: None,
            satellite_captures: Vec::new(),
            asteroid_captures: vec![crate::satellite_system_pipeline::AsteroidCaptureRequest {
                parent_id: "saturn".into(),
                input: crate::satellite_interactions::AsteroidSatelliteCaptureInput {
                    id: "pipeline-asteroid-100km".into(),
                    parent_mass_kg: 5.683e26,
                    parent_radius_m: 5.823e7,
                    parent_semi_major_axis_m: 1.43e12,
                    stellar_mass_kg: 1.989e30,
                    asteroid_diameter_m: 100_000.0,
                    asteroid_bulk_density_kg_m3: 1500.0,
                    incoming_pericenter_m: 1.5e8,
                    hyperbolic_excess_speed_m_per_second: 100.0,
                    dissipated_specific_energy_j_per_kg: 1.0e7,
                },
            }],
            encounter_captures: Vec::new(),
            ring_evolutions: vec![crate::satellite_system_pipeline::RingEvolutionRequest {
                parent_id: "saturn".into(),
                input: crate::satellite_interactions::RingEvolutionInput {
                    id: "pipeline-saturn-ring".into(),
                    parent_mass_kg: 5.683e26,
                    parent_radius_m: 5.823e7,
                    parent_semi_major_axis_m: 1.43e12,
                    stellar_mass_kg: 1.989e30,
                    satellite_bulk_density_kg_m3: 1500.0,
                    initial_ring_mass_kg: 1.0e20,
                    ring_inner_radius_m: 7.0e7,
                    ring_outer_radius_m: 1.0e8,
                    particle_bulk_density_kg_m3: 900.0,
                    characteristic_particle_radius_m: 1.0,
                    particle_velocity_dispersion_m_per_second: 0.01,
                    effective_viscosity_alpha: 0.1,
                    evolution_duration_seconds: 1.0e12,
                    satellite_accretion_efficiency: None,
                    minimum_satellite_mass_kg: None,
                },
            }],
            tidal_evolutions: Vec::new(),
            circumplanetary_accretion: Vec::new(),
            circumplanetary_disk_evolution: Vec::new(),
            circumplanetary_hydrodynamics_2d: Vec::new(),
            circumplanetary_dust_2d: Vec::new(),
            circumplanetary_solid_accretion: Vec::new(),
            satellite_dynamics: None,
            satellite_collision_resolution: None,
        });
        let result = run_formation_pipeline(&value).unwrap();
        let lifecycle = result.stage_snapshots.iter()
            .find(|stage| stage["stage"] == "satellite-lifecycle")
            .expect("satellite lifecycle stage must be included");
        assert_eq!(lifecycle["snapshot"]["ringEvolutions"].as_array().unwrap().len(), 1);
        assert_eq!(lifecycle["snapshot"]["asteroidCaptures"].as_array().unwrap().len(), 1);
        assert_eq!(lifecycle["snapshot"]["asteroidCaptures"][0]["capture"]["captured"], true);
        assert!(lifecycle["snapshot"]["satellites"].as_array().unwrap()
            .iter().any(|moon| moon["origin"] == "gravitational-capture"));
        assert!(result.diagnostics.iter().any(|item| item.stage == FormationStage::SatelliteLifecycle));
        let ring = &lifecycle["snapshot"]["ringEvolutions"][0];
        let accounted = ring["finalRingMassKg"].as_f64().unwrap()
            + ring["satelliteMassFormedKg"].as_f64().unwrap()
            + ring["residualDebrisMassKg"].as_f64().unwrap();
        assert!((accounted - 1.0e20).abs() / 1.0e20 < 1.0e-10);
    }

    #[test]
    fn pipeline_finalizes_stellar_system_even_when_no_planets_survive() {
        let result = run_formation_pipeline(&request()).unwrap();
        assert!(result.completed);
        let system = result.final_system.as_ref().expect("a finalized star is a valid system");
        assert!(system.get("stellar").is_some());
        assert!(system.get("stellarEvolution").is_some());
        assert!(system.get("planets").and_then(serde_json::Value::as_array).is_some());
        let stellar_activity = &system["gasAccretionPopulationAudit"]["stellarActivityAudit"];
        assert!(stellar_activity["estimatedXuvSaturationDurationSeconds"].as_f64().unwrap() > 0.0);
        assert!(stellar_activity["matchesStellarMassEstimate"].as_bool().unwrap());
        assert_eq!(stellar_activity["resolvedAtmosphereCount"].as_u64().unwrap(), 0);
        assert!(result.diagnostics.len() >= 9);
        assert_eq!(result.diagnostics[0].stage, FormationStage::DiskHydrodynamics);
        assert_eq!(result.diagnostics[1].stage, FormationStage::RadialDiskEvolution);
        assert_eq!(result.diagnostics[2].stage, FormationStage::DustGrowth);
        assert_eq!(result.diagnostics[3].stage, FormationStage::PlanetesimalFormation);
        assert_eq!(result.diagnostics[4].stage, FormationStage::EmbryoSeeding);
        assert_eq!(result.diagnostics[5].stage, FormationStage::SolidAccretion);
        assert_eq!(result.diagnostics[6].stage, FormationStage::GasAccretion);
        assert_eq!(result.diagnostics[7].stage, FormationStage::OrbitalMigration);
        assert!(result.diagnostics.iter().any(|item| item.stage == FormationStage::NBodyEncounters));
        assert_eq!(result.diagnostics[0].mesh_cell_count, Some(128 * request().solvers.azimuthal_cells as u64));
        assert_eq!(result.diagnostics[1].mesh_cell_count, Some(128));
        assert_eq!(result.stage_snapshots[0]["stage"], "disk-hydrodynamics");
        assert_eq!(result.stage_snapshots[1]["stage"], RADIAL_DISK_STAGE_ID);
        assert_eq!(result.stage_snapshots[2]["stage"], "dust-growth");
        assert_eq!(result.stage_snapshots[2]["snapshot"]["cells"].as_array().unwrap().len(), 128);
        assert_eq!(result.stage_snapshots[3]["stage"], "planetesimal-formation");
        assert_eq!(result.stage_snapshots[3]["model"]["cells"].as_array().unwrap().len(), 128);
        assert_eq!(result.stage_snapshots[4]["stage"], "embryo-seeding");
        assert_eq!(result.stage_snapshots[5]["stage"], "solid-accretion");
        assert_eq!(result.stage_snapshots[6]["stage"], "gas-accretion");
        assert!(result.stage_snapshots.iter().any(|stage| {
            stage["stage"] == "gas-accretion-population-audit"
        }), "gas-accretion population audit must be archived");
        let migration_stage = result.stage_snapshots.iter()
            .find(|stage| stage["stage"] == "orbital-migration")
            .expect("orbital migration stage must be included");
        assert!(
            migration_stage.get("snapshot").is_some()
                || migration_stage["skipped"] == true,
            "enabled migration must either produce a snapshot or report an explicit skip"
        );
        let n_body_stage = result.stage_snapshots.iter()
            .find(|stage| stage["stage"] == "n-body-encounters")
            .expect("N-body encounter stage must be included");
        assert!(
            n_body_stage.get("snapshot").is_some()
                || n_body_stage["skipped"] == true,
            "enabled encounters must run from migration output or report an explicit skip"
        );
        assert!(result.diagnostics[0].conservation.as_ref().unwrap()
            .mass_residual_kg.unwrap().abs()
            < 1e-8 * result.diagnostics[0].conservation.as_ref().unwrap()
                .initial_mass_kg.unwrap());
    }
    #[test]
    fn pipeline_runs_explicit_impact_events_and_closes_mass_budget() {
        let mut value = request();
        value.impact_events.push(crate::impact::GiantImpactInput {
            id: "pipeline-impact".into(),
            target: crate::impact::ImpactBody { mass_kg: 5.9722e24, radius_m: 6.371e6 },
            impactor: crate::impact::ImpactBody { mass_kg: 7.35e22, radius_m: 1.737e6 },
            relative_speed_mps: 11_000.0,
            impact_parameter_fraction: 0.7,
            disruption_specific_energy_j_per_kg: 2.0e6,
            parent_semi_major_axis_m: 1.495978707e11,
            stellar_mass_kg: 1.98847e30,
            debris_bulk_density_kg_m3: 3000.0,
            ejecta_speed_fraction_of_escape: Some(0.3),
        });
        let result = run_formation_pipeline(&value).unwrap();
        let diagnostic = result.diagnostics.iter()
            .find(|item| item.stage == FormationStage::GiantImpactFormation).unwrap();
        assert_eq!(diagnostic.step_count, 1);
        let residual = diagnostic.conservation.as_ref().unwrap().mass_residual_kg.unwrap();
        let initial = diagnostic.conservation.as_ref().unwrap().initial_mass_kg.unwrap();
        assert!(residual.abs() <= initial * 1e-12);
        let snapshot = result.stage_snapshots.iter()
            .find(|item| item["stage"] == "giant-impact-formation").unwrap();
        assert_eq!(snapshot["snapshot"].as_array().unwrap().len(), 1);
    }

    #[test]
    fn pipeline_connects_configured_small_body_regions_to_residual_planetesimals() {
        let mut value = request();
        value.small_body_regions.push(crate::small_bodies::RegionInput {
            id: "test-asteroid-belt".into(),
            kind: crate::small_bodies::ReservoirKind::AsteroidBelt,
            inner_radius_m: 2.0 * 1.495978707e11,
            outer_radius_m: 4.0 * 1.495978707e11,
            retention_fraction: 0.7,
            bulk_density_kg_m3: 2500.0,
            minimum_body_radius_m: 10.0,
            maximum_body_radius_m: 1.0e5,
            differential_size_exponent: 3.5,
            size_bin_count: Some(8),
            composition: crate::small_bodies::Composition {
                silicates: 0.55,
                carbonaceous: 0.25,
                water_ice: 0.05,
                metals: 0.15,
            },
        });

        let result = run_formation_pipeline(&value).unwrap();
        let diagnostic = result.diagnostics.iter()
            .find(|item| item.stage == FormationStage::SmallBodyReservoirs)
            .expect("configured small-body stage must execute");
        let snapshot = result.stage_snapshots.iter()
            .find(|item| item["stage"] == "small-body-reservoirs")
            .expect("small-body stage output must be archived");
        assert_eq!(snapshot["snapshot"]["reservoirs"].as_array().unwrap().len(), 1);
        assert!(snapshot["snapshot"]["initialResidualDiskMassKg"].as_f64().unwrap() >= 0.0);
        let conservation = diagnostic.conservation.as_ref().unwrap();
        let initial = conservation.initial_mass_kg.unwrap();
        let final_mass = conservation.final_mass_kg.unwrap();
        let boundary_loss = conservation.mass_boundary_loss_kg.unwrap();
        let residual = conservation.mass_residual_kg.unwrap();
        assert!(residual.abs() <= initial.max(1.0) * 1e-10);
        assert!((initial - final_mass - boundary_loss).abs()
            <= initial.max(1.0) * 1e-10,
            "small-body stage diagnostics must close the physical mass ledger");
    }

    #[test]
    fn pipeline_respects_hydrodynamics_opt_out_setting() {
        let mut value = request();
        value.solvers.enable_hydrodynamics = false;
        let result = run_formation_pipeline(&value).unwrap();
        assert_eq!(result.diagnostics[0].stage, FormationStage::RadialDiskEvolution);
        assert!(!result.diagnostics.iter().any(|diagnostic| {
            diagnostic.stage == FormationStage::DiskHydrodynamics
        }));
        assert!(!result.stage_snapshots.iter().any(|snapshot| {
            snapshot["stage"] == "disk-hydrodynamics"
        }));
    }

    #[test]
    fn pipeline_respects_n_body_encounter_opt_out_setting() {
        let mut value = request();
        value.solvers.enable_encounters = false;
        let result = run_formation_pipeline(&value).unwrap();
        assert!(!result.diagnostics.iter().any(|diagnostic| {
            diagnostic.stage == FormationStage::NBodyEncounters
        }));
        assert!(!result.stage_snapshots.iter().any(|snapshot| {
            snapshot["stage"] == "n-body-encounters"
        }));
        assert!(result.caveats.iter().any(|caveat| {
            caveat.contains("disabled by SolverSettings.enableEncounters")
        }));
    }

    #[test]
    fn pipeline_respects_migration_opt_out_setting() {
        let mut value = request();
        value.solvers.enable_migration = false;
        let result = run_formation_pipeline(&value).unwrap();

        assert_eq!(result.diagnostics.len(), 7);
        assert_eq!(result.diagnostics.last().unwrap().stage, FormationStage::GasAccretion);
        assert!(!result.stage_snapshots.iter().any(|snapshot| {
            snapshot["stage"] == "orbital-migration"
        }));
        assert!(result.caveats.iter().any(|caveat| {
            caveat.contains("disabled by SolverSettings.enableMigration")
        }));
    }

    #[test]
    fn pipeline_advances_residual_disk_lifetime_through_pebble_accretion() {
        let mut value = request();
        value.scenario.disk_lifetime_seconds = 2.0e7;
        value.scenario.solid_growth_duration_seconds = 1.0e7;
        let result = run_formation_pipeline(&value).unwrap();
        let diagnostic = result.diagnostics.iter()
            .find(|item| item.stage == FormationStage::PebbleAccretion)
            .expect("residual lifetime must execute pebble accretion");
        assert!(diagnostic.step_count > 0);
        let gas_diagnostic = result.diagnostics.iter()
            .find(|item| item.stage == FormationStage::GasAccretion)
            .expect("gas capture must be part of the residual disk coupling");
        let gas_residual = gas_diagnostic.conservation.as_ref()
            .unwrap().mass_residual_kg.unwrap();
        let gas_initial = gas_diagnostic.conservation.as_ref()
            .unwrap().initial_mass_kg.unwrap();
        assert!(gas_residual.abs() <= gas_initial.max(1.0) * 2e-9);
        let snapshot = result.stage_snapshots.iter()
            .find(|item| item["stage"] == "pebble-accretion")
            .expect("pebble stage snapshot must be archived");
        let ledger = &snapshot["snapshot"];
        assert!(ledger["capturedPebbleMassKg"].as_f64().unwrap() >= 0.0);
        let initial = ledger["initialDiskDustMassKg"].as_f64().unwrap();
        let residual = ledger["dustMassConservationErrorKg"].as_f64().unwrap();
        assert!(residual.abs() <= initial.max(1.0) * 2e-9);
    }

    #[test]
    fn tidal_lifecycle_updates_canonical_final_moon_orbit() {
        let mut moon = crate::satellite_formation::FormedSatellite {
            id: "formed-moon".into(),
            mass_kg: 1.0e22,
            physical_radius_m: 1.0e6,
            semi_major_axis_m: 2.0e8,
            orbital_period_seconds: 1.0,
            eccentricity: 0.0,
            inclination_rad: 0.0,
            source_annulus_index: 0,
            origin: "circumplanetary-disk".into(),
        };
        let lifecycle = SatelliteSystemPipelineResult {
            status: "formed-and-tidally-evolved".into(),
            circumplanetary_formation: None,
            satellite_captures: vec![],
            asteroid_captures: vec![],
            encounter_captures: vec![],
            ring_evolutions: vec![],
            tidal_evolutions: vec![],
            circumplanetary_accretion: vec![],
            circumplanetary_disk_evolution: vec![],
            circumplanetary_hydrodynamics_2d: vec![],
            circumplanetary_dust_2d: vec![],
            circumplanetary_solid_accretion: vec![],
            satellites: vec![SatelliteLifecycleRecord {
                id: "formed-moon".into(),
                parent_id: "saturn".into(),
                mass_kg: 1.0e22,
                physical_radius_m: 1.0e6,
                initial_semi_major_axis_m: 2.0e8,
                final_semi_major_axis_m: 2.4e8,
                eccentricity: 0.0,
                origin: "circumplanetary-disk".into(),
                tidal_evolution_index: Some(0),
            }],
            satellite_dynamics: None,
            satellite_collision_evolution: None,
            mass_ledger: crate::satellite_system_pipeline::SatelliteSystemMassLedger {
                circumplanetary_formed_satellite_mass_kg: 1.0e22,
                dissipative_capture_mass_kg: 0.0,
                asteroid_capture_mass_kg: 0.0,
                encounter_capture_mass_kg: 0.0,
                ring_accreted_satellite_mass_kg: 0.0,
                solid_accreted_satellite_mass_kg: 0.0,
                total_satellite_mass_kg: 1.0e22,
                satellite_count: 1,
                mass_sources_require_independent_inputs: true,
            },
            caveats: vec![],
        };
        apply_tidal_lifecycle_to_satellites("saturn", 5.683e26, std::slice::from_mut(&mut moon), Some(&lifecycle));
        assert_eq!(moon.semi_major_axis_m, 2.4e8);
        assert_eq!(moon.eccentricity, 0.0);
        let expected_period = 2.0 * std::f64::consts::PI
            * (2.4e8_f64.powi(3) / (6.67430e-11 * (5.683e26 + moon.mass_kg))).sqrt();
        assert!((moon.orbital_period_seconds - expected_period).abs() / expected_period < 1e-12);
    }

    #[test]
    fn pipeline_rejects_invalid_request_before_running_solver() {
        let mut value = request();
        value.disk.outer_radius_m = value.disk.inner_radius_m;
        assert!(run_formation_pipeline(&value).is_err());
    }
}
#[cfg(test)]
mod satellite_cpd_temperature_tests {
    use super::*;

    fn lifecycle_input() -> SatelliteSystemPipelineInput {
        SatelliteSystemPipelineInput {
            circumplanetary_formation: None,
            satellite_captures: Vec::new(),
            asteroid_captures: Vec::new(),
            encounter_captures: Vec::new(),
            ring_evolutions: Vec::new(),
            tidal_evolutions: Vec::new(),
            circumplanetary_accretion: Vec::new(),
            circumplanetary_disk_evolution: Vec::new(),
            circumplanetary_hydrodynamics_2d: vec![CircumplanetaryHydro2DRequest {
                parent_id: "parent-a".into(),
                input: CircumplanetaryHydro2DInput {
                    id: "cpd-a".into(),
                    planet_mass_kg: 1.0e27,
                    planet_radius_m: 7.0e7,
                    radial_edges_m: vec![1.0e8, 2.0e8, 3.0e8],
                    azimuthal_cells: 2,
                    initial_gas_surface_density_kg_m2: vec![1.0; 4],
                    temperature_k: vec![100.0, 120.0, 140.0, 160.0],
                    mean_molecular_weight: 2.34,
                    alpha_viscosity: 1.0e-3,
                    duration_seconds: 1.0e5,
                    photoevaporation_rate_kg_m2_s: None,
                    planet_accretion_inner_boundary: None,
                maximum_accreted_by_planet_mass_kg: None,
                maximum_time_steps: None,
                },
            }],
            circumplanetary_dust_2d: Vec::new(),
            circumplanetary_solid_accretion: Vec::new(),
            satellite_dynamics: None,
            satellite_collision_resolution: None,
        }
    }

    #[test]
    fn reads_local_cpd_temperature_from_matching_radial_and_azimuthal_cells() {
        let input = lifecycle_input();
        assert_eq!(supplied_cpd_temperature_k(Some(&input), "parent-a", 1.5e8), Some(110.0));
        assert_eq!(supplied_cpd_temperature_k(Some(&input), "parent-a", 2.5e8), Some(150.0));
    }

    #[test]
    fn does_not_invent_temperature_for_missing_parent_or_outside_grid() {
        let input = lifecycle_input();
        assert_eq!(supplied_cpd_temperature_k(Some(&input), "parent-b", 1.5e8), None);
        assert_eq!(supplied_cpd_temperature_k(Some(&input), "parent-a", 4.0e8), None);
        assert_eq!(supplied_cpd_temperature_k(None, "parent-a", 1.5e8), None);
    }
}

#[cfg(test)]
mod satellite_subsurface_ocean_tests {
    use super::*;
    use crate::planetary_interior_phases::{
        InteriorPhaseKind, InteriorPhaseSample, PlanetaryInteriorPhaseProfile,
    };
    use crate::planetary_physics::InteriorLayerKind;

    fn sample(radius_m: f64, phase: InteriorPhaseKind) -> InteriorPhaseSample {
        InteriorPhaseSample {
            radius_m,
            layer: InteriorLayerKind::VolatileRichLayer,
            pressure_pa: 1.0e8,
            temperature_k: 250.0,
            reference_density_kg_m3: 1_000.0,
            phase_density_multiplier: 1.0,
            phase_adjusted_density_kg_m3: 1_000.0,
            dominant_phase: phase,
            transition_margin_pa: None,
            confidence: "synthetic-test".into(),
        }
    }

    fn profile(samples: Vec<InteriorPhaseSample>) -> PlanetaryInteriorPhaseProfile {
        PlanetaryInteriorPhaseProfile {
            body_id: "icy-moon".into(),
            samples,
            phase_counts: Vec::new(),
            caveats: Vec::new(),
        }
    }

    #[test]
    fn identifies_liquid_layer_only_beneath_ice_in_water_dominated_moons() {
        let candidate = profile(vec![
            sample(5.0e5, InteriorPhaseKind::LiquidWater),
            sample(8.0e5, InteriorPhaseKind::LowPressureWaterIce),
            sample(9.9e5, InteriorPhaseKind::LowPressureWaterIce),
        ]);
        let result = satellite_subsurface_ocean_screen(&candidate, 1.0e6, 0.8);
        assert_eq!(result["status"], "candidate");
        assert_eq!(result["innerRadiusM"].as_f64(), Some(5.0e5));
        assert_eq!(result["outerRadiusM"].as_f64(), Some(5.0e5));
        assert_eq!(result["depthBelowSurfaceM"].as_f64(), Some(5.0e5));

        let carbonaceous_dominated = satellite_subsurface_ocean_screen(&candidate, 1.0e6, 0.3);
        assert_eq!(carbonaceous_dominated["status"], "not-indicated");
        assert_eq!(carbonaceous_dominated["reason"], "volatile-inventory-not-water-dominated");

        let no_overlying_ice = profile(vec![
            sample(5.0e5, InteriorPhaseKind::LiquidWater),
            sample(8.0e5, InteriorPhaseKind::DenseVolatileFluid),
        ]);
        let no_ocean = satellite_subsurface_ocean_screen(&no_overlying_ice, 1.0e6, 0.8);
        assert_eq!(no_ocean["status"], "not-indicated");
        assert_eq!(no_ocean["reason"], "no-liquid-layer-under-overlying-ice");
    }
}

