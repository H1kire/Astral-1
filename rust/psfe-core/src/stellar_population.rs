//! Batched formation of complete planetary systems around a stellar population.
//!
//! Four initial-condition modes are supported: independent IMF draws, a
//! gravitationally interacting stellar cluster, fragmentation of one bound
//! molecular cloud, and a clumpy/filamentary star-forming nebula. Every accepted
//! star is passed through the full Rust PSFE planetary-system pipeline.

use crate::cluster::{generate_cluster, ClusterConfig, StellarCluster};
use crate::contracts::{
    DiskInput, FormationRequest, ScenarioInput, SolverSettings, StellarInput,
    PSFE_SCHEMA_VERSION,
};
use crate::n_body::{integrate_n_body, NBody, NBodyInput};
use crate::small_bodies::{Composition, RegionInput, ReservoirKind};
use crate::pipeline::run_formation_pipeline_with_gas_parameters;
use crate::gas_accretion::default_maximum_envelope_to_core_ratio;
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
#[cfg(not(target_arch = "wasm32"))]
use std::sync::atomic::{AtomicUsize, Ordering};
#[cfg(not(target_arch = "wasm32"))]
use std::sync::Mutex;
use std::time::Instant;

const G: f64 = 6.67430e-11;
const M_H: f64 = 1.6735575e-27;
const K_B: f64 = 1.380649e-23;
const M_SUN: f64 = 1.98847e30;
const R_SUN: f64 = 6.957e8;
const L_SUN: f64 = 3.828e26;
const AU: f64 = 1.495978707e11;
const PC: f64 = 3.085677581491367e16;
const YEAR: f64 = 365.25 * 24.0 * 3600.0;
const SIGMA_SB: f64 = 5.670374419e-8;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PopulationScenario {
    /// Independent IMF-sampled stars; no common natal cloud or stellar gravity.
    IndependentStars,
    /// Stars share a Plummer cluster and mutually interact through Newtonian gravity.
    GravitationalCluster,
    /// One cold, gravitationally unstable molecular cloud fragments into stellar cores.
    MolecularCloud,
    /// A multi-clump/filamentary star-forming nebula creates correlated sub-populations.
    NebularComplex,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopulationBatchConfig {
    pub seed: String,
    pub scenario: PopulationScenario,
    pub star_count: usize,
    pub parallelism: usize,
    pub cluster_half_mass_radius_pc: f64,
    pub mean_metallicity_dex: f64,
    pub metallicity_scatter_dex: f64,
    pub virial_ratio: f64,
    pub molecular_cloud_radius_pc: f64,
    pub molecular_cloud_temperature_k: f64,
    pub global_star_formation_efficiency: f64,
    pub cloud_mass_solar: f64,
    pub nebula_clump_count: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanetRecord {
    pub id: String,
    pub mass_kg: f64,
    pub radius_m: f64,
    pub semi_major_axis_m: Option<f64>,
    pub eccentricity: Option<f64>,
    pub inclination_rad: Option<f64>,
    pub bulk_density_kg_m3: Option<f64>,
    pub game_data: serde_json::Value,
    pub satellite_count: usize,
    pub satellites: Vec<SatelliteRecord>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteRecord {
    pub id: String,
    pub mass_kg: f64,
    pub radius_m: f64,
    pub semi_major_axis_m: Option<f64>,
    pub eccentricity: Option<f64>,
    pub inclination_rad: Option<f64>,
    pub orbital_period_seconds: Option<f64>,
    pub origin: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopulationSystemRecord {
    pub ordinal: usize,
    pub star_id: String,
    pub seed: String,
    pub status: String,
    pub error: Option<String>,
    pub spectral_class: String,
    pub stellar_mass_solar: f64,
    pub stellar_radius_solar: f64,
    pub stellar_luminosity_solar: f64,
    pub effective_temperature_k: f64,
    pub metallicity_dex: f64,
    pub disk_mass_solar: f64,
    pub disk_inner_radius_au: f64,
    pub disk_outer_radius_au: f64,
    pub disk_lifetime_myr: f64,
    pub stellar_formation_time_offset_myr: f64,
    pub planet_count: usize,
    pub satellite_count: usize,
    pub planets: Vec<PlanetRecord>,
    pub system_wall_time_milliseconds: f64,
    pub pipeline_wall_time_milliseconds: f64,
    pub stage_wall_time_milliseconds: f64,
    pub stellar_evolution: Option<serde_json::Value>,
    pub satellite_systems: Option<serde_json::Value>,
    pub circumplanetary_material_ledger: Option<serde_json::Value>,
    pub gas_accretion_audit: Option<serde_json::Value>,
    pub small_body_population: Option<SmallBodyPopulationSummary>,
    /// Precomputed lookup-ready information for the star, planets and satellites.
    pub object_information: Option<crate::object_information::ObjectInformationCatalog>,
    pub completed: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SmallBodyDiameterRangeSummary {
    pub minimum_diameter_m: f64,
    pub maximum_diameter_m: f64,
    pub expected_object_count: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SmallBodyReservoirSizeSummary {
    pub reservoir_id: String,
    pub reservoir_kind: String,
    pub expected_object_count: f64,
    pub retained_mass_kg: f64,
    pub diameter_size_ranges: Vec<SmallBodyDiameterRangeSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SmallBodyPopulationSummary {
    pub asteroid_expected_object_count: f64,
    pub asteroid_belt_mass_kg: f64,
    pub classical_kuiper_expected_object_count: f64,
    pub classical_kuiper_belt_mass_kg: f64,
    pub scattered_disk_expected_object_count: f64,
    pub scattered_disk_mass_kg: f64,
    pub detached_comet_expected_object_count: f64,
    pub detached_comet_reservoir_mass_kg: f64,
    pub total_expected_object_count: f64,
    pub total_retained_small_body_mass_kg: f64,
    pub initial_residual_disk_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub size_distribution_by_reservoir: Vec<SmallBodyReservoirSizeSummary>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CloudAudit {
    pub cloud_mass_solar: f64,
    pub cloud_radius_pc: f64,
    pub cloud_temperature_k: f64,
    pub mean_density_kg_m3: f64,
    pub jeans_mass_solar: f64,
    pub cloud_to_jeans_mass_ratio: f64,
    pub free_fall_time_years: f64,
    pub stellar_mass_formed_solar: f64,
    pub stellar_core_mass_budget_solar: f64,
    pub residual_gas_mass_solar: f64,
    pub global_star_formation_efficiency: f64,
    pub gravitationally_unstable: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NebulaClumpRecord {
    pub clump_id: String,
    pub member_star_count: usize,
    pub assigned_core_mass_solar: f64,
    pub characteristic_radius_pc: f64,
    pub mean_density_kg_m3: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClusterDynamicsAudit {
    pub star_count: usize,
    pub integration_duration_years: f64,
    pub time_step_years: f64,
    pub steps_completed: u64,
    pub initial_energy_j: f64,
    pub final_energy_j: f64,
    pub relative_energy_error: f64,
    pub model: String,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskPopulationAudit {
    pub disked_system_count: usize,
    pub zero_planet_system_count: usize,
    pub disk_to_star_mass_ratio_min: Option<f64>,
    pub disk_to_star_mass_ratio_median: Option<f64>,
    pub disk_to_star_mass_ratio_max: Option<f64>,
    pub disk_inner_radius_au_min: Option<f64>,
    pub disk_inner_radius_au_median: Option<f64>,
    pub disk_inner_radius_au_max: Option<f64>,
    pub disk_outer_radius_au_min: Option<f64>,
    pub disk_outer_radius_au_median: Option<f64>,
    pub disk_outer_radius_au_max: Option<f64>,
    pub disk_lifetime_myr_min: Option<f64>,
    pub disk_lifetime_myr_median: Option<f64>,
    pub disk_lifetime_myr_max: Option<f64>,
    pub alpha_viscosity_min: Option<f64>,
    pub alpha_viscosity_median: Option<f64>,
    pub alpha_viscosity_max: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PopulationBatchResult {
    pub schema_version: u32,
    pub seed: String,
    pub scenario: PopulationScenario,
    pub requested_star_count: usize,
    pub generated_star_count: usize,
    pub completed_system_count: usize,
    pub incomplete_system_count: usize,
    pub total_planet_count: usize,
    pub total_satellite_count: usize,
    pub total_wall_time_milliseconds: f64,
    pub average_system_wall_time_milliseconds: f64,
    pub median_system_wall_time_milliseconds: f64,
    pub maximum_system_wall_time_milliseconds: f64,
    pub parallelism_used: usize,
    pub cloud_audit: Option<CloudAudit>,
    pub nebula_clumps: Vec<NebulaClumpRecord>,
    pub cluster_dynamics: Option<ClusterDynamicsAudit>,
    /// Precomputed information about the parent stellar cluster / birth cloud.
    pub cluster_information: Option<crate::object_information::CelestialObjectInformation>,
    pub disk_population_audit: DiskPopulationAudit,
    pub systems: Vec<PopulationSystemRecord>,
    pub caveats: Vec<String>,
}

#[derive(Clone)]
struct StarSpec {
    ordinal: usize,
    id: String,
    seed: String,
    mass_kg: f64,
    metallicity_solar: f64,
    spectral_class: String,
    radius_m: f64,
    luminosity_w: f64,
    effective_temperature_k: f64,
    disk_mass_kg: f64,
    disk_inner_radius_m: f64,
    disk_outer_radius_m: f64,
    disk_lifetime_seconds: f64,
    formation_time_offset_seconds: f64,
    alpha_viscosity: f64,
    gas_to_dust_ratio: f64,
    photoevaporation_rate_kg_per_second: f64,
}

fn spectral_class(temperature_k: f64) -> String {
    let bands = [
        ("O", 52_000.0, 30_000.0), ("B", 30_000.0, 10_000.0),
        ("A", 10_000.0, 7_500.0), ("F", 7_500.0, 6_000.0),
        ("G", 6_000.0, 5_200.0), ("K", 5_200.0, 3_700.0),
        ("M", 3_700.0, 2_400.0),
    ];
    for (letter, upper, lower) in bands {
        if temperature_k <= upper && temperature_k > lower {
            let subtype = (((upper - temperature_k) / (upper - lower)) * 10.0)
                .floor().clamp(0.0, 9.0) as u8;
            return format!("{letter}{subtype}");
        }
    }
    if temperature_k > 52_000.0 { "O0+".into() } else { "M9+".into() }
}

fn stellar_surface(mass_solar: f64, metallicity_solar: f64) -> Result<(f64, f64, f64, String), String> {
    if !mass_solar.is_finite() || !(0.08..=100.0).contains(&mass_solar)
        || !metallicity_solar.is_finite() || metallicity_solar <= 0.0 {
        return Err("Population stellar mass or metallicity is outside the supported physical range.".into());
    }
    let correction = metallicity_solar.powf(-0.08);
    let luminosity_solar = if mass_solar < 0.43 {
        0.23 * mass_solar.powf(2.3) * correction
    } else if mass_solar < 2.0 {
        mass_solar.powi(4) * correction
    } else if mass_solar < 20.0 {
        1.5 * mass_solar.powf(3.5) * correction
    } else {
        32_000.0 * mass_solar * correction
    };
    let radius_solar = if mass_solar < 1.0 {
        mass_solar.powf(0.8)
    } else if mass_solar < 10.0 {
        mass_solar.powf(0.57)
    } else {
        1.33 * mass_solar.powf(0.55)
    };
    let temperature = (luminosity_solar * L_SUN
        / (4.0 * PI * (radius_solar * R_SUN).powi(2) * SIGMA_SB)).powf(0.25);
    if [luminosity_solar, radius_solar, temperature].iter().any(|v| !v.is_finite() || *v <= 0.0) {
        return Err("Stellar surface calibration produced a non-finite result.".into());
    }
    Ok((radius_solar, luminosity_solar, temperature, spectral_class(temperature)))
}

fn validate_config(config: &PopulationBatchConfig) -> Result<(), String> {
    if config.seed.trim().is_empty() {
        return Err("Population seed must not be empty.".into());
    }
    if !matches!(config.scenario, PopulationScenario::MolecularCloud | PopulationScenario::NebularComplex)
        && config.star_count == 0 {
        return Err("Independent and cluster scenarios require at least one requested star.".into());
    }
    if !(1..=32).contains(&config.parallelism) {
        return Err("Population parallelism must be in [1, 32].".into());
    }
    if !config.cluster_half_mass_radius_pc.is_finite() || config.cluster_half_mass_radius_pc <= 0.0
        || !config.mean_metallicity_dex.is_finite()
        || !config.metallicity_scatter_dex.is_finite() || config.metallicity_scatter_dex < 0.0
        || !config.virial_ratio.is_finite() || !(0.0..=2.0).contains(&config.virial_ratio)
    {
        return Err("Stellar-cluster initial conditions are invalid.".into());
    }
    if !config.molecular_cloud_radius_pc.is_finite() || config.molecular_cloud_radius_pc <= 0.0
        || !config.molecular_cloud_temperature_k.is_finite()
        || !(5.0..=100.0).contains(&config.molecular_cloud_temperature_k)
        || !config.global_star_formation_efficiency.is_finite()
        || !(0.001..=0.3).contains(&config.global_star_formation_efficiency)
        || !config.cloud_mass_solar.is_finite() || config.cloud_mass_solar <= 0.0
    {
        return Err("Molecular-cloud radius, temperature or global efficiency is invalid.".into());
    }
    if !(2..=16).contains(&config.nebula_clump_count) {
        return Err("Nebula clump count must be in [2, 16].".into());
    }
    Ok(())
}

fn sample_population(config: &PopulationBatchConfig) -> Result<StellarCluster, String> {
    let seed_hash = crate::rng::SplitMix64::for_stream(&config.seed, "stellar-population-imf").next_u64();
    let cloud_mode = matches!(config.scenario,
        PopulationScenario::MolecularCloud | PopulationScenario::NebularComplex);
    let mut cluster = generate_cluster(&ClusterConfig {
        seed: seed_hash,
        // In cloud modes the population size is an output of the gas mass
        // budget, not a caller-specified number of stars.
        star_count: if cloud_mode {
            // A conservative candidate pool based on the minimum supported stellar
            // mass. The final count is determined only by the cloud gas budget.
            let budget = config.cloud_mass_solar * config.global_star_formation_efficiency;
            (budget / 0.08).ceil().max(1.0) as usize
        } else { config.star_count },
        half_mass_radius_pc: config.cluster_half_mass_radius_pc,
        mean_metallicity_dex: config.mean_metallicity_dex,
        metallicity_scatter_dex: config.metallicity_scatter_dex,
        virial_ratio: config.virial_ratio,
    })?;
    if cloud_mode {
        let stellar_mass_budget = config.cloud_mass_solar * config.global_star_formation_efficiency;
        let mut selected = Vec::new();
        let mut selected_mass = 0.0;
        for star in cluster.stars.into_iter() {
            // A massive sampled core must not terminate the population draw:
            // later lower-mass fragments can still fit inside the remaining
            // cloud budget. The IMF order is stochastic, not mass-sorted.
            if selected_mass + star.initial_mass_solar > stellar_mass_budget {
                continue;
            }
            selected_mass += star.initial_mass_solar;
            selected.push(star);
        }

        cluster.star_count = selected.len();
        cluster.total_stellar_mass_kg = selected.iter().map(|star| star.initial_mass_kg).sum();
        // Re-centre the retained fragment population after the gas-budget cutoff.
        let total_mass = cluster.total_stellar_mass_kg;
        if total_mass > 0.0 {
            for axis in 0..3 {
                let position_centre = selected.iter().map(|star| star.position_m[axis] * star.initial_mass_kg).sum::<f64>() / total_mass;
                let velocity_centre = selected.iter().map(|star| star.velocity_m_per_second[axis] * star.initial_mass_kg).sum::<f64>() / total_mass;
                for star in &mut selected {
                    star.position_m[axis] -= position_centre;
                    star.velocity_m_per_second[axis] -= velocity_centre;
                }
            }
        }
        cluster.stars = selected;
    }
    Ok(cluster)
}

fn cloud_audit(config: &PopulationBatchConfig, total_stellar_mass_solar: f64)
    -> Result<CloudAudit, String>
{
    let cloud_mass_solar = config.cloud_mass_solar;
    let cloud_mass_kg = cloud_mass_solar * M_SUN;
    let radius_m = config.molecular_cloud_radius_pc * PC;
    let density = cloud_mass_kg / ((4.0 / 3.0) * PI * radius_m.powi(3));
    let jeans_mass_kg = (5.0 * K_B * config.molecular_cloud_temperature_k
        / (G * 2.33 * M_H)).powf(1.5)
        * (3.0 / (4.0 * PI * density)).sqrt();
    let jeans_mass_solar = jeans_mass_kg / M_SUN;
    let free_fall_years = (3.0 * PI / (32.0 * G * density)).sqrt() / YEAR;
    let core_mass_budget_solar = total_stellar_mass_solar / 0.25;
    let residual_gas = cloud_mass_solar - core_mass_budget_solar;
    let ratio = cloud_mass_solar / jeans_mass_solar;
    if [density, jeans_mass_solar, free_fall_years, residual_gas, ratio]
        .iter().any(|v| !v.is_finite() || *v <= 0.0)
        || ratio <= 1.0 || residual_gas < 0.0 {
        return Err("Molecular cloud fails gravitational-instability or mass-closure audit; increase cloud mass/density or adjust efficiency.".into());
    }
    Ok(CloudAudit {
        cloud_mass_solar, cloud_radius_pc: config.molecular_cloud_radius_pc,
        cloud_temperature_k: config.molecular_cloud_temperature_k,
        mean_density_kg_m3: density, jeans_mass_solar,
        cloud_to_jeans_mass_ratio: ratio, free_fall_time_years: free_fall_years,
        stellar_mass_formed_solar: total_stellar_mass_solar,
        stellar_core_mass_budget_solar: core_mass_budget_solar,
        residual_gas_mass_solar: residual_gas,
        global_star_formation_efficiency: total_stellar_mass_solar / cloud_mass_solar,
        gravitationally_unstable: ratio > 1.0,
    })
}

fn nebula_clumps(
    cluster: &StellarCluster,
    config: &PopulationBatchConfig,
    total_stellar_mass_solar: f64,
) -> Vec<NebulaClumpRecord> {
    let mut members = vec![0usize; config.nebula_clump_count];
    let mut masses = vec![0.0f64; config.nebula_clump_count];
    for star in &cluster.stars {
        // Position-space sectors produce reproducible clump membership; this is
        // a morphology prescription, not a hydrodynamic fragmentation solver.
        let angle = star.position_m[1].atan2(star.position_m[0]);
        let normalized = (angle + PI) / (2.0 * PI);
        let index = ((normalized * config.nebula_clump_count as f64).floor() as usize)
            .min(config.nebula_clump_count - 1);
        members[index] += 1;
        masses[index] += star.initial_mass_solar / 0.25;
    }
    let total_core_mass: f64 = masses.iter().sum();
    let nebula_mass = config.cloud_mass_solar;
    let clump_radius = config.molecular_cloud_radius_pc
        / (config.nebula_clump_count as f64).sqrt();
    masses.iter().enumerate().map(|(index, core_mass)| {
        let clump_gas_mass = if total_core_mass > 0.0 {
            nebula_mass * (*core_mass / total_core_mass)
        } else { 0.0 };
        let volume = (4.0 / 3.0) * PI * (clump_radius * PC).powi(3);
        NebulaClumpRecord {
            clump_id: format!("nebula-clump-{:02}", index + 1),
            member_star_count: members[index],
            assigned_core_mass_solar: *core_mass,
            characteristic_radius_pc: clump_radius,
            mean_density_kg_m3: clump_gas_mass * M_SUN / volume,
        }
    }).collect()
}

fn formation_time_window_seconds(cluster: &StellarCluster, config: &PopulationBatchConfig) -> f64 {
    match config.scenario {
        PopulationScenario::IndependentStars => 0.0,
        PopulationScenario::MolecularCloud | PopulationScenario::NebularComplex => {
            let mass_kg = config.cloud_mass_solar * M_SUN;
            let radius_m = config.molecular_cloud_radius_pc * PC;
            let density = mass_kg / ((4.0 / 3.0) * PI * radius_m.powi(3));
            (3.0 * PI / (32.0 * G * density)).sqrt()
        }
        PopulationScenario::GravitationalCluster => {
            let radius_m = config.cluster_half_mass_radius_pc * PC;
            (radius_m.powi(3) / (G * cluster.total_stellar_mass_kg.max(1.0))).sqrt()
                .clamp(0.1e6 * YEAR, 10.0e6 * YEAR)
        }
    }
}

fn build_star_specs(cluster: &StellarCluster, config: &PopulationBatchConfig)
    -> Result<Vec<StarSpec>, String>
{
    let mut specs = Vec::with_capacity(cluster.stars.len());
    for (index, star) in cluster.stars.iter().enumerate() {
        let mass_solar = star.initial_mass_solar;
        let metallicity_solar = 10.0_f64.powf(star.metallicity_dex);
        let (radius_solar, luminosity_solar, temperature, class) =
            stellar_surface(mass_solar, metallicity_solar)?;
        let mass_kg = mass_solar * M_SUN;
        let formation_window = formation_time_window_seconds(cluster, config);
        let radial_fraction = {
            let radius = (star.position_m[0].powi(2) + star.position_m[1].powi(2)
                + star.position_m[2].powi(2)).sqrt();
            (radius / (2.0 * config.cluster_half_mass_radius_pc * PC)).clamp(0.0, 1.0)
        };
        let mut formation_rng = crate::rng::SplitMix64::for_stream(
            &format!("{}|{}", config.seed, star.id), "stellar-formation-epoch-v1",
        );
        // Dense central fragments tend to collapse earlier; outer fragments
        // receive a wider deterministic delay within the cloud/cluster window.
        let formation_time_offset_seconds = formation_window
            * formation_rng.uniform_open01()
            * (0.25 + 0.75 * radial_fraction);
        let scale = mass_solar.max(0.1).powf(0.25);
        // Broad, correlated disk population: high-mass disks tend to be
        // larger, luminous stars have larger dust-sublimation cavities, and
        // massive stars disperse their gas disks faster on average.
        let mut disk_rng = crate::rng::SplitMix64::for_stream(
            &config.seed, &format!("stellar-disk-{:04}", index + 1),
        );
        let mass_deviate = disk_rng.normal_standard();
        let size_deviate = 0.45 * mass_deviate
            + (1.0_f64 - 0.45_f64.powi(2)).sqrt() * disk_rng.normal_standard();
        let disk_mass_fraction = (0.03_f64.ln() + 0.70 * mass_deviate)
            .exp().clamp(0.001, 0.15);
        let disk_inner = (0.034 * AU * luminosity_solar.sqrt()
            * (0.18 * disk_rng.normal_standard()).exp()).clamp(0.005 * AU, 0.5 * AU);
        let disk_outer = (100.0 * AU * scale
            * (0.55 * size_deviate).exp()).clamp(10.0 * AU, 500.0 * AU);
        let disk_lifetime_years = (3.0e6 * mass_solar.max(0.1).powf(-0.35)
            * (0.40 * disk_rng.normal_standard()).exp()).clamp(0.3e6, 10.0e6);
        let alpha_viscosity = 10.0_f64.powf(
            (-3.0 + 0.55 * disk_rng.normal_standard()).clamp(-4.0, -2.0)
        );
        // Сонячне базове співвідношення; радіальна модель застосовує металевість один раз.
        let gas_to_dust_ratio = 100.0;
        let photoevaporation_rate = 1.0e-10 * luminosity_solar.max(0.1).sqrt() * M_SUN / YEAR;
        let disk_mass = disk_mass_fraction * mass_kg;
        specs.push(StarSpec {
            ordinal: index + 1,
            id: format!("{}-star-{:03}", config.seed, index + 1),
            seed: format!("{}|{}|system-{:03}", config.seed, config.scenario as u8, index + 1),
            mass_kg, metallicity_solar, spectral_class: class,
            radius_m: radius_solar * R_SUN, luminosity_w: luminosity_solar * L_SUN,
            effective_temperature_k: temperature, disk_mass_kg: disk_mass,
            disk_inner_radius_m: disk_inner, disk_outer_radius_m: disk_outer,
            disk_lifetime_seconds: disk_lifetime_years * YEAR,
            formation_time_offset_seconds,
            alpha_viscosity, gas_to_dust_ratio,
            photoevaporation_rate_kg_per_second: photoevaporation_rate,
        });
    }
    Ok(specs)
}

fn formation_request(spec: &StarSpec) -> FormationRequest {
    let metallicity_dex = spec.metallicity_solar.log10();
    let characteristic = (35.0 * AU * (spec.mass_kg / M_SUN).max(0.1).powf(0.25))
        .clamp(spec.disk_inner_radius_m * 1.2, spec.disk_outer_radius_m * 0.8);
    FormationRequest {
        schema_version: PSFE_SCHEMA_VERSION,
        seed: spec.seed.clone(),
        model_version: "psfe-rust-stellar-population-v1".into(),
        star: StellarInput {
            id: spec.id.clone(), mass_kg: spec.mass_kg,
            radius_m: spec.radius_m, luminosity_w: spec.luminosity_w,
            metallicity_solar: spec.metallicity_solar,
        },
        disk: DiskInput {
            id: format!("{}-disk", spec.id), mass_kg: spec.disk_mass_kg,
            inner_radius_m: spec.disk_inner_radius_m,
            outer_radius_m: spec.disk_outer_radius_m,
            characteristic_radius_m: characteristic,
            metallicity_dex, alpha_viscosity: spec.alpha_viscosity,
            gas_to_dust_ratio: spec.gas_to_dust_ratio, dust_stokes_number: Some(0.003),
            photoevaporation_rate_kg_per_second: spec.photoevaporation_rate_kg_per_second,
        },
        scenario: ScenarioInput {
            id: format!("{}-formation", spec.id),
            disk_lifetime_seconds: spec.disk_lifetime_seconds,
            solid_growth_duration_seconds: 5.0e5 * YEAR,
            embryo_accretion_duration_seconds: 2.5e6 * YEAR,
            // The default preserves the solar-age baseline. Large-cloud experiments can
            // request a different absolute age through an explicit CI/runtime override.
            endpoint_age_seconds: (std::env::var("PSFE_STELLAR_POPULATION_ENDPOINT_AGE_YEARS")
                .ok()
                .and_then(|value| value.parse::<f64>().ok())
                .filter(|age| age.is_finite() && (1.0e6..=2.0e10).contains(age))
                .unwrap_or(4.567e9) * YEAR - spec.formation_time_offset_seconds).max(0.0),
            encounter_integration_seconds: 1.0e8,
            maximum_embryos: 48,
        },
        impact_events: Vec::new(), small_body_regions: population_small_body_regions(spec),
        collision_radii_m: Default::default(), collision_impact_settings: Vec::new(),
        satellite_lifecycle: None, solvers: SolverSettings::default(),
    }
}

fn population_small_body_regions(spec: &StarSpec) -> Vec<RegionInput> {
    let span = spec.disk_outer_radius_m - spec.disk_inner_radius_m;
    if !span.is_finite() || span <= 0.0 {
        return Vec::new();
    }
    let make_region = |id: &str, kind: ReservoirKind, start: f64, end: f64,
                       density: f64, min_radius: f64, max_radius: f64,
                       composition: Composition| RegionInput {
        id: format!("{}-{id}", spec.id),
        kind,
        inner_radius_m: spec.disk_inner_radius_m + span * start,
        outer_radius_m: spec.disk_inner_radius_m + span * end,
        retention_fraction: 1.0,
        bulk_density_kg_m3: density,
        minimum_body_radius_m: min_radius,
        maximum_body_radius_m: max_radius,
        differential_size_exponent: 3.5,
        size_bin_count: Some(12),
        composition,
    };
    vec![
        make_region("asteroid-reservoir", ReservoirKind::AsteroidBelt, 0.08, 0.25,
            2_500.0, 0.5, 50_000.0,
            Composition { silicates: 0.55, carbonaceous: 0.25, water_ice: 0.05, metals: 0.15 }),
        make_region("classical-kuiper-reservoir", ReservoirKind::ClassicalKuiperBelt, 0.35, 0.60,
            1_200.0, 0.5, 50_000.0,
            Composition { silicates: 0.20, carbonaceous: 0.10, water_ice: 0.60, metals: 0.10 }),
        make_region("scattered-disk-reservoir", ReservoirKind::ScatteredDisk, 0.60, 0.80,
            1_000.0, 0.5, 50_000.0,
            Composition { silicates: 0.20, carbonaceous: 0.10, water_ice: 0.60, metals: 0.10 }),
        make_region("detached-comet-reservoir", ReservoirKind::DetachedCometReservoir, 0.82, 0.97,
            800.0, 0.5, 50_000.0,
            Composition { silicates: 0.10, carbonaceous: 0.05, water_ice: 0.75, metals: 0.10 }),
    ]
}

fn small_body_population_summary(system: &serde_json::Value) -> Option<SmallBodyPopulationSummary> {
    let reservoirs = system.get("smallBodyReservoirs")?.get("reservoirs")?.as_array()?;
    let ledger = system.get("smallBodyReservoirs")?;
    let mut summary = SmallBodyPopulationSummary {
        initial_residual_disk_mass_kg: read_number(ledger, "initialResidualDiskMassKg")?,
        mass_conservation_error_kg: read_number(ledger, "massConservationErrorKg")?,
        ..Default::default()
    };
    for reservoir in reservoirs {
        let kind = reservoir.get("kind")?.as_str()?;
        let mut range_summaries = Vec::new();
        let ranges = reservoir.get("diameterSizeRanges")?.as_array()?;
        for range in ranges {
            range_summaries.push(SmallBodyDiameterRangeSummary {
                minimum_diameter_m: read_number(range, "minimumDiameterM")?,
                maximum_diameter_m: read_number(range, "maximumDiameterM")?,
                expected_object_count: read_number(range, "expectedObjectCount")?,
            });
        }
        summary.size_distribution_by_reservoir.push(SmallBodyReservoirSizeSummary {
            reservoir_id: reservoir.get("id")?.as_str()?.to_owned(),
            reservoir_kind: kind.to_owned(),
            expected_object_count: read_number(reservoir, "expectedObjectCount")?,
            retained_mass_kg: read_number(reservoir, "retainedMassKg")?,
            diameter_size_ranges: range_summaries,
        });
        let count = read_number(reservoir, "expectedObjectCount").unwrap_or(0.0);
        let mass = read_number(reservoir, "retainedMassKg").unwrap_or(0.0);
        match kind {
            "asteroid-belt" => {
                summary.asteroid_expected_object_count += count;
                summary.asteroid_belt_mass_kg += mass;
            }
            "classical-kuiper-belt" => {
                summary.classical_kuiper_expected_object_count += count;
                summary.classical_kuiper_belt_mass_kg += mass;
            }
            "scattered-disk" => {
                summary.scattered_disk_expected_object_count += count;
                summary.scattered_disk_mass_kg += mass;
            }
            "detached-comet-reservoir" => {
                summary.detached_comet_expected_object_count += count;
                summary.detached_comet_reservoir_mass_kg += mass;
            }
            _ => {}
        }
    }
    summary.total_expected_object_count = summary.asteroid_expected_object_count
        + summary.classical_kuiper_expected_object_count
        + summary.scattered_disk_expected_object_count
        + summary.detached_comet_expected_object_count;
    summary.total_retained_small_body_mass_kg = summary.asteroid_belt_mass_kg
        + summary.classical_kuiper_belt_mass_kg
        + summary.scattered_disk_mass_kg
        + summary.detached_comet_reservoir_mass_kg;
    Some(summary)
}

fn read_number(value: &serde_json::Value, key: &str) -> Option<f64> {
    value.get(key).and_then(serde_json::Value::as_f64)
}

fn read_satellite(value: &serde_json::Value) -> Option<SatelliteRecord> {
    Some(SatelliteRecord {
        id: value.get("id")?.as_str()?.to_owned(),
        mass_kg: read_number(value, "massKg")?,
        radius_m: read_number(value, "physicalRadiusM")?,
        semi_major_axis_m: value.get("semiMajorAxisM").and_then(serde_json::Value::as_f64),
        eccentricity: value.get("eccentricity").and_then(serde_json::Value::as_f64),
        inclination_rad: value.get("inclinationRad").and_then(serde_json::Value::as_f64),
        orbital_period_seconds: value.get("orbitalPeriodSeconds").and_then(serde_json::Value::as_f64),
        origin: value.get("origin").and_then(serde_json::Value::as_str).map(str::to_owned),
    })
}

fn summarize_planets(system: &serde_json::Value) -> Vec<PlanetRecord> {
    system.get("planets").and_then(serde_json::Value::as_array)
        .map(|planets| planets.iter().filter_map(|planet| {
            let satellites: Vec<SatelliteRecord> = planet.get("satellites")
                .and_then(serde_json::Value::as_array)
                .map(|items| items.iter().filter_map(read_satellite).collect())
                .unwrap_or_default();
            let mut game_data = planet.clone();
            if let Some(atmosphere) = game_data.get_mut("atmosphere").and_then(serde_json::Value::as_object_mut) {
                atmosphere.remove("history");
            }
            if let Some(thermal) = game_data.get_mut("thermal").and_then(serde_json::Value::as_object_mut) {
                thermal.remove("history");
            }
            game_data.as_object_mut().map(|object| object.remove("circumplanetaryGasAccretionHistory"));
            Some(PlanetRecord {
                id: planet.get("id")?.as_str()?.to_owned(),
                mass_kg: read_number(planet, "massKg")?,
                radius_m: read_number(planet, "physicalRadiusM")?,
                semi_major_axis_m: planet.get("orbital")?
                    .get("semiMajorAxisM").and_then(serde_json::Value::as_f64),
                eccentricity: planet.get("orbital")?
                    .get("eccentricity").and_then(serde_json::Value::as_f64),
                inclination_rad: planet.get("orbital")?
                    .get("inclinationRad").and_then(serde_json::Value::as_f64),
                bulk_density_kg_m3: read_number(planet, "bulkDensityKgM3"),
                game_data,
                satellite_count: satellites.len(), satellites,
            })
        }).collect())
        .unwrap_or_default()
}

fn run_one(spec: &StarSpec, runaway_accretion_exponent: f64, maximum_envelope_to_core_ratio: f64) -> PopulationSystemRecord {
    let started = Instant::now();
    let mut record = PopulationSystemRecord {
        ordinal: spec.ordinal, star_id: spec.id.clone(), seed: spec.seed.clone(),
        status: "running".into(), error: None, spectral_class: spec.spectral_class.clone(),
        stellar_mass_solar: spec.mass_kg / M_SUN,
        stellar_radius_solar: spec.radius_m / R_SUN,
        stellar_luminosity_solar: spec.luminosity_w / L_SUN,
        effective_temperature_k: spec.effective_temperature_k,
        metallicity_dex: spec.metallicity_solar.log10(),
        disk_mass_solar: spec.disk_mass_kg / M_SUN,
        disk_inner_radius_au: spec.disk_inner_radius_m / AU,
        disk_outer_radius_au: spec.disk_outer_radius_m / AU,
        disk_lifetime_myr: spec.disk_lifetime_seconds / (1.0e6 * YEAR),
        stellar_formation_time_offset_myr: spec.formation_time_offset_seconds / (1.0e6 * YEAR),
        planet_count: 0, satellite_count: 0, planets: Vec::new(),
        system_wall_time_milliseconds: 0.0, pipeline_wall_time_milliseconds: 0.0,
        stage_wall_time_milliseconds: 0.0,
        stellar_evolution: None, satellite_systems: None,
        circumplanetary_material_ledger: None, gas_accretion_audit: None,
        small_body_population: None, object_information: None, completed: false,
    };
    let pipeline_started = Instant::now();
    match run_formation_pipeline_with_gas_parameters(&formation_request(spec), runaway_accretion_exponent, maximum_envelope_to_core_ratio) {
        Ok(result) => {
            record.pipeline_wall_time_milliseconds = pipeline_started.elapsed().as_secs_f64() * 1000.0;
            record.stage_wall_time_milliseconds = result.diagnostics.iter()
                .map(|stage| stage.wall_time_milliseconds).sum();
            if let Some(system) = result.final_system.as_ref() {
                record.planets = summarize_planets(system);
                record.planet_count = record.planets.len();
                record.satellite_count = record.planets.iter().map(|planet| planet.satellite_count).sum();
                record.stellar_evolution = system.get("stellarEvolution").cloned();
                record.satellite_systems = system.get("satelliteSystems").cloned();
                record.circumplanetary_material_ledger = system.get("circumplanetaryMaterialLedger").cloned();
                record.gas_accretion_audit = system.get("gasAccretionPopulationAudit").cloned();
                record.small_body_population = small_body_population_summary(system);
                // A star is a valid completed result even when its disk never forms
                // planets. Planet and satellite inventories may legitimately be empty.
                record.completed = system.get("stellar").is_some()
                    && record.stellar_evolution.is_some()
                    && record.small_body_population.is_some();
            }
            record.status = if record.completed { "complete".into() } else { "incomplete".into() };
            if !record.completed {
                let has_stellar = system.get("stellar").is_some();
                let has_stellar_evolution = record.stellar_evolution.is_some();
                let has_small_body_ledger = record.small_body_population.is_some();
                record.error = Some(format!(
                    "Incomplete PSFE result: stellar={has_stellar}, stellar_evolution={has_stellar_evolution}, small_body_ledger={has_small_body_ledger}."
                ));
            }
        }
        Err(error) => {
            record.status = "failed".into();
            record.error = Some(error);
        }
    }
    record.system_wall_time_milliseconds = started.elapsed().as_secs_f64() * 1000.0;
    if record.completed {
        record.object_information = Some(crate::object_information::build_system_object_information(&record));
    }
    record
}

fn run_population_systems(specs: &[StarSpec], parallelism: usize, runaway_accretion_exponent: f64, maximum_envelope_to_core_ratio: f64) -> Vec<PopulationSystemRecord> {
    // Browser WASM builds do not assume shared-memory/thread support. Keep the
    // exact same deterministic input order and result ordering, but execute
    // population systems serially in that environment. Native acceptance runs
    // retain bounded parallel execution.
    #[cfg(target_arch = "wasm32")]
    {
        let _ = parallelism;
        specs.iter().map(|spec| run_one(spec, runaway_accretion_exponent, maximum_envelope_to_core_ratio)).collect()
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        if specs.is_empty() {
            return Vec::new();
        }
        let next = AtomicUsize::new(0);
        let output: Mutex<Vec<Option<PopulationSystemRecord>>> =
            Mutex::new((0..specs.len()).map(|_| None).collect());
        let workers = parallelism.max(1).min(specs.len());
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    if index >= specs.len() { break; }
                    let result = run_one(&specs[index], runaway_accretion_exponent, maximum_envelope_to_core_ratio);
                    if let Ok(mut records) = output.lock() {
                        records[index] = Some(result);
                    } else {
                        // A poisoned result lock is unrecoverable for this batch;
                        // preserve the prior fail-fast behavior on native runs.
                        panic!("population result mutex poisoned");
                    }
                });
            }
        });
        output.into_inner().expect("population result mutex poisoned")
            .into_iter().map(|item| item.expect("every population worker must return a result")).collect()
    }
}

fn cluster_dynamics_audit(cluster: &StellarCluster) -> Result<ClusterDynamicsAudit, String> {
    let bodies: Vec<NBody> = cluster.stars.iter().map(|star| NBody {
        id: star.id.clone(), mass_kg: star.initial_mass_kg,
        position_m: star.position_m, velocity_m_per_second: star.velocity_m_per_second,
    }).collect();
    let mut minimum_pair_dynamical_time = f64::INFINITY;
    for i in 0..bodies.len() {
        for j in (i + 1)..bodies.len() {
            let delta = [
                bodies[j].position_m[0] - bodies[i].position_m[0],
                bodies[j].position_m[1] - bodies[i].position_m[1],
                bodies[j].position_m[2] - bodies[i].position_m[2],
            ];
            let distance2 = delta.iter().map(|v| v * v).sum::<f64>();
            let dynamical = (distance2.powf(1.5) / (G * (bodies[i].mass_kg + bodies[j].mass_kg))).sqrt();
            minimum_pair_dynamical_time = minimum_pair_dynamical_time.min(dynamical);
        }
    }
    let dt = (500.0 * YEAR).min(0.04 * minimum_pair_dynamical_time);
    if !dt.is_finite() || dt <= 0.0 {
        return Err("Could not derive a resolved timestep for stellar-cluster gravity.".into());
    }
    let steps = 2_000_u64;
    let result = integrate_n_body(&NBodyInput {
        bodies, time_step_seconds: dt, steps,
    })?;
    Ok(ClusterDynamicsAudit {
        star_count: cluster.star_count,
        integration_duration_years: result.elapsed_time_seconds / YEAR,
        time_step_years: dt / YEAR,
        steps_completed: result.steps_completed,
        initial_energy_j: result.initial_energy_j,
        final_energy_j: result.final_energy_j,
        relative_energy_error: result.relative_energy_error,
        model: "isolated-mutual-Newtonian-point-mass-cluster; kick-drift-kick leapfrog".into(),
        caveats: vec![
            "This integrates stellar centres of mass only; individual planetary systems are formed independently and are not yet hierarchically coupled into the cluster N-body solver.".into(),
            "No gas potential, stellar evolution mass loss, binaries, collisions, tidal field or galactic potential is included.".into(),
            "Initial Plummer positions and Gaussian velocities are approximate cluster conditions, not an exact equilibrium distribution function.".into(),
        ],
    })
}

fn median_value(values: &[f64]) -> Option<f64> {
    if values.is_empty() {
        return None;
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let middle = sorted.len() / 2;
    Some(if sorted.len() % 2 == 0 {
        (sorted[middle - 1] + sorted[middle]) * 0.5
    } else {
        sorted[middle]
    })
}

fn disk_population_audit(
    specs: &[StarSpec],
    systems: &[PopulationSystemRecord],
) -> DiskPopulationAudit {
    let mass_ratios: Vec<f64> = specs.iter()
        .map(|spec| spec.disk_mass_kg / spec.mass_kg).collect();
    let inner_radii: Vec<f64> = specs.iter()
        .map(|spec| spec.disk_inner_radius_m / AU).collect();
    let outer_radii: Vec<f64> = specs.iter()
        .map(|spec| spec.disk_outer_radius_m / AU).collect();
    let lifetimes: Vec<f64> = specs.iter()
        .map(|spec| spec.disk_lifetime_seconds / (1.0e6 * YEAR)).collect();
    let viscosities: Vec<f64> = specs.iter()
        .map(|spec| spec.alpha_viscosity).collect();
    let range = |values: &[f64]| -> (Option<f64>, Option<f64>, Option<f64>) {
        if values.is_empty() {
            (None, None, None)
        } else {
            (
                values.iter().copied().min_by(f64::total_cmp),
                median_value(values),
                values.iter().copied().max_by(f64::total_cmp),
            )
        }
    };
    let (mass_min, mass_median, mass_max) = range(&mass_ratios);
    let (inner_min, inner_median, inner_max) = range(&inner_radii);
    let (outer_min, outer_median, outer_max) = range(&outer_radii);
    let (lifetime_min, lifetime_median, lifetime_max) = range(&lifetimes);
    let (alpha_min, alpha_median, alpha_max) = range(&viscosities);
    DiskPopulationAudit {
        disked_system_count: specs.len(),
        zero_planet_system_count: systems.iter()
            .filter(|system| system.planet_count == 0).count(),
        disk_to_star_mass_ratio_min: mass_min,
        disk_to_star_mass_ratio_median: mass_median,
        disk_to_star_mass_ratio_max: mass_max,
        disk_inner_radius_au_min: inner_min,
        disk_inner_radius_au_median: inner_median,
        disk_inner_radius_au_max: inner_max,
        disk_outer_radius_au_min: outer_min,
        disk_outer_radius_au_median: outer_median,
        disk_outer_radius_au_max: outer_max,
        disk_lifetime_myr_min: lifetime_min,
        disk_lifetime_myr_median: lifetime_median,
        disk_lifetime_myr_max: lifetime_max,
        alpha_viscosity_min: alpha_min,
        alpha_viscosity_median: alpha_median,
        alpha_viscosity_max: alpha_max,
    }
}

/// Generate stellar systems; cloud/nebula population size emerges from the gas budget.
pub fn generate_stellar_population_systems(
    config: &PopulationBatchConfig,
) -> Result<PopulationBatchResult, String> {
    generate_stellar_population_systems_with_gas_parameters(config, 0.0, default_maximum_envelope_to_core_ratio())
}

/// Generate a population with an explicit live gas-envelope growth feedback exponent.
pub fn generate_stellar_population_systems_with_runaway_accretion_exponent(
    config: &PopulationBatchConfig,
    runaway_accretion_exponent: f64,
) -> Result<PopulationBatchResult, String> {
    generate_stellar_population_systems_with_gas_parameters(config, runaway_accretion_exponent, default_maximum_envelope_to_core_ratio())
}

/// Generate a population with explicit gas-envelope sensitivity parameters.
pub fn generate_stellar_population_systems_with_gas_parameters(
    config: &PopulationBatchConfig,
    runaway_accretion_exponent: f64,
    maximum_envelope_to_core_ratio: f64,
) -> Result<PopulationBatchResult, String> {
    if !runaway_accretion_exponent.is_finite() || runaway_accretion_exponent < 0.0 {
        return Err("Runaway accretion exponent must be finite and non-negative.".into());
    }
    if !maximum_envelope_to_core_ratio.is_finite() || maximum_envelope_to_core_ratio <= 0.0 {
        return Err("Maximum envelope-to-core ratio must be finite and positive.".into());
    }
    validate_config(config)?;
    let batch_started = Instant::now();
    let cluster = sample_population(config)?;
    let total_stellar_mass_solar: f64 = cluster.stars.iter()
        .map(|star| star.initial_mass_solar).sum();

    let cloud = match config.scenario {
        PopulationScenario::MolecularCloud | PopulationScenario::NebularComplex =>
            Some(cloud_audit(config, total_stellar_mass_solar)?),
        _ => None,
    };
    let clumps = if config.scenario == PopulationScenario::NebularComplex {
        nebula_clumps(&cluster, config, total_stellar_mass_solar)
    } else { Vec::new() };
    let dynamics = if config.scenario == PopulationScenario::GravitationalCluster {
        Some(cluster_dynamics_audit(&cluster)?)
    } else { None };

    let specs = build_star_specs(&cluster, config)?;
    #[cfg(target_arch = "wasm32")]
    let parallelism = 1;
    #[cfg(not(target_arch = "wasm32"))]
    let parallelism = config.parallelism.min(specs.len()).min(
        std::thread::available_parallelism().map(|n| n.get()).unwrap_or(1)
    ).max(1);
    let systems = run_population_systems(&specs, parallelism, runaway_accretion_exponent, maximum_envelope_to_core_ratio);
    let disk_audit = disk_population_audit(&specs, &systems);
    let total_wall_time = batch_started.elapsed().as_secs_f64() * 1000.0;
    let mut durations: Vec<f64> = systems.iter()
        .map(|system| system.system_wall_time_milliseconds).collect();
    durations.sort_by(f64::total_cmp);
    let median = if durations.is_empty() { 0.0 } else if durations.len() % 2 == 0 {
        (durations[durations.len()/2 - 1] + durations[durations.len()/2]) * 0.5
    } else { durations[durations.len()/2] };
    let completed = systems.iter().filter(|system| system.completed).count();
    let total_planets = systems.iter().map(|system| system.planet_count).sum();
    let total_satellites = systems.iter().map(|system| system.satellite_count).sum();
    let maximum = durations.last().copied().unwrap_or(0.0);
    let average = if durations.is_empty() { 0.0 } else {
        durations.iter().sum::<f64>() / durations.len() as f64
    };

    let mut caveats = vec![
        "Each listed star receives a separate full Rust PSFE run. A star is complete when stellar data and stellar evolution are finalized; zero planets and zero moons are valid outcomes.".into(),
        "Planetary systems are separate local circumstellar calculations. Each completed system now runs the small-body reservoir ledger; only the gravitational-cluster scenario integrates mutual stellar gravity, and it does not yet feed cluster perturbations into each planetary architecture.".into(),
        "Pre-main-sequence contraction and accretion-powered disk irradiation are now included as reduced-order histories; individual accretion bursts and full stellar-structure evolution are not resolved.".into(),
        "Cloud and cluster members receive deterministic formation-time offsets based on cloud free-fall or cluster crossing times; these are population-level chronology priors, not a resolved turbulent star-formation chronology.".into(),
        "Binary mass transfer, common-envelope evolution and stellar mergers are not yet coupled to the individual stellar tracks.".into(),
    ];
    match config.scenario {
        PopulationScenario::IndependentStars => caveats.push(
            "Independent population mode samples stellar masses from an IMF directly; it does not simulate a molecular-cloud collapse.".into()
        ),
        PopulationScenario::GravitationalCluster => caveats.push(
            "Cluster membership and phase-space conditions are correlated through a shared Plummer model; the stars interact gravitationally during the reported cluster integration.".into()
        ),
        PopulationScenario::MolecularCloud => caveats.push(
            "The common molecular cloud is audited for Jeans instability and global/core mass closure. Core multiplicity is a seeded IMF fragmentation prescription, not a resolved radiation-hydrodynamic collapse.".into()
        ),
        PopulationScenario::NebularComplex => caveats.push(
            "Nebula mode is a clumpy/filamentary molecular-gas complex with local stellar subgroups. 'Nebula' is not a separate universal formation mechanism from molecular clouds; this test distinguishes morphology and substructure, not a different law of star formation.".into()
        ),
    }

    let cluster_information = Some(crate::object_information::build_cluster_object_information(
        &cluster, cloud.as_ref(), &clumps, dynamics.as_ref(),
    ));

    Ok(PopulationBatchResult {
        schema_version: PSFE_SCHEMA_VERSION, seed: config.seed.clone(),
        scenario: config.scenario,
        requested_star_count: if matches!(config.scenario, PopulationScenario::MolecularCloud | PopulationScenario::NebularComplex) { 0 } else { config.star_count },
        generated_star_count: systems.len(), completed_system_count: completed,
        incomplete_system_count: systems.len() - completed,
        total_planet_count: total_planets, total_satellite_count: total_satellites,
        total_wall_time_milliseconds: total_wall_time,
        average_system_wall_time_milliseconds: average,
        median_system_wall_time_milliseconds: median,
        maximum_system_wall_time_milliseconds: maximum,
        parallelism_used: parallelism, cloud_audit: cloud,
        nebula_clumps: clumps, cluster_dynamics: dynamics,
        cluster_information,
        disk_population_audit: disk_audit,
        systems, caveats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    pub fn test_config(scenario: PopulationScenario, count: usize) -> PopulationBatchConfig {
        PopulationBatchConfig {
            seed: format!("astral1-population-{:?}-{count}", scenario),
            scenario, star_count: count, parallelism: 4,
            cluster_half_mass_radius_pc: 1.0,
            mean_metallicity_dex: -0.05, metallicity_scatter_dex: 0.08,
            virial_ratio: 0.5, molecular_cloud_radius_pc: 5.0,
            molecular_cloud_temperature_k: 12.0,
            global_star_formation_efficiency: 0.02,
            cloud_mass_solar: if scenario == PopulationScenario::NebularComplex { 2_700.0 } else { 2_500.0 },
            nebula_clump_count: 6,
        }
    }

    #[test]
    fn stellar_disk_population_has_seeded_mass_and_size_diversity() {
        let config = test_config(PopulationScenario::IndependentStars, 50);
        let cluster = sample_population(&config).unwrap();
        let specs = build_star_specs(&cluster, &config).unwrap();
        let audit = disk_population_audit(&specs, &[]);
        assert_eq!(audit.disked_system_count, 50);
        assert!(audit.disk_to_star_mass_ratio_min.unwrap() >= 0.001);
        assert!(audit.disk_to_star_mass_ratio_max.unwrap() <= 0.15);
        assert!(audit.disk_to_star_mass_ratio_max.unwrap()
            > audit.disk_to_star_mass_ratio_min.unwrap());
        assert!(audit.disk_outer_radius_au_max.unwrap()
            > audit.disk_outer_radius_au_min.unwrap());
        assert!(audit.disk_lifetime_myr_max.unwrap()
            > audit.disk_lifetime_myr_min.unwrap());
        assert!(audit.alpha_viscosity_max.unwrap()
            > audit.alpha_viscosity_min.unwrap());
        assert!(audit.disk_lifetime_myr_min.unwrap() >= 0.3);
        assert!(audit.disk_lifetime_myr_max.unwrap() <= 10.0);
        assert!(audit.alpha_viscosity_min.unwrap() >= 1.0e-4);
        assert!(audit.alpha_viscosity_max.unwrap() <= 1.0e-2);
        assert_eq!(audit.zero_planet_system_count, 0);
    }

    #[test]
    fn cloud_population_has_seeded_non_coeval_formation_epochs() {
        let config = test_config(PopulationScenario::MolecularCloud, 50);
        let cluster = sample_population(&config).unwrap();
        let first = build_star_specs(&cluster, &config).unwrap();
        let second = build_star_specs(&cluster, &config).unwrap();
        let offsets = first.iter().map(|spec| spec.formation_time_offset_seconds).collect::<Vec<_>>();
        assert!(offsets.iter().all(|offset| *offset >= 0.0));
        let maximum_offset = offsets.iter().copied().max_by(f64::total_cmp).unwrap();
        let minimum_offset = offsets.iter().copied().min_by(f64::total_cmp).unwrap();
        assert!(maximum_offset > minimum_offset);
        assert_eq!(first.iter().map(|spec| spec.formation_time_offset_seconds).collect::<Vec<_>>(),
            second.iter().map(|spec| spec.formation_time_offset_seconds).collect::<Vec<_>>());
        let maximum_window = formation_time_window_seconds(&cluster, &config);
        assert!(offsets.iter().all(|offset| *offset <= maximum_window));
    }

    #[test]
    fn independent_stars_have_no_shared_cloud_formation_delay() {
        let config = test_config(PopulationScenario::IndependentStars, 8);
        let cluster = sample_population(&config).unwrap();
        let specs = build_star_specs(&cluster, &config).unwrap();
        assert!(specs.iter().all(|spec| spec.formation_time_offset_seconds == 0.0));
    }

    #[test]
    fn cloud_budget_is_gravitationally_unstable_and_closed() {
        let config = test_config(PopulationScenario::MolecularCloud, 50);
        let cluster = sample_population(&config).unwrap();
        let mass: f64 = cluster.stars.iter().map(|star| star.initial_mass_solar).sum();
        let audit = cloud_audit(&config, mass).unwrap();
        assert!(audit.gravitationally_unstable);
        assert!(audit.residual_gas_mass_solar > 0.0);
        assert!(audit.stellar_mass_formed_solar / audit.cloud_mass_solar
            <= config.global_star_formation_efficiency + 1e-12);
        assert!((audit.cloud_mass_solar - audit.stellar_core_mass_budget_solar
            - audit.residual_gas_mass_solar).abs() < 1e-9);
    }

    #[test]
    fn nebula_has_distributed_clumps_and_conserves_stellar_core_mass() {
        let config = test_config(PopulationScenario::NebularComplex, 50);
        let cluster = sample_population(&config).unwrap();
        let mass: f64 = cluster.stars.iter().map(|star| star.initial_mass_solar).sum();
        let clumps = nebula_clumps(&cluster, &config, mass);
        assert_eq!(clumps.len(), config.nebula_clump_count);
        assert_eq!(clumps.iter().map(|clump| clump.member_star_count).sum::<usize>(), cluster.stars.len());
        let core_mass: f64 = clumps.iter().map(|clump| clump.assigned_core_mass_solar).sum();
        assert!((core_mass - mass / 0.25).abs() / core_mass < 1e-12);
    }

    #[test]
    fn cluster_dynamics_runs_with_mutual_stellar_gravity() {
        let config = test_config(PopulationScenario::GravitationalCluster, 50);
        let cluster = sample_population(&config).unwrap();
        let dynamics = cluster_dynamics_audit(&cluster).unwrap();
        assert_eq!(dynamics.star_count, 50);
        assert_eq!(dynamics.steps_completed, 2_000);
        assert!(dynamics.integration_duration_years > 0.0);
        assert!(dynamics.relative_energy_error.is_finite());
    }
}
