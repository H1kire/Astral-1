//! End-to-end reduced-order satellite-system lifecycle orchestration.
//! This composes independently validated physical stages without inventing events
//! or energy-loss channels. All values use SI units.
use serde::{Deserialize, Serialize};

use crate::circumplanetary_dust_2d::{
    evolve_circumplanetary_dust_2d, CircumplanetaryDust2DInput, CircumplanetaryDust2DResult,
};
use crate::circumplanetary_hydrodynamics_2d::{
    evolve_circumplanetary_hydrodynamics_2d, CircumplanetaryHydro2DInput,
    CircumplanetaryHydro2DResult,
};
use crate::circumplanetary_formation::{
    form_circumplanetary_satellite_systems, CircumplanetaryFormationInput,
    CircumplanetaryFormationResult,
};
use crate::satellite_formation::{
    accrete_circumplanetary_disk, evolve_circumplanetary_disk,
    CircumplanetaryAccretionInput, CircumplanetaryAccretionResult,
    CircumplanetaryDiskEvolutionInput, CircumplanetaryDiskEvolutionResult,
};
use crate::satellite_interactions::{
    capture_satellite_with_dissipation, evaluate_encounter_capture, evolve_planetary_ring,
    capture_asteroid_as_satellite, AsteroidSatelliteCaptureInput, AsteroidSatelliteCaptureSnapshot,
    CapturedSatellite, EncounterCaptureInput, EncounterCaptureResult, RingEvolutionInput,
    RingEvolutionSnapshot, SatelliteCaptureInput, SatelliteCaptureSnapshot,
};
use crate::satellite_tides::{
    evolve_satellite_tides, SatelliteTidalEvolutionInput, SatelliteTidalEvolutionSnapshot,
};
use crate::satellite_dynamics::{
    integrate_satellite_system, SatelliteSystemDynamicsInput, SatelliteSystemDynamicsResult,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteCaptureRequest {
    pub parent_id: String,
    pub input: SatelliteCaptureInput,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AsteroidCaptureRequest {
    pub parent_id: String,
    pub input: AsteroidSatelliteCaptureInput,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EncounterCaptureRequest {
    pub parent_id: String,
    pub planetary: bool,
    pub input: EncounterCaptureInput,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RingEvolutionRequest {
    pub parent_id: String,
    pub input: RingEvolutionInput,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryHydro2DRequest {
    /// Lifecycle parent identity; it is metadata and is not inferred from disk parameters.
    pub parent_id: String,
    pub input: CircumplanetaryHydro2DInput,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryHydro2DRecord {
    pub parent_id: String,
    pub evolution: CircumplanetaryHydro2DResult,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryDust2DRequest {
    pub id: String, pub parent_id: String, pub gas_disk_id: String,
    pub temperature_k: Vec<f64>, pub mean_molecular_weight: f64,
    pub initial_dust_surface_density_kg_m2: Vec<f64>, pub stokes_number: Vec<f64>,
    pub turbulent_schmidt_number: f64, pub duration_seconds: f64,
    pub maximum_time_steps: Option<usize>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryDust2DRecord {
    pub id: String, pub parent_id: String, pub gas_disk_id: String,
    pub evolution: CircumplanetaryDust2DResult,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetarySolidAccretionRequest {
    pub id: String,
    pub parent_id: String,
    pub gas_disk_id: String,
    pub dust_bin_id: String,
    /// Explicit embryo IDs; an empty list deliberately means no capture.
    #[serde(default)]
    pub embryo_ids: Vec<String>,
    pub duration_seconds: f64,
    pub maximum_time_steps: Option<usize>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetarySolidAccretionRecord {
    pub evolution: crate::circumplanetary_solid_accretion::CircumplanetarySolidAccretionResult,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteSystemPipelineInput {
    #[serde(default)]
    pub circumplanetary_formation: Option<CircumplanetaryFormationInput>,
    #[serde(default)]
    pub satellite_captures: Vec<SatelliteCaptureRequest>,
    /// Resolved 10–100 km asteroids; smaller bodies remain in the small-body reservoir.
    #[serde(default)]
    pub asteroid_captures: Vec<AsteroidCaptureRequest>,
    #[serde(default)]
    pub encounter_captures: Vec<EncounterCaptureRequest>,
    #[serde(default)]
    pub ring_evolutions: Vec<RingEvolutionRequest>,
    #[serde(default)]
    pub tidal_evolutions: Vec<SatelliteTidalEvolutionInput>,
    #[serde(default)]
    pub circumplanetary_accretion: Vec<CircumplanetaryAccretionInput>,
    #[serde(default)]
    pub circumplanetary_disk_evolution: Vec<CircumplanetaryDiskEvolutionInput>,
    /// Optional 2D gas-disk evolutions, explicitly associated with their parent bodies.
    #[serde(default)]
    pub circumplanetary_hydrodynamics_2d: Vec<CircumplanetaryHydro2DRequest>,
    /// Dust bins consume the exact evolved gas state identified by gasDiskId.
    #[serde(default)]
    pub circumplanetary_dust_2d: Vec<CircumplanetaryDust2DRequest>,
    /// Consume evolved 2D dust and grow explicitly selected satellite embryos.
    #[serde(default)]
    pub circumplanetary_solid_accretion: Vec<CircumplanetarySolidAccretionRequest>,
    /// Optional direct mutual N-body evolution; all satellite states must match lifecycle records.
    #[serde(default)]
    pub satellite_dynamics: Option<SatelliteSystemDynamicsInput>,
    /// Optional physical moonlet collision closure; requires explicit satelliteDynamics phases.
    #[serde(default)]
    pub satellite_collision_resolution: Option<crate::satellite_dynamics::SatelliteCollisionResolutionConfig>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteLifecycleRecord {
    pub id: String,
    pub parent_id: String,
    pub mass_kg: f64,
    pub physical_radius_m: f64,
    pub initial_semi_major_axis_m: f64,
    pub final_semi_major_axis_m: f64,
    pub eccentricity: f64,
    pub origin: String,
    pub tidal_evolution_index: Option<usize>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteSystemMassLedger {
    pub circumplanetary_formed_satellite_mass_kg: f64,
    pub dissipative_capture_mass_kg: f64,
    pub asteroid_capture_mass_kg: f64,
    pub encounter_capture_mass_kg: f64,
    pub ring_accreted_satellite_mass_kg: f64,
    pub solid_accreted_satellite_mass_kg: f64,
    pub total_satellite_mass_kg: f64,
    pub satellite_count: usize,
    pub mass_sources_require_independent_inputs: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteSystemPipelineResult {
    pub status: String,
    pub circumplanetary_formation: Option<CircumplanetaryFormationResult>,
    pub satellite_captures: Vec<SatelliteCaptureSnapshot>,
    pub asteroid_captures: Vec<AsteroidSatelliteCaptureSnapshot>,
    pub encounter_captures: Vec<EncounterCaptureResult>,
    pub ring_evolutions: Vec<RingEvolutionSnapshot>,
    pub tidal_evolutions: Vec<SatelliteTidalEvolutionSnapshot>,
    pub circumplanetary_accretion: Vec<CircumplanetaryAccretionResult>,
    pub circumplanetary_disk_evolution: Vec<CircumplanetaryDiskEvolutionResult>,
    pub circumplanetary_hydrodynamics_2d: Vec<CircumplanetaryHydro2DRecord>,
    pub circumplanetary_dust_2d: Vec<CircumplanetaryDust2DRecord>,
    pub circumplanetary_solid_accretion: Vec<CircumplanetarySolidAccretionRecord>,
    pub satellites: Vec<SatelliteLifecycleRecord>,
    pub mass_ledger: SatelliteSystemMassLedger,
    pub satellite_dynamics: Option<SatelliteSystemDynamicsResult>,
    pub satellite_collision_evolution: Option<crate::satellite_embryo_collisions::SatelliteCollisionEvolutionResult>,
    pub caveats: Vec<String>,
}

fn insert_satellite(
    records: &mut Vec<SatelliteLifecycleRecord>,
    record: SatelliteLifecycleRecord,
) -> Result<(), String> {
    if record.id.trim().is_empty() { return Err("Satellite IDs must not be empty.".into()); }
    if records.iter().any(|existing| existing.id == record.id) {
        return Err(format!("Duplicate satellite ID in combined lifecycle: {}.", record.id));
    }
    if !record.mass_kg.is_finite() || record.mass_kg <= 0.0
        || !record.physical_radius_m.is_finite() || record.physical_radius_m <= 0.0
        || !record.initial_semi_major_axis_m.is_finite() || record.initial_semi_major_axis_m <= 0.0
        || !record.eccentricity.is_finite() || !(0.0..1.0).contains(&record.eccentricity) {
        return Err(format!("Satellite {} has invalid physical state.", record.id));
    }
    records.push(record);
    Ok(())
}

pub fn run_satellite_system_pipeline(
    input: &SatelliteSystemPipelineInput,
) -> Result<SatelliteSystemPipelineResult, String> {
    run_satellite_system_pipeline_with_seeded_satellites(input, &[])
}

/// Run caller-configured lifecycle stages against satellites already formed by
/// the main PSFE disk pipeline. Their measured mass, radius, orbit and parent
/// identity remain authoritative; tidal inputs provide only the missing parent
/// and dissipation parameters.
pub fn run_satellite_system_pipeline_with_seeded_satellites(
    input: &SatelliteSystemPipelineInput,
    seeded_satellites: &[SatelliteLifecycleRecord],
) -> Result<SatelliteSystemPipelineResult, String> {
    // Validate request identity before executing any expensive lifecycle stage.
    // This keeps duplicate-parent errors deterministic and side-effect free.
    let mut requested_hydro_parents = std::collections::HashSet::new();
    for request in &input.circumplanetary_hydrodynamics_2d {
        if request.parent_id.trim().is_empty() {
            return Err("2D circumplanetary hydrodynamics parentId must not be empty.".into());
        }
        if !requested_hydro_parents.insert(request.parent_id.as_str()) {
            return Err(format!("More than one 2D CPD hydrodynamics request was supplied for parent '{}'.", request.parent_id));
        }
    }

    let cpd = match &input.circumplanetary_formation {
        Some(request) => Some(form_circumplanetary_satellite_systems(request)?),
        None => None,
    };
    let mut satellites = Vec::new();
    let mut cpd_mass = 0.0;
    for seeded in seeded_satellites {
        insert_satellite(&mut satellites, seeded.clone())?;
        cpd_mass += seeded.mass_kg;
    }
    if let Some(result) = &cpd {
        for planet in &result.planets {
            for moon in &planet.satellites {
                insert_satellite(&mut satellites, SatelliteLifecycleRecord {
                    id: moon.id.clone(), parent_id: planet.parent_id.clone(), mass_kg: moon.mass_kg,
                    physical_radius_m: moon.physical_radius_m,
                    initial_semi_major_axis_m: moon.semi_major_axis_m,
                    final_semi_major_axis_m: moon.semi_major_axis_m,
                    eccentricity: moon.eccentricity, origin: moon.origin.clone(),
                    tidal_evolution_index: None,
                })?;
                cpd_mass += moon.mass_kg;
            }
        }
    }

    let mut satellite_captures = Vec::with_capacity(input.satellite_captures.len());
    let mut dissipative_capture_mass = 0.0;
    for request in &input.satellite_captures {
        if request.parent_id.trim().is_empty() { return Err("Capture parentId must not be empty.".into()); }
        let result = capture_satellite_with_dissipation(&request.input)?;
        if let Some(moon) = &result.satellite {
            insert_captured(&mut satellites, &request.parent_id, moon)?;
            dissipative_capture_mass += moon.mass_kg;
        }
        satellite_captures.push(result);
    }

    let mut asteroid_captures = Vec::with_capacity(input.asteroid_captures.len());
    let mut asteroid_capture_mass = 0.0;
    for request in &input.asteroid_captures {
        if request.parent_id.trim().is_empty() {
            return Err("Asteroid-capture parentId must not be empty.".into());
        }
        let result = capture_asteroid_as_satellite(&request.input)?;
        if let Some(moon) = &result.capture.satellite {
            insert_captured(&mut satellites, &request.parent_id, moon)?;
            asteroid_capture_mass += moon.mass_kg;
        }
        asteroid_captures.push(result);
    }

    let mut encounter_captures = Vec::with_capacity(input.encounter_captures.len());
    let mut encounter_capture_mass = 0.0;
    for request in &input.encounter_captures {
        if request.parent_id.trim().is_empty() { return Err("Encounter parentId must not be empty.".into()); }
        let result = evaluate_encounter_capture(&request.input, request.planetary)?;
        if result.captured {
            let axis = result.semi_major_axis_m.ok_or("Captured encounter is missing semi-major axis.")?;
            let eccentricity = result.eccentricity.ok_or("Captured encounter is missing eccentricity.")?;
            let mass = request.input.intruder_mass_kg;
            let radius = (3.0 * mass / (4.0 * std::f64::consts::PI * 1500.0)).cbrt();
            insert_satellite(&mut satellites, SatelliteLifecycleRecord {
                id: format!("{}-captured-moon", request.input.id),
                parent_id: request.parent_id.clone(), mass_kg: mass, physical_radius_m: radius,
                initial_semi_major_axis_m: axis, final_semi_major_axis_m: axis,
                eccentricity, origin: if request.planetary { "planetary-capture" } else { "gravitational-capture" }.into(),
                tidal_evolution_index: None,
            })?;
            encounter_capture_mass += mass;
        }
        encounter_captures.push(result);
    }

    let mut ring_evolutions = Vec::with_capacity(input.ring_evolutions.len());
    let mut ring_mass = 0.0;
    for request in &input.ring_evolutions {
        if request.parent_id.trim().is_empty() { return Err("Ring parentId must not be empty.".into()); }
        let result = evolve_planetary_ring(&request.input)?;
        if let Some(moon) = &result.satellite {
            insert_satellite(&mut satellites, SatelliteLifecycleRecord {
                id: moon.id.clone(), parent_id: request.parent_id.clone(), mass_kg: moon.mass_kg,
                physical_radius_m: moon.physical_radius_m,
                initial_semi_major_axis_m: moon.semi_major_axis_m,
                final_semi_major_axis_m: moon.semi_major_axis_m,
                eccentricity: 0.0, origin: moon.origin.clone(), tidal_evolution_index: None,
            })?;
            ring_mass += moon.mass_kg;
        }
        ring_evolutions.push(result);
    }

    let mut tidal_evolutions = Vec::with_capacity(input.tidal_evolutions.len());
    for request in &input.tidal_evolutions {
        let index = satellites.iter().position(|moon| moon.id == request.id)
            .ok_or_else(|| format!("Tidal evolution references unknown satellite ID: {}.", request.id))?;
        if satellites[index].eccentricity > 1.0e-8 {
            return Err(format!(
                "Tidal model is circular-orbit only; satellite {} has eccentricity {}. Circularize it in a dedicated stage first.",
                request.id, satellites[index].eccentricity
            ));
        }
        if satellites[index].tidal_evolution_index.is_some() {
            return Err(format!("Satellite {} has more than one tidal evolution request.", request.id));
        }
        let mut physical_request = request.clone();
        physical_request.satellite_mass_kg = satellites[index].mass_kg;
        physical_request.satellite_radius_m = satellites[index].physical_radius_m;
        physical_request.satellite_semi_major_axis_m = satellites[index].initial_semi_major_axis_m;
        physical_request.satellite_bulk_density_kg_m3 = satellites[index].mass_kg
            / ((4.0 / 3.0) * std::f64::consts::PI * satellites[index].physical_radius_m.powi(3));
        let result = evolve_satellite_tides(&physical_request)?;
        satellites[index].final_semi_major_axis_m = result.final_semi_major_axis_m;
        satellites[index].tidal_evolution_index = Some(tidal_evolutions.len());
        tidal_evolutions.push(result);
    }

    let circumplanetary_accretion = input.circumplanetary_accretion.iter()
        .map(accrete_circumplanetary_disk).collect::<Result<Vec<_>, _>>()?;
    let circumplanetary_disk_evolution = input.circumplanetary_disk_evolution.iter()
        .map(evolve_circumplanetary_disk).collect::<Result<Vec<_>, _>>()?;

    let mut circumplanetary_hydrodynamics_2d = Vec::with_capacity(input.circumplanetary_hydrodynamics_2d.len());
    let mut hydro_parent_ids = std::collections::HashSet::new();
    for request in &input.circumplanetary_hydrodynamics_2d {
        if request.parent_id.trim().is_empty() {
            return Err("2D circumplanetary hydrodynamics parentId must not be empty.".into());
        }
        if !hydro_parent_ids.insert(request.parent_id.as_str()) {
            return Err(format!("More than one 2D CPD hydrodynamics request was supplied for parent '{}'.", request.parent_id));
        }
        let evolution = evolve_circumplanetary_hydrodynamics_2d(&request.input)?;
        circumplanetary_hydrodynamics_2d.push(CircumplanetaryHydro2DRecord {
            parent_id: request.parent_id.clone(), evolution,
        });
    }

    let mut circumplanetary_dust_2d = Vec::with_capacity(input.circumplanetary_dust_2d.len());
    let mut dust_ids = std::collections::HashSet::new();
    for request in &input.circumplanetary_dust_2d {
        if request.id.trim().is_empty() || request.parent_id.trim().is_empty() || request.gas_disk_id.trim().is_empty() {
            return Err("2D circumplanetary dust id, parentId and gasDiskId must not be empty.".into());
        }
        if !dust_ids.insert(request.id.as_str()) { return Err(format!("Duplicate 2D CPD dust-bin ID '{}'.", request.id)); }
        let gas = circumplanetary_hydrodynamics_2d.iter()
            .find(|record| record.evolution.id == request.gas_disk_id && record.parent_id == request.parent_id)
            .ok_or_else(|| format!("2D CPD dust request '{}' references missing gas disk '{}' for parent '{}'.", request.id, request.gas_disk_id, request.parent_id))?;
        let dust_input = CircumplanetaryDust2DInput {
            id: request.id.clone(), gas: gas.evolution.clone(),
            temperature_k: request.temperature_k.clone(), mean_molecular_weight: request.mean_molecular_weight,
            initial_dust_surface_density_kg_m2: request.initial_dust_surface_density_kg_m2.clone(),
            stokes_number: request.stokes_number.clone(), turbulent_schmidt_number: request.turbulent_schmidt_number,
            duration_seconds: request.duration_seconds, maximum_time_steps: request.maximum_time_steps,
        };
        let evolution = evolve_circumplanetary_dust_2d(&dust_input)?;
        circumplanetary_dust_2d.push(CircumplanetaryDust2DRecord {
            id: request.id.clone(), parent_id: request.parent_id.clone(), gas_disk_id: request.gas_disk_id.clone(), evolution,
        });
    }

    // Convert the evolved 2D dust reservoir into embryo mass through a conservative,
    // competitive sink. Gas, dust and embryo identities must all match explicitly.
    let mut circumplanetary_solid_accretion = Vec::with_capacity(input.circumplanetary_dust_2d.len());
    let mut solid_accreted_mass = 0.0;
    let mut solid_request_ids = std::collections::HashSet::new();
    let mut consumed_dust_bins = std::collections::HashSet::new();
    let mut effective_solid_requests = input.circumplanetary_solid_accretion.clone();
    for dust_request in &input.circumplanetary_dust_2d {
        let explicitly_configured = effective_solid_requests.iter().any(|request|
            request.parent_id == dust_request.parent_id && request.dust_bin_id == dust_request.id);
        if explicitly_configured { continue; }
        let gas_request = input.circumplanetary_hydrodynamics_2d.iter()
            .find(|record| record.parent_id == dust_request.parent_id
                && record.input.id == dust_request.gas_disk_id)
            .ok_or_else(|| format!("Automatic solid accretion cannot resolve gas disk '{}' for dust bin '{}'.", dust_request.gas_disk_id, dust_request.id))?;
        let inner = gas_request.input.radial_edges_m.first().copied().unwrap_or(0.0);
        let outer = gas_request.input.radial_edges_m.last().copied().unwrap_or(0.0);
        let embryo_ids = satellites.iter()
            .filter(|satellite| satellite.parent_id == dust_request.parent_id
                && satellite.final_semi_major_axis_m > inner
                && satellite.final_semi_major_axis_m < outer)
            .map(|satellite| satellite.id.clone())
            .collect();
        effective_solid_requests.push(CircumplanetarySolidAccretionRequest {
            id: format!("{}-automatic-solid-accretion", dust_request.id),
            parent_id: dust_request.parent_id.clone(),
            gas_disk_id: dust_request.gas_disk_id.clone(),
            dust_bin_id: dust_request.id.clone(),
            embryo_ids,
            // Operator-split over the same physical interval as dust transport.
            duration_seconds: dust_request.duration_seconds,
            maximum_time_steps: dust_request.maximum_time_steps,
        });
    }
    // Validate request identity and single-consumer ownership before resolving
    // external disk references, so duplicate consumption is never masked by a
    // missing-disk error from the first request.
    for request in &effective_solid_requests {
        if request.id.trim().is_empty() || request.parent_id.trim().is_empty()
            || request.gas_disk_id.trim().is_empty() || request.dust_bin_id.trim().is_empty() {
            return Err("Solid-accretion id, parentId, gasDiskId and dustBinId must not be empty.".into());
        }
        if !solid_request_ids.insert(request.id.as_str()) {
            return Err(format!("Duplicate solid-accretion request ID '{}'.", request.id));
        }
        if !consumed_dust_bins.insert((request.parent_id.as_str(), request.dust_bin_id.as_str())) {
            return Err(format!("Dust bin '{}' for parent '{}' is consumed by more than one solid-accretion request.", request.dust_bin_id, request.parent_id));
        }
    }
    solid_request_ids.clear();
    consumed_dust_bins.clear();

    for request in &effective_solid_requests {
        if request.id.trim().is_empty() || request.parent_id.trim().is_empty()
            || request.gas_disk_id.trim().is_empty() || request.dust_bin_id.trim().is_empty() {
            return Err("Solid-accretion id, parentId, gasDiskId and dustBinId must not be empty.".into());
        }
        if !solid_request_ids.insert(request.id.as_str()) {
            return Err(format!("Duplicate solid-accretion request ID '{}'.", request.id));
        }
        if !consumed_dust_bins.insert((request.parent_id.as_str(), request.dust_bin_id.as_str())) {
            return Err(format!("Dust bin '{}' for parent '{}' is consumed by more than one solid-accretion request.", request.dust_bin_id, request.parent_id));
        }
        let dust_record = circumplanetary_dust_2d.iter()
            .find(|record| record.id == request.dust_bin_id
                && record.parent_id == request.parent_id
                && record.gas_disk_id == request.gas_disk_id)
            .ok_or_else(|| format!("Solid-accretion request '{}' references missing evolved dust bin '{}' for parent '{}'.", request.id, request.dust_bin_id, request.parent_id))?;
        let gas_record = circumplanetary_hydrodynamics_2d.iter()
            .find(|record| record.parent_id == request.parent_id && record.evolution.id == request.gas_disk_id)
            .ok_or_else(|| format!("Solid-accretion request '{}' references missing gas disk '{}'.", request.id, request.gas_disk_id))?;
        let gas_request = input.circumplanetary_hydrodynamics_2d.iter()
            .find(|record| record.parent_id == request.parent_id && record.input.id == request.gas_disk_id)
            .ok_or_else(|| format!("Solid-accretion request '{}' cannot resolve the original gas-disk parameters.", request.id))?;
        let dust_request = input.circumplanetary_dust_2d.iter()
            .find(|record| record.id == request.dust_bin_id && record.parent_id == request.parent_id
                && record.gas_disk_id == request.gas_disk_id)
            .ok_or_else(|| format!("Solid-accretion request '{}' cannot resolve the original dust-bin parameters.", request.id))?;
        let mut embryo_ids = std::collections::HashSet::new();
        let mut embryos = Vec::new();
        for embryo_id in &request.embryo_ids {
            if embryo_id.trim().is_empty() || !embryo_ids.insert(embryo_id.as_str()) {
                return Err(format!("Solid-accretion request '{}' contains an empty or duplicate embryo ID.", request.id));
            }
            let satellite = satellites.iter().find(|record| record.id == *embryo_id
                && record.parent_id == request.parent_id)
                .ok_or_else(|| format!("Solid-accretion request '{}' references unknown embryo '{}' for parent '{}'.", request.id, embryo_id, request.parent_id))?;
            embryos.push(crate::circumplanetary_solid_accretion::SolidAccretionEmbryo {
                id: satellite.id.clone(), mass_kg: satellite.mass_kg,
                physical_radius_m: satellite.physical_radius_m,
                semi_major_axis_m: satellite.final_semi_major_axis_m,
            });
        }
        let dust_evolution = &dust_record.evolution;
        let solid_input = crate::circumplanetary_solid_accretion::CircumplanetarySolidAccretionInput {
            id: request.id.clone(), parent_id: request.parent_id.clone(),
            dust_bin_id: request.dust_bin_id.clone(),
            parent_mass_kg: gas_request.input.planet_mass_kg,
            minimum_mutual_hill_spacing_factor: Some(10.0),
            radial_edges_m: gas_record.evolution.radial_edges_m.clone(),
            azimuthal_cells: gas_record.evolution.azimuthal_cells,
            gas_surface_density_kg_m2: gas_record.evolution.gas_surface_density_kg_m2.clone(),
            temperature_k: dust_request.temperature_k.clone(),
            mean_molecular_weight: dust_request.mean_molecular_weight,
            dust_surface_density_kg_m2: dust_evolution.dust_surface_density_kg_m2.clone(),
            stokes_number: dust_request.stokes_number.clone(),
            dust_radial_velocity_m_s: dust_evolution.radial_drift_velocity_m_s.clone(),
            dust_azimuthal_velocity_m_s: dust_evolution.azimuthal_velocity_m_s.clone(),
            duration_seconds: request.duration_seconds,
            maximum_time_steps: request.maximum_time_steps,
            embryos,
        };
        let evolution = crate::circumplanetary_solid_accretion::accrete_circumplanetary_solids(&solid_input)?;
        let dust_output = circumplanetary_dust_2d.iter_mut()
            .find(|record| record.id == request.dust_bin_id
                && record.parent_id == request.parent_id
                && record.gas_disk_id == request.gas_disk_id)
            .ok_or_else(|| format!("Accreted dust bin '{}' disappeared before its mass update.", request.dust_bin_id))?;
        dust_output.evolution.dust_surface_density_kg_m2 =
            evolution.remaining_dust_surface_density_kg_m2.clone();
        dust_output.evolution.final_dust_mass_kg = evolution.remaining_dust_mass_kg;
        dust_output.evolution.accreted_by_satellites_kg += evolution.captured_solid_mass_kg;
        dust_output.evolution.mass_conservation_error_kg =
            dust_output.evolution.initial_dust_mass_kg
            - dust_output.evolution.final_dust_mass_kg
            - dust_output.evolution.accreted_by_satellites_kg;
        dust_output.evolution.status = if evolution.captured_solid_mass_kg > 0.0 {
            "evolved-with-solid-accretion".into()
        } else {
            "evolved-no-solid-capture".into()
        };
        for grown in &evolution.embryos {
            let satellite = satellites.iter_mut().find(|record| record.id == grown.id
                && record.parent_id == request.parent_id)
                .ok_or_else(|| format!("Accretion result references vanished embryo '{}'.", grown.id))?;
            satellite.mass_kg = grown.final_mass_kg;
            satellite.physical_radius_m = grown.final_physical_radius_m;
            solid_accreted_mass += grown.captured_solid_mass_kg;
        }
        circumplanetary_solid_accretion.push(CircumplanetarySolidAccretionRecord { evolution });
    }

    // Couple the actual lifecycle records to mutual N-body evolution only when the
    // caller supplies complete osculating elements and matching parent parameters.
    let mut satellite_collision_evolution = None;
    let satellite_dynamics = if let Some(request) = &input.satellite_dynamics {
        validate_dynamics_against_lifecycle(request, &satellites)?;
        if let Some(config) = &input.satellite_collision_resolution {
            satellite_collision_evolution = Some(crate::satellite_dynamics::integrate_satellite_system_with_collision_resolution(request, config)?);
            None
        } else {
            let result = integrate_satellite_system(request)?;
            for orbit in &result.final_orbital_elements {
                if let Some(record) = satellites.iter_mut().find(|record| record.id == orbit.id && record.parent_id == request.parent_id) {
                    if let Some(axis) = orbit.semi_major_axis_m { record.final_semi_major_axis_m = axis; }
                    record.eccentricity = orbit.eccentricity;
                }
            }
            Some(result)
        }
    } else {
        if input.satellite_collision_resolution.is_some() {
            return Err("satelliteCollisionResolution requires an explicit satelliteDynamics state with orbital phases.".into());
        }
        None
    };

    let total_satellite_mass = cpd_mass + dissipative_capture_mass + asteroid_capture_mass + encounter_capture_mass + ring_mass + solid_accreted_mass;
    let mass_ledger = SatelliteSystemMassLedger {
        circumplanetary_formed_satellite_mass_kg: cpd_mass,
        dissipative_capture_mass_kg: dissipative_capture_mass,
        asteroid_capture_mass_kg: asteroid_capture_mass,
        encounter_capture_mass_kg: encounter_capture_mass,
        ring_accreted_satellite_mass_kg: ring_mass,
        solid_accreted_satellite_mass_kg: solid_accreted_mass,
        total_satellite_mass_kg: total_satellite_mass,
        satellite_count: satellites.len(),
        mass_sources_require_independent_inputs: true,
    };
    let status = if satellites.is_empty() { "no-satellites" }
        else if tidal_evolutions.is_empty() { "formed-no-tidal-evolution" }
        else { "formed-and-tidally-evolved" };
    Ok(SatelliteSystemPipelineResult {
        status: status.into(), circumplanetary_formation: cpd,
        satellite_captures, asteroid_captures, encounter_captures, ring_evolutions, tidal_evolutions,
        circumplanetary_accretion, circumplanetary_disk_evolution,
        circumplanetary_hydrodynamics_2d, circumplanetary_dust_2d,
        circumplanetary_solid_accretion, satellites, mass_ledger,
        satellite_dynamics, satellite_collision_evolution,
        caveats: vec![
            "Optional satellite N-body evolution is coupled to the lifecycle only when explicit osculating elements exactly identify the current satellite records; it does not silently infer missing orbital angles or phases.".into(),
            "When satelliteCollisionResolution is supplied, detected moonlet contacts are resolved with a material-strength/gravity Q*_RD closure and fragment super-particles, then N-body integration continues; the pre-impact lifecycle mass ledger remains a formation-source ledger.".into(),
            "This is an orchestration boundary over reduced-order stage models, not a coupled hydrodynamic or N-body integration.".into(),
            "Circumplanetary formation, externally supplied capture events and ring reservoirs are independent source ledgers; callers must not provide the same physical material to more than one source.".into(),
            "The encounter-capture branch uses a default bulk density of 1500 kg/m^3 only to estimate a display/physical radius; provide a dedicated material-density model before treating that radius as a composition prediction.".into(),
            "Tidal evolution is applied only to known, near-circular satellites. Captured eccentric satellites require a separate circularization model before this stage.".into(),
            "The 2D CPD dust stage consumes the exact gas state from its named parent gas-disk run; the optional solid-accretion closure removes mass conservatively from that evolved dust field and adds it to explicitly named embryos.".into(),
            "Solid capture is orbit-averaged and uses gravitational focusing plus a bounded drag-settling estimate; it is not a resolved 3D particle-trajectory or embryo-wake calculation.".into(),
            "Circumplanetary accretion and disk depletion are reported as mass-accounting stages; their outputs are not silently fed back into the CPD radial profile.".into(),
        ],
    })
}

/// Validate the explicit N-body request against the authoritative lifecycle records.
/// Relative tolerances are deliberately strict; no missing moon or parent is synthesized.
fn validate_dynamics_against_lifecycle(
    request: &SatelliteSystemDynamicsInput,
    records: &[SatelliteLifecycleRecord],
) -> Result<(), String> {
    let selected: Vec<_> = records.iter().filter(|r| r.parent_id == request.parent_id).collect();
    if selected.len() != request.satellites.len() {
        return Err(format!("Satellite dynamics count mismatch for parent '{}': lifecycle has {}, request has {}.", request.parent_id, selected.len(), request.satellites.len()));
    }
    if selected.is_empty() {
        return Err("Satellite dynamics was requested for a parent with no lifecycle satellites.".into());
    }
    let close = |a: f64, b: f64| (a - b).abs() <= 1.0e-10 * a.abs().max(b.abs()).max(1.0);
    let mut seen = std::collections::HashSet::new();
    for orbit in &request.satellites {
        if !seen.insert(orbit.id.as_str()) {
            return Err(format!("Duplicate satellite '{}' in dynamics request.", orbit.id));
        }
        let record = selected.iter().find(|r| r.id == orbit.id)
            .ok_or_else(|| format!("Dynamics request satellite '{}' is not a child of parent '{}'.", orbit.id, request.parent_id))?;
        if !close(record.mass_kg, orbit.mass_kg)
            || !close(record.physical_radius_m, orbit.physical_radius_m)
            || !close(record.final_semi_major_axis_m, orbit.semi_major_axis_m)
            || !close(record.eccentricity, orbit.eccentricity) {
            return Err(format!("Dynamics initial state for satellite '{}' does not match the authoritative lifecycle mass, radius, final semi-major axis or eccentricity.", orbit.id));
        }
    }
    Ok(())
}

fn insert_captured(
    records: &mut Vec<SatelliteLifecycleRecord>,
    parent_id: &str,
    moon: &CapturedSatellite,
) -> Result<(), String> {
    insert_satellite(records, SatelliteLifecycleRecord {
        id: moon.id.clone(), parent_id: parent_id.into(), mass_kg: moon.mass_kg,
        physical_radius_m: moon.physical_radius_m,
        initial_semi_major_axis_m: moon.semi_major_axis_m,
        final_semi_major_axis_m: moon.semi_major_axis_m,
        eccentricity: moon.eccentricity, origin: moon.origin.clone(),
        tidal_evolution_index: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_input() -> SatelliteSystemPipelineInput {
        SatelliteSystemPipelineInput {
            circumplanetary_formation: None, satellite_captures: vec![], asteroid_captures: vec![],
            encounter_captures: vec![], ring_evolutions: vec![], tidal_evolutions: vec![],
            circumplanetary_accretion: vec![], circumplanetary_disk_evolution: vec![],
            circumplanetary_hydrodynamics_2d: vec![], circumplanetary_dust_2d: vec![],
            circumplanetary_solid_accretion: vec![], satellite_dynamics: None, satellite_collision_resolution: None,
        }
    }



    #[test]
    fn collision_resolution_requires_explicit_orbital_phases() {
        let mut input = empty_input();
        input.satellite_collision_resolution = Some(crate::satellite_dynamics::SatelliteCollisionResolutionConfig::default());
        assert!(run_satellite_system_pipeline(&input).unwrap_err().contains("explicit satelliteDynamics"));
    }

    #[test]
    fn solid_accretion_grows_named_embryo_and_closes_dust_mass_ledger() {
        let mut input = empty_input();
        let nr = 4usize;
        let np = 4usize;
        let n = nr * np;
        input.circumplanetary_hydrodynamics_2d.push(CircumplanetaryHydro2DRequest {
            parent_id: "jupiter".into(),
            input: CircumplanetaryHydro2DInput {
                id: "jupiter-gas".into(), planet_mass_kg: 1.898e27,
                planet_radius_m: 7.0e7,
                radial_edges_m: (0..=nr).map(|i| 1.5e8 + i as f64 * 1.0e7).collect(),
                azimuthal_cells: np, initial_gas_surface_density_kg_m2: vec![1000.0; n],
                temperature_k: vec![150.0; n], mean_molecular_weight: 2.34,
                alpha_viscosity: 0.0, duration_seconds: 10.0,
                photoevaporation_rate_kg_m2_s: None,
                planet_accretion_inner_boundary: Some(false), maximum_accreted_by_planet_mass_kg: None, maximum_time_steps: Some(100),
            },
        });
        input.circumplanetary_dust_2d.push(CircumplanetaryDust2DRequest {
            id: "jupiter-dust".into(), parent_id: "jupiter".into(), gas_disk_id: "jupiter-gas".into(),
            temperature_k: vec![150.0; n], mean_molecular_weight: 2.34,
            initial_dust_surface_density_kg_m2: vec![10.0; n], stokes_number: vec![0.1; n],
            turbulent_schmidt_number: 1.0, duration_seconds: 10.0, maximum_time_steps: Some(1000),
        });
        input.circumplanetary_solid_accretion.push(CircumplanetarySolidAccretionRequest {
            id: "jupiter-solid-growth".into(), parent_id: "jupiter".into(),
            gas_disk_id: "jupiter-gas".into(), dust_bin_id: "jupiter-dust".into(),
            embryo_ids: vec!["moon-seed".into()], duration_seconds: 1.0e7,
            maximum_time_steps: Some(1000),
        });
        let seeded = vec![SatelliteLifecycleRecord {
            id: "moon-seed".into(), parent_id: "jupiter".into(), mass_kg: 1.0e20,
            physical_radius_m: 1.0e6, initial_semi_major_axis_m: 1.65e8,
            final_semi_major_axis_m: 1.65e8, eccentricity: 0.0,
            origin: "circumplanetary-embryo".into(), tidal_evolution_index: None,
        }];
        let result = run_satellite_system_pipeline_with_seeded_satellites(&input, &seeded).unwrap();
        let accretion = &result.circumplanetary_solid_accretion[0].evolution;
        assert!(accretion.captured_solid_mass_kg > 0.0);
        assert!(accretion.remaining_dust_mass_kg > 0.0);
        assert!(accretion.mass_ledger_error_kg.abs() / accretion.initial_dust_mass_kg < 1.0e-9);
        assert!(result.satellites[0].mass_kg > 1.0e20);
        assert_eq!(result.mass_ledger.solid_accreted_satellite_mass_kg, accretion.captured_solid_mass_kg);
        assert!((result.mass_ledger.total_satellite_mass_kg - result.satellites[0].mass_kg).abs() < 1.0e-8 * result.satellites[0].mass_kg);
    }

    #[test]
    fn dust_bins_automatically_feed_all_existing_embryos_inside_the_cpd_grid() {
        let mut input = empty_input();
        let nr = 4usize;
        let np = 4usize;
        let n = nr * np;
        input.circumplanetary_hydrodynamics_2d.push(CircumplanetaryHydro2DRequest {
            parent_id: "jupiter".into(),
            input: CircumplanetaryHydro2DInput {
                id: "jupiter-gas".into(), planet_mass_kg: 1.898e27,
                planet_radius_m: 7.0e7,
                radial_edges_m: (0..=nr).map(|i| 1.5e8 + i as f64 * 1.0e7).collect(),
                azimuthal_cells: np, initial_gas_surface_density_kg_m2: vec![1000.0; n],
                temperature_k: vec![150.0; n], mean_molecular_weight: 2.34,
                alpha_viscosity: 0.0, duration_seconds: 10.0,
                photoevaporation_rate_kg_m2_s: None,
                planet_accretion_inner_boundary: Some(false),
                maximum_accreted_by_planet_mass_kg: None,
                maximum_time_steps: Some(100),
            },
        });
        input.circumplanetary_dust_2d.push(CircumplanetaryDust2DRequest {
            id: "jupiter-dust-auto".into(), parent_id: "jupiter".into(), gas_disk_id: "jupiter-gas".into(),
            temperature_k: vec![150.0; n], mean_molecular_weight: 2.34,
            initial_dust_surface_density_kg_m2: vec![10.0; n], stokes_number: vec![0.1; n],
            turbulent_schmidt_number: 1.0, duration_seconds: 10.0, maximum_time_steps: Some(1000),
        });
        let seeded = vec![SatelliteLifecycleRecord {
            id: "moon-auto".into(), parent_id: "jupiter".into(), mass_kg: 1.0e20,
            physical_radius_m: 1.0e6, initial_semi_major_axis_m: 1.65e8,
            final_semi_major_axis_m: 1.65e8, eccentricity: 0.0,
            origin: "circumplanetary-embryo".into(), tidal_evolution_index: None,
        }];
        let result = run_satellite_system_pipeline_with_seeded_satellites(&input, &seeded).unwrap();
        assert_eq!(result.circumplanetary_solid_accretion.len(), 1);
        let accretion = &result.circumplanetary_solid_accretion[0].evolution;
        assert_eq!(accretion.id, "jupiter-dust-auto-automatic-solid-accretion");
        assert!(accretion.captured_solid_mass_kg > 0.0);
        assert!(result.satellites[0].mass_kg > seeded[0].mass_kg);
        let dust = &result.circumplanetary_dust_2d[0].evolution;
        assert_eq!(dust.status, "evolved-with-solid-accretion");
        assert_eq!(dust.accreted_by_satellites_kg, accretion.captured_solid_mass_kg);
        assert_eq!(dust.dust_surface_density_kg_m2, accretion.remaining_dust_surface_density_kg_m2);
        assert!(dust.mass_conservation_error_kg.abs() / dust.initial_dust_mass_kg < 1.0e-9);
    }

    #[test]
    fn automatic_solid_accretion_does_not_create_moons_when_no_embryos_exist() {
        let mut input = empty_input();
        let nr = 4usize;
        let np = 4usize;
        let n = nr * np;
        input.circumplanetary_hydrodynamics_2d.push(CircumplanetaryHydro2DRequest {
            parent_id: "jupiter".into(),
            input: CircumplanetaryHydro2DInput {
                id: "jupiter-gas".into(), planet_mass_kg: 1.898e27,
                planet_radius_m: 7.0e7,
                radial_edges_m: (0..=nr).map(|i| 1.5e8 + i as f64 * 1.0e7).collect(),
                azimuthal_cells: np, initial_gas_surface_density_kg_m2: vec![1000.0; n],
                temperature_k: vec![150.0; n], mean_molecular_weight: 2.34,
                alpha_viscosity: 0.0, duration_seconds: 10.0,
                photoevaporation_rate_kg_m2_s: None,
                planet_accretion_inner_boundary: Some(false),
                maximum_accreted_by_planet_mass_kg: None,
                maximum_time_steps: Some(100),
            },
        });
        input.circumplanetary_dust_2d.push(CircumplanetaryDust2DRequest {
            id: "jupiter-dust-empty".into(), parent_id: "jupiter".into(), gas_disk_id: "jupiter-gas".into(),
            temperature_k: vec![150.0; n], mean_molecular_weight: 2.34,
            initial_dust_surface_density_kg_m2: vec![10.0; n], stokes_number: vec![0.1; n],
            turbulent_schmidt_number: 1.0, duration_seconds: 10.0, maximum_time_steps: Some(1000),
        });
        let result = run_satellite_system_pipeline(&input).unwrap();
        assert!(result.satellites.is_empty());
        assert_eq!(result.circumplanetary_solid_accretion[0].evolution.captured_solid_mass_kg, 0.0);
        let dust = &result.circumplanetary_dust_2d[0].evolution;
        let rounding_tolerance = 16.0 * f64::EPSILON * dust.initial_dust_mass_kg.abs().max(1.0);
        assert!((dust.final_dust_mass_kg - dust.initial_dust_mass_kg).abs() <= rounding_tolerance);
        assert_eq!(dust.accreted_by_satellites_kg, 0.0);
    }

    #[test]
    fn solid_accretion_rejects_reusing_the_same_dust_bin() {
        let mut input = empty_input();
        input.circumplanetary_solid_accretion = vec![
            CircumplanetarySolidAccretionRequest {
                id: "one".into(), parent_id: "p".into(), gas_disk_id: "g".into(),
                dust_bin_id: "d".into(), embryo_ids: vec![], duration_seconds: 1.0,
                maximum_time_steps: None,
            },
            CircumplanetarySolidAccretionRequest {
                id: "two".into(), parent_id: "p".into(), gas_disk_id: "g".into(),
                dust_bin_id: "d".into(), embryo_ids: vec![], duration_seconds: 1.0,
                maximum_time_steps: None,
            },
        ];
        assert!(run_satellite_system_pipeline(&input).unwrap_err().contains("consumed by more than one"));
    }

    #[test]
    fn two_dimensional_dust_consumes_the_exact_evolved_parent_gas_disk() {
        let mut input = empty_input(); let nr=4usize; let np=4usize; let n=nr*np;
        input.circumplanetary_hydrodynamics_2d.push(CircumplanetaryHydro2DRequest { parent_id:"jupiter".into(), input:CircumplanetaryHydro2DInput {
            id:"jupiter-cpd-gas".into(),planet_mass_kg:1.898e27,planet_radius_m:7.0e7,
            radial_edges_m:(0..=nr).map(|i|1.5e8+i as f64*1.0e7).collect(),azimuthal_cells:np,
            initial_gas_surface_density_kg_m2:vec![1000.0;n],temperature_k:vec![150.0;n],mean_molecular_weight:2.34,
            alpha_viscosity:0.0,duration_seconds:10.0,photoevaporation_rate_kg_m2_s:None,
            planet_accretion_inner_boundary:Some(false),maximum_accreted_by_planet_mass_kg:None,maximum_time_steps:Some(100),
        }});
        input.circumplanetary_dust_2d.push(CircumplanetaryDust2DRequest {
            id:"jupiter-pebbles-st01".into(),parent_id:"jupiter".into(),gas_disk_id:"jupiter-cpd-gas".into(),
            temperature_k:vec![150.0;n],mean_molecular_weight:2.34,initial_dust_surface_density_kg_m2:vec![10.0;n],
            stokes_number:vec![0.1;n],turbulent_schmidt_number:1.0,duration_seconds:10.0,maximum_time_steps:Some(1000),
        });
        let result=run_satellite_system_pipeline(&input).unwrap();assert_eq!(result.circumplanetary_hydrodynamics_2d.len(),1);
        assert_eq!(result.circumplanetary_dust_2d.len(),1);let dust=&result.circumplanetary_dust_2d[0];
        assert_eq!(dust.gas_disk_id,"jupiter-cpd-gas");assert_eq!(dust.parent_id,"jupiter");
        assert!(dust.evolution.final_dust_mass_kg>0.0);
        assert!(dust.evolution.mass_conservation_error_kg.abs()/dust.evolution.initial_dust_mass_kg<1.0e-8);
        assert_eq!(result.mass_ledger.total_satellite_mass_kg,0.0);
    }
    #[test]
    fn dust_pipeline_rejects_unknown_parent_gas_disk_reference() {
        let mut input=empty_input();input.circumplanetary_dust_2d.push(CircumplanetaryDust2DRequest {
            id:"dust".into(),parent_id:"jupiter".into(),gas_disk_id:"missing".into(),temperature_k:vec![],
            mean_molecular_weight:2.34,initial_dust_surface_density_kg_m2:vec![],stokes_number:vec![],
            turbulent_schmidt_number:1.0,duration_seconds:1.0,maximum_time_steps:None,
        });assert!(run_satellite_system_pipeline(&input).unwrap_err().contains("references missing gas disk"));
    }
    #[test]
    fn two_dimensional_cpd_hydrodynamics_runs_inside_parent_satellite_lifecycle() {
        let mut input = empty_input();
        let nr = 4usize;
        let np = 4usize;
        input.circumplanetary_hydrodynamics_2d.push(CircumplanetaryHydro2DRequest {
            parent_id: "jupiter".into(),
            input: CircumplanetaryHydro2DInput {
                id: "jupiter-cpd".into(), planet_mass_kg: 1.898e27,
                planet_radius_m: 7.0e7,
                radial_edges_m: (0..=nr).map(|i| 1.5e8 + i as f64 * 1.0e7).collect(),
                azimuthal_cells: np,
                initial_gas_surface_density_kg_m2: vec![100.0; nr * np],
                temperature_k: vec![150.0; nr * np], mean_molecular_weight: 2.34,
                alpha_viscosity: 0.0, duration_seconds: 100.0,
                photoevaporation_rate_kg_m2_s: None,
                planet_accretion_inner_boundary: Some(false),
                maximum_accreted_by_planet_mass_kg: None,
                maximum_time_steps: Some(100),
            },
        });
        let result = run_satellite_system_pipeline(&input).unwrap();
        assert_eq!(result.circumplanetary_hydrodynamics_2d.len(), 1);
        let disk = &result.circumplanetary_hydrodynamics_2d[0];
        assert_eq!(disk.parent_id, "jupiter");
        assert_eq!(disk.evolution.id, "jupiter-cpd");
        assert!(disk.evolution.final_gas_mass_kg > 0.0);
        // Gas evolution is reported separately until a solid-transport closure exists.
        assert_eq!(result.mass_ledger.total_satellite_mass_kg, 0.0);
    }

    #[test]
    fn duplicate_two_dimensional_cpd_parent_requests_are_rejected() {
        let mut input = empty_input();
        let request = CircumplanetaryHydro2DRequest {
            parent_id: "jupiter".into(),
            input: CircumplanetaryHydro2DInput {
                id: "cpd".into(), planet_mass_kg: 1.898e27, planet_radius_m: 7.0e7,
                radial_edges_m: vec![1.5e8, 1.6e8, 1.7e8, 1.8e8, 1.9e8],
                azimuthal_cells: 4, initial_gas_surface_density_kg_m2: vec![100.0; 16],
                temperature_k: vec![150.0; 16], mean_molecular_weight: 2.34,
                alpha_viscosity: 0.0, duration_seconds: 10.0,
                photoevaporation_rate_kg_m2_s: None,
                planet_accretion_inner_boundary: Some(false),
                maximum_accreted_by_planet_mass_kg: None,
                maximum_time_steps: Some(100),
            },
        };
        input.circumplanetary_hydrodynamics_2d = vec![request.clone(), request];
        assert!(run_satellite_system_pipeline(&input).unwrap_err().contains("More than one 2D CPD"));
    }

    #[test]
    fn empty_pipeline_returns_a_valid_zero_satellite_system() {
        let result = run_satellite_system_pipeline(&empty_input()).unwrap();
        assert_eq!(result.status, "no-satellites");
        assert_eq!(result.mass_ledger.satellite_count, 0);
        assert_eq!(result.mass_ledger.total_satellite_mass_kg, 0.0);
    }

    #[test]
    fn asteroid_capture_is_integrated_into_the_satellite_lifecycle() {
        let mut input = empty_input();
        input.asteroid_captures.push(AsteroidCaptureRequest {
            parent_id: "saturn".into(),
            input: AsteroidSatelliteCaptureInput {
                id: "asteroid-100km".into(), parent_mass_kg: 5.683e26,
                parent_radius_m: 5.823e7, parent_semi_major_axis_m: 1.43e12,
                stellar_mass_kg: 1.989e30, asteroid_diameter_m: 100_000.0,
                asteroid_bulk_density_kg_m3: 1500.0, incoming_pericenter_m: 1.5e8,
                hyperbolic_excess_speed_m_per_second: 100.0,
                dissipated_specific_energy_j_per_kg: 1.0e7,
            },
        });
        let result = run_satellite_system_pipeline(&input).unwrap();
        assert_eq!(result.asteroid_captures.len(), 1);
        assert!(result.asteroid_captures[0].asteroid_mass_kg > 0.0);
        assert!(result.asteroid_captures[0].capture.captured);
        assert_eq!(result.mass_ledger.asteroid_capture_mass_kg,
            result.asteroid_captures[0].asteroid_mass_kg);
        assert_eq!(result.mass_ledger.satellite_count, result.satellites.len());
        assert!(result.satellites.iter().any(|moon| moon.origin == "gravitational-capture"));
    }

    #[test]
    fn rejected_capture_is_retained_as_a_physical_outcome() {
        let mut input = empty_input();
        input.satellite_captures.push(SatelliteCaptureRequest {
            parent_id: "saturn".into(),
            input: SatelliteCaptureInput {
                id: "flyby".into(), parent_mass_kg: 5.683e26, parent_radius_m: 5.823e7,
                parent_semi_major_axis_m: 1.43e12, stellar_mass_kg: 1.989e30,
                satellite_bulk_density_kg_m3: 1500.0, incoming_mass_kg: 1e20,
                incoming_pericenter_m: 1.5e8, hyperbolic_excess_speed_m_per_second: 100.0,
                dissipated_energy_j: 0.0,
            },
        });
        let result = run_satellite_system_pipeline(&input).unwrap();
        assert_eq!(result.satellite_captures.len(), 1);
        assert!(!result.satellite_captures[0].captured);
        assert_eq!(result.mass_ledger.satellite_count, 0);
    }

    #[test]
    fn generated_satellite_state_is_seeded_and_is_authoritative_for_tides() {
        let mut input = empty_input();
        input.tidal_evolutions.push(SatelliteTidalEvolutionInput {
            id: "formed-moon".into(), parent_mass_kg: 5.683e26,
            parent_radius_m: 5.823e7, parent_semi_major_axis_m: 1.43e12,
            stellar_mass_kg: 1.989e30,
            parent_spin_angular_velocity_rad_per_second: 1.6e-4,
            parent_moment_of_inertia_factor: None,
            // Deliberately stale values: the generated moon state must win.
            satellite_mass_kg: 2.0e22, satellite_radius_m: 1.2e6,
            satellite_semi_major_axis_m: 3.0e8,
            satellite_bulk_density_kg_m3: 1500.0,
            love_number_k2: 0.39, tidal_quality_factor_q: 1e4,
            evolution_duration_seconds: 1e10, integration_steps: Some(64),
        });
        let seeded = vec![SatelliteLifecycleRecord {
            id: "formed-moon".into(), parent_id: "saturn".into(),
            mass_kg: 1.0e22, physical_radius_m: 1.0e6,
            initial_semi_major_axis_m: 2.0e8, final_semi_major_axis_m: 2.0e8,
            eccentricity: 0.0, origin: "circumplanetary-disk".into(),
            tidal_evolution_index: None,
        }];
        let result = run_satellite_system_pipeline_with_seeded_satellites(&input, &seeded).unwrap();
        assert_eq!(result.mass_ledger.circumplanetary_formed_satellite_mass_kg, 1.0e22);
        assert_eq!(result.mass_ledger.satellite_count, 1);
        assert_eq!(result.satellites[0].initial_semi_major_axis_m, 2.0e8);
        assert_eq!(result.tidal_evolutions[0].initial_semi_major_axis_m, 2.0e8);
        assert_eq!(result.tidal_evolutions[0].initial_orbital_angular_momentum_kg_m2_per_second,
            1.0e22 * (6.67430e-11 * 5.683e26 * 2.0e8_f64).sqrt());
        assert_eq!(result.satellites[0].tidal_evolution_index, Some(0));
    }

    #[test]
    fn lifecycle_runs_mutual_nbody_for_matching_explicit_satellite_states() {
        let mut input = empty_input();
        input.satellite_dynamics = Some(SatelliteSystemDynamicsInput {
            id: "saturn-system".into(), parent_id: "saturn".into(),
            parent_mass_kg: 1.0e26, parent_radius_m: 7.0e7,
            satellites: vec![
                crate::satellite_dynamics::SatelliteOrbitInitialCondition {
                    id: "moon-a".into(), mass_kg: 1.0e20, physical_radius_m: 1.0e6,
                    semi_major_axis_m: 2.0e8, eccentricity: 0.01,
                    inclination_rad: 0.02, longitude_ascending_node_rad: 0.3,
                    argument_periapsis_rad: 0.4, mean_anomaly_rad: 0.7,
                },
                crate::satellite_dynamics::SatelliteOrbitInitialCondition {
                    id: "moon-b".into(), mass_kg: 2.0e20, physical_radius_m: 1.2e6,
                    semi_major_axis_m: 3.2e8, eccentricity: 0.02,
                    inclination_rad: 0.04, longitude_ascending_node_rad: 1.2,
                    argument_periapsis_rad: 0.8, mean_anomaly_rad: 2.0,
                },
            ],
            duration_seconds: 10.0, maximum_time_step_seconds: 1.0,
            maximum_steps: Some(20),
        });
        let seeded = vec![
            SatelliteLifecycleRecord { id: "moon-a".into(), parent_id: "saturn".into(),
                mass_kg: 1.0e20, physical_radius_m: 1.0e6,
                initial_semi_major_axis_m: 2.0e8, final_semi_major_axis_m: 2.0e8,
                eccentricity: 0.01, origin: "test".into(), tidal_evolution_index: None },
            SatelliteLifecycleRecord { id: "moon-b".into(), parent_id: "saturn".into(),
                mass_kg: 2.0e20, physical_radius_m: 1.2e6,
                initial_semi_major_axis_m: 3.2e8, final_semi_major_axis_m: 3.2e8,
                eccentricity: 0.02, origin: "test".into(), tidal_evolution_index: None },
        ];
        let result = run_satellite_system_pipeline_with_seeded_satellites(&input, &seeded).unwrap();
        let dynamics = result.satellite_dynamics.unwrap();
        assert_eq!(dynamics.initial_satellite_count, 2);
        assert_eq!(dynamics.integration.bodies.len(), 3);
        assert_eq!(dynamics.integration.steps_completed, 10);
    }

    #[test]
    fn lifecycle_rejects_dynamics_state_that_does_not_match_satellite_record() {
        let mut input = empty_input();
        input.satellite_dynamics = Some(SatelliteSystemDynamicsInput {
            id: "saturn-system".into(), parent_id: "saturn".into(),
            parent_mass_kg: 1.0e26, parent_radius_m: 7.0e7,
            satellites: vec![crate::satellite_dynamics::SatelliteOrbitInitialCondition {
                id: "moon-a".into(), mass_kg: 9.0e20, physical_radius_m: 1.0e6,
                semi_major_axis_m: 2.0e8, eccentricity: 0.01,
                inclination_rad: 0.0, longitude_ascending_node_rad: 0.0,
                argument_periapsis_rad: 0.0, mean_anomaly_rad: 0.0,
            }], duration_seconds: 1.0, maximum_time_step_seconds: 1.0,
            maximum_steps: Some(2),
        });
        let seeded = vec![SatelliteLifecycleRecord { id: "moon-a".into(),
            parent_id: "saturn".into(), mass_kg: 1.0e20, physical_radius_m: 1.0e6,
            initial_semi_major_axis_m: 2.0e8, final_semi_major_axis_m: 2.0e8,
            eccentricity: 0.01, origin: "test".into(), tidal_evolution_index: None }];
        assert!(run_satellite_system_pipeline_with_seeded_satellites(&input, &seeded)
            .unwrap_err().contains("does not match the authoritative lifecycle"));
    }

    #[test]
    fn tidal_evolution_cannot_target_an_unknown_satellite() {
        let mut input = empty_input();
        input.tidal_evolutions.push(SatelliteTidalEvolutionInput {
            id: "missing-moon".into(), parent_mass_kg: 5.683e26, parent_radius_m: 5.823e7,
            parent_semi_major_axis_m: 1.43e12, stellar_mass_kg: 1.989e30,
            parent_spin_angular_velocity_rad_per_second: 1.6e-4,
            parent_moment_of_inertia_factor: None, satellite_mass_kg: 1e22,
            satellite_radius_m: 1e6, satellite_semi_major_axis_m: 2e8,
            satellite_bulk_density_kg_m3: 1500.0, love_number_k2: 0.39,
            tidal_quality_factor_q: 1e4, evolution_duration_seconds: 1e13,
            integration_steps: None,
        });
        assert!(run_satellite_system_pipeline(&input).unwrap_err().contains("unknown satellite ID"));
    }
}
