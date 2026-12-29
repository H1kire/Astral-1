//! Client-side PSFE core. Native builds support validation; the optional
//! `wasm` feature exposes a JSON boundary for browser Web Workers.

pub mod cluster;
pub mod molecular_cloud_complex;
pub mod molecular_cloud_hydrodynamics;
pub mod object_information;
pub mod stellar_population;
pub mod contracts;
pub mod pipeline;
pub mod small_bodies;
pub mod small_body_collision_rates;
pub mod small_body_population_evolution;
pub mod polar_hydrodynamics;
pub mod radial_disk_evolution;
pub mod dust_growth;
pub mod planetesimal_formation;
pub mod embryo_seeding;
pub mod solid_accretion;
pub mod gas_accretion;
pub mod orbital_migration;
pub mod n_body;
pub mod orbital_state;
pub mod migration_nbody;
pub mod rng;
pub mod impact;
pub mod collision;
pub mod collision_impact;
pub mod post_impact;
pub mod collision_lifecycle;
pub mod gas_reservoir_allocation;
pub mod pebble_accretion;
pub mod pebble_accretion_pipeline;
pub mod stellar_evolution;
pub mod stellar_tracks;
pub mod stellar_birth;
pub mod planetary_materials;
pub mod planetary_material_composition;
pub mod planetary_giant_envelope;
pub mod planetary_giant_eos;
pub mod planetary_surface_materials;
pub mod planetary_surface_phase_change;
pub mod planetary_surface_atmosphere_exchange;
pub mod planetary_volatile_cycle;
pub mod planetary_volatile_geology_coupling;
pub mod planetary_surface_atmosphere_thermal_coupling;
pub mod planetary_surface_water_cycle;
pub mod planetary_hydrology;
pub mod planetary_hydrology_geology;
pub mod planetary_geological_hydrology_pipeline;
pub mod planetary_crust;
pub mod planetary_interior;
pub mod planetary_interior_phases;
pub mod planetary_equation_of_state;
pub mod planetary_core;
pub mod planetary_structure;
pub mod planetary_generation_export;
pub mod planetary_giant_generation_pipeline;
pub mod planetary_generation_pipeline;
pub mod planetary_physics;
pub mod planetary_atmosphere;
pub mod planetary_atmosphere_calibration;
pub mod satellite_embryo_collisions;
pub mod planetary_cloud_microphysics;
pub mod planetary_atmosphere_column;
pub mod planetary_radiative_transfer;
pub mod planetary_line_by_line;
pub mod planetary_atmospheric_opacity;
pub mod planetary_convection;
pub mod planetary_radiative_convective_column;
pub mod planetary_thermal_coupling;
pub mod planetary_thermal_properties;
pub mod planetary_atmosphere_geology_coupling;
pub mod planet_classification;
pub mod planetary_postprocessing;
pub mod satellite_formation;
pub mod satellite_interactions;
pub mod satellite_dynamics;
pub mod stability;
pub mod satellite_tides;
pub mod circumplanetary_formation;
pub mod circumplanetary_hydrodynamics;
pub mod circumplanetary_hydrodynamics_2d;
pub mod circumplanetary_dust_2d;
pub mod circumplanetary_solid_accretion;
pub mod circumplanetary_small_bodies;
pub mod satellite_system_pipeline;

#[cfg(feature = "wasm")]
mod wasm_api {
    use wasm_bindgen::prelude::*;

    /// Return the precomputed information catalog for one generated stellar system.
    #[wasm_bindgen]
    pub fn get_system_object_information_json(system_json: &str) -> Result<String, JsValue> {
        let system: crate::stellar_population::PopulationSystemRecord = serde_json::from_str(system_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid stellar-system record: {error}")))?;
        let information = system.object_information.clone().unwrap_or_else(|| {
            crate::object_information::build_system_object_information(&system)
        });
        serde_json::to_string(&information)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize object information: {error}")))
    }

    /// Resolve one celestial object by ID from a generated system without rerunning formation.
    #[wasm_bindgen]
    pub fn get_celestial_object_information_json(system_json: &str, object_id: &str) -> Result<String, JsValue> {
        let system: crate::stellar_population::PopulationSystemRecord = serde_json::from_str(system_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid stellar-system record: {error}")))?;
        let information = system.object_information.as_ref().cloned().unwrap_or_else(|| {
            crate::object_information::build_system_object_information(&system)
        });
        let object = information.get(object_id)
            .ok_or_else(|| JsValue::from_str(&format!("Object '{object_id}' was not found in this system.")))?;
        serde_json::to_string(object)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize celestial object information: {error}")))
    }

    /// Return the cluster-level information prepared during population generation.
    #[wasm_bindgen]
    pub fn get_cluster_object_information_json(batch_json: &str) -> Result<String, JsValue> {
        let batch: crate::stellar_population::PopulationBatchResult = serde_json::from_str(batch_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid population batch: {error}")))?;
        let information = batch.cluster_information
            .ok_or_else(|| JsValue::from_str("Cluster information was not prepared for this batch."))?;
        serde_json::to_string(&information)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize cluster information: {error}")))
    }

    /// Generate a batch of complete star systems in a dedicated browser worker.
    #[wasm_bindgen]
    pub fn generate_stellar_population_systems_json(request_json: &str) -> Result<String, JsValue> {
        let request: crate::stellar_population::PopulationBatchConfig =
            serde_json::from_str(request_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid stellar-population request: {error}")))?;
        let result = crate::stellar_population::generate_stellar_population_systems(&request)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize stellar-population batch: {error}")))
    }

    /// Validate the versioned full-pipeline request contract without running physics.
    #[wasm_bindgen]
    pub fn validate_formation_request_json(request_json: &str) -> Result<String, JsValue> {
        let request: crate::contracts::FormationRequest = serde_json::from_str(request_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid formation request: {error}")))?;
        request.validate().map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&serde_json::json!({
            "valid": true,
            "schemaVersion": crate::contracts::PSFE_SCHEMA_VERSION,
            "seed": request.seed,
            "modelVersion": request.model_version
        }))
        .map_err(|error| JsValue::from_str(&format!("Could not serialize validation result: {error}")))
    }

    /// Run the integrated Rust PSFE formation pipeline.
    /// A finalized stellar system is returned whenever stellar evolution completes;
    /// zero surviving planets and zero satellites are valid physical outcomes.
    #[wasm_bindgen]
    pub fn run_formation_pipeline_json(request_json: &str) -> Result<String, JsValue> {
        let request: crate::contracts::FormationRequest = serde_json::from_str(request_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid formation request: {error}")))?;
        let result = crate::pipeline::run_formation_pipeline(&request)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize formation result: {error}")))
    }


    /// Integrate an isolated Newtonian point-mass system using leapfrog.
    #[wasm_bindgen]
    pub fn integrate_n_body_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::n_body::NBodyInput = serde_json::from_str(input_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid N-body input: {error}")))?;
        let result = crate::n_body::integrate_n_body(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize N-body result: {error}")))
    }

    /// Convert explicit Keplerian orbital elements into barycentric Cartesian N-body state.
    #[wasm_bindgen]
    pub fn build_n_body_initial_state_json(input_json: &str) -> Result<String, JsValue> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Request {
            star_id: String,
            stellar_mass_kg: f64,
            planets: Vec<crate::orbital_state::OrbitalElementsInput>,
        }
        let input: Request = serde_json::from_str(input_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid orbital-state input: {error}")))?;
        let result = crate::orbital_state::build_barycentric_initial_state(
            &input.star_id,
            input.stellar_mass_kg,
            &input.planets,
        ).map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize N-body initial state: {error}")))
    }

    /// Convert explicit Keplerian elements and immediately integrate the resulting N-body system.
    /// This is a one-way hand-off API; it does not imply migration/N-body feedback coupling.
    #[wasm_bindgen]
    pub fn integrate_orbital_elements_json(input_json: &str) -> Result<String, JsValue> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Request {
            star_id: String,
            stellar_mass_kg: f64,
            planets: Vec<crate::orbital_state::OrbitalElementsInput>,
            time_step_seconds: f64,
            steps: u64,
        }
        let input: Request = serde_json::from_str(input_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid orbital integration input: {error}")))?;
        let initial_state = crate::orbital_state::build_barycentric_initial_state(
            &input.star_id,
            input.stellar_mass_kg,
            &input.planets,
        ).map_err(|error| JsValue::from_str(&error))?;
        if !input.time_step_seconds.is_finite() || input.time_step_seconds <= 0.0 || input.steps == 0 {
            return Err(JsValue::from_str("N-body timestep must be finite and positive and steps must be non-zero."));
        }
        let n_body_input = crate::n_body::NBodyInput {
            bodies: initial_state.bodies.clone(),
            time_step_seconds: input.time_step_seconds,
            steps: input.steps,
        };
        let integration = crate::n_body::integrate_n_body(&n_body_input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&serde_json::json!({
            "initialState": initial_state,
            "integration": integration,
            "couplingStatus": "one-way-keplerian-initialization-then-n-body",
            "caveats": [
                "Orbital elements and phases are supplied explicitly by the caller.",
                "This API does not yet consume an orbital-migration snapshot or feed N-body changes back into migration."
            ]
        }))
        .map_err(|error| JsValue::from_str(&format!("Could not serialize orbital integration result: {error}")))
    }

    /// Integrate N-body gravity with physical-radius collision detection enabled.
    /// The integration halts at first contact and returns an explicit event; no
    /// merger/fragmentation or giant-impact material closure is inferred.
    #[wasm_bindgen]
    pub fn integrate_n_body_with_collisions_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::n_body::CollisionAwareNBodyInput = serde_json::from_str(input_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid collision-aware N-body input: {error}")))?;
        let result = crate::n_body::integrate_n_body_with_collision_detection(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize collision-aware N-body result: {error}")))
    }

    /// Detect swept-sphere collision candidates for one resolved N-body drift segment.
    #[wasm_bindgen]
    pub fn detect_swept_collision_candidates_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::collision::SweptCollisionInput = serde_json::from_str(input_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid collision-detection input: {error}")))?;
        let result = crate::collision::detect_swept_collision_candidates(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize collision candidates: {error}")))
    }

    /// Run the complete explicit collision-to-post-impact lifecycle with conservative ledgers.
    #[wasm_bindgen]
    pub fn run_collision_lifecycle_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::collision_lifecycle::CollisionLifecycleInput = serde_json::from_str(input_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid collision lifecycle input: {e}")))?;
        let result = crate::collision_lifecycle::run_collision_lifecycle(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize collision lifecycle result: {e}")))
    }

    /// Run the reduced-order giant-impact and impact-debris satellite model.
    #[wasm_bindgen]
    pub fn simulate_giant_impact_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::impact::GiantImpactInput = serde_json::from_str(input_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid giant-impact input: {error}")))?;
        let result = crate::impact::simulate_giant_impact_and_satellite(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize giant-impact result: {error}")))
    }

    /// Apply an explicit reduced-order impact closure to a detected collision event.
    /// The caller supplies the target identity and all material/orbital closure inputs.
    #[wasm_bindgen]
    pub fn resolve_collision_impact_closure_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::collision_impact::CollisionImpactClosureInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid collision-impact closure input: {error}")))?;
        let result = crate::collision_impact::resolve_collision_with_impact_closure(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize collision-impact closure result: {error}")))
    }

    /// Build a deterministic post-impact N-body state from an explicit impact closure.
    /// Unresolved debris remains in a separate mass/momentum/energy ledger.
    #[wasm_bindgen]
    pub fn transition_to_post_impact_state_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::post_impact::PostImpactTransitionInput = serde_json::from_str(input_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid post-impact transition input: {error}")))?;
        let result = crate::post_impact::transition_to_post_impact_state(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize post-impact state: {error}")))
    }

    /// Continue a fully resolved post-impact state with isolated Newtonian N-body gravity.
    /// Rejects any remaining unresolved debris instead of silently dropping its mass.
    #[wasm_bindgen]
    pub fn continue_post_impact_nbody_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::post_impact::PostImpactContinuationInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid post-impact continuation input: {error}")))?;
        let result = crate::post_impact::continue_post_impact_nbody(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize post-impact continuation result: {error}")))
    }

    /// Search physically sampled cloud initial conditions for a requested derived stellar temperature.
    #[wasm_bindgen]
    pub fn form_star_for_temperature_target_json(request_json: &str) -> Result<String, JsValue> {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Request {
            seed: String,
            label: String,
            effective_temperature_k: f64,
            tolerance_k: f64,
            maximum_candidates: u32,
        }
        let request: Request = serde_json::from_str(request_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid stellar-temperature target: {error}")))?;
        let target = crate::stellar_birth::StellarTemperatureTarget {
            label: request.label,
            effective_temperature_k: request.effective_temperature_k,
            tolerance_k: request.tolerance_k,
            maximum_candidates: request.maximum_candidates,
        };
        let result = crate::stellar_birth::form_star_for_temperature_target(&request.seed, &target)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize targeted star result: {error}")))
    }

    /// Form one star from a deterministic molecular-cloud core seed.
    #[wasm_bindgen]
    pub fn form_star_from_cloud_json(seed: &str) -> Result<String, JsValue> {
        let star = crate::stellar_birth::form_star_from_cloud(seed)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&star)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize formed star: {error}")))
    }

    /// Generate deterministic stellar-cluster initial conditions from JSON.
    /// This function runs inside the caller's WebAssembly instance; it makes
    /// no network requests and has no server dependency.
    #[wasm_bindgen]
    pub fn generate_cluster_json(config_json: &str) -> Result<String, JsValue> {
        let config: crate::cluster::ClusterConfig = serde_json::from_str(config_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid cluster config: {error}")))?;
        let cluster = crate::cluster::generate_cluster(&config)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&cluster)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize cluster: {error}")))
    }

    /// Resolve one explicitly parameterized small-body collision into a remnant and fragment spectrum.
    #[wasm_bindgen]
    pub fn resolve_small_body_impact_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::small_bodies::SmallBodyImpactInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid small-body impact input: {error}")))?;
        let result = crate::small_bodies::resolve_small_body_impact(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize small-body impact result: {error}")))
    }

    /// Estimate statistical collision rates between explicitly supplied small-body size bins.
    #[wasm_bindgen]
    pub fn estimate_small_body_collision_rates_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::small_body_collision_rates::SmallBodyCollisionRateInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid small-body collision-rate input: {error}")))?;
        let result = crate::small_body_collision_rates::estimate_small_body_collision_rates(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize small-body collision-rate result: {error}")))
    }

    /// Evolve statistical small-body populations through collisions with a conserved mass ledger.
    #[wasm_bindgen]
    pub fn evolve_small_body_population_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::small_body_population_evolution::SmallBodyPopulationEvolutionInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid population-evolution input: {error}")))?;
        let result = crate::small_body_population_evolution::evolve_small_body_population(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize population-evolution result: {error}")))
    }

    /// Build mass-conserving statistical asteroid/comet reservoirs from JSON.
    #[wasm_bindgen]
    pub fn build_small_body_reservoirs_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::small_bodies::ReservoirInput = serde_json::from_str(input_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid small-body input: {error}")))?;
        let result = crate::small_bodies::build_reservoirs(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize small-body reservoirs: {error}")))
    }

    /// Run the radial viscous gas/dust disk evolution solver inside a WebAssembly worker.
    #[wasm_bindgen]
    pub fn run_radial_disk_evolution_json(input_json: &str, duration_seconds: f64) -> Result<String, JsValue> {
        let input: crate::radial_disk_evolution::RadialDiskEvolutionInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid radial disk input: {error}")))?;
        let mut solver = crate::radial_disk_evolution::RadialDiskEvolution::new(input)
            .map_err(|error| JsValue::from_str(&error))?;
        solver.advance(duration_seconds).map_err(|error| JsValue::from_str(&error))?;
        let snapshot = solver.snapshot();
        serde_json::to_string(&snapshot)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize radial disk snapshot: {error}")))
    }

    /// Run the two-dimensional polar gas/dust solver inside a WebAssembly worker.
    #[wasm_bindgen]
    pub fn run_polar_hydrodynamics_json(
        config_json: &str,
        initial_json: &str,
        duration_seconds: f64,
    ) -> Result<String, JsValue> {
        let config: crate::polar_hydrodynamics::PolarHydroConfig =
            serde_json::from_str(config_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid hydro config: {error}")))?;
        let initial: crate::polar_hydrodynamics::PolarHydroInitial =
            serde_json::from_str(initial_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid hydro initial state: {error}")))?;
        let mut solver = crate::polar_hydrodynamics::PolarProtoplanetaryHydro::new(config, initial)
            .map_err(|error| JsValue::from_str(&error))?;
        solver.advance(duration_seconds).map_err(|error| JsValue::from_str(&error))?;
        let snapshot = solver.snapshot().map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&snapshot)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize hydro snapshot: {error}")))
    }
    /// Conservatively allocate a finite gas reservoir among overlapping embryo feeding zones.
    #[wasm_bindgen]
    pub fn allocate_nebular_gas_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::gas_reservoir_allocation::GasReservoirAllocationInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid gas-allocation input: {error}")))?;
        let result = crate::gas_reservoir_allocation::allocate_nebular_gas(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize gas allocation: {error}")))
    }

    /// Build simultaneous finite-annulus pebble demands for all supplied embryos.
    #[wasm_bindgen]
    pub fn create_pebble_accretion_requests_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::pebble_accretion::PebbleAccretionRequestInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid pebble-accretion input: {error}")))?;
        let result = crate::pebble_accretion::create_pebble_accretion_requests(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize pebble-accretion plan: {error}")))
    }

    /// Evolve a star to a requested endpoint epoch using the TS-compatible prescription.
    #[wasm_bindgen]
    pub fn evolve_star_to_endpoint_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::stellar_evolution::StellarEvolutionInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid stellar-evolution input: {error}")))?;
        let result = crate::stellar_evolution::evolve_star_to_endpoint(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize stellar-evolution snapshot: {error}")))
    }
    
    /// Evolve a star along its extended semi-analytic track.
    #[wasm_bindgen]
    pub fn evolve_stellar_track_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::stellar_tracks::StellarTrackInput = serde_json::from_str(input_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid stellar-track input: {error}")))?;
        let result = crate::stellar_tracks::evolve_stellar_track(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize stellar-track snapshot: {error}")))
    }


    #[wasm_bindgen]
    pub fn create_body_material_inventory_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_physics::BodyMaterialInventoryInput = serde_json::from_str(input_json).map_err(|e| JsValue::from_str(&format!("Invalid material inventory input: {e}")))?;
        let result = crate::planetary_physics::create_body_material_inventory(&input).map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize material inventory: {e}")))
    }
    #[wasm_bindgen]
    pub fn build_celestial_body_structure_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_physics::CelestialBodyStructureInput = serde_json::from_str(input_json).map_err(|e| JsValue::from_str(&format!("Invalid body-structure input: {e}")))?;
        let result = crate::planetary_physics::build_celestial_body_structure(&input).map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize body structure: {e}")))
    }
    #[wasm_bindgen]
    pub fn model_planetary_interior_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_physics::InteriorModelInput = serde_json::from_str(input_json).map_err(|e| JsValue::from_str(&format!("Invalid interior-model input: {e}")))?;
        let result = crate::planetary_physics::model_planetary_interior(&input).map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize interior model: {e}")))
    }
    #[wasm_bindgen]
    pub fn evolve_planetary_thermal_state_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_physics::PlanetaryThermalEvolutionInput = serde_json::from_str(input_json).map_err(|e| JsValue::from_str(&format!("Invalid thermal-evolution input: {e}")))?;
        let result = crate::planetary_physics::evolve_planetary_thermal_state(&input).map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize thermal evolution: {e}")))
    }

    #[wasm_bindgen]
    pub fn evolve_planetary_atmosphere_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_atmosphere::AtmosphereEvolutionInput = serde_json::from_str(input_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid atmosphere input: {e}")))?;
        let result = crate::planetary_atmosphere::evolve_planetary_atmosphere(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize atmosphere snapshot: {e}")))
    }

    /// Evaluate local atmospheric saturation, condensate mass and phase in each supplied layer.
    #[wasm_bindgen]
    pub fn evaluate_atmospheric_condensation_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_atmosphere::AtmosphericCondensationInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid atmospheric-condensation input: {e}")))?;
        let result = crate::planetary_atmosphere::evaluate_atmospheric_condensation(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize atmospheric-condensation result: {e}")))
    }

    /// Build a hydrostatic atmosphere profile with cloud condensate fractions derived from equilibrium layer inventories.
    #[wasm_bindgen]
    pub fn build_atmospheric_cloud_profile_coupling_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_atmosphere::AtmosphericCloudProfileCouplingInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid atmospheric cloud-profile coupling input: {e}")))?;
        let result = crate::planetary_atmosphere::build_atmospheric_cloud_profile_coupling(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize atmospheric cloud-profile coupling result: {e}")))
    }

    /// Advance one atmospheric layer through cloud phase adjustment and sedimentation.
    #[wasm_bindgen]
    pub fn evolve_cloud_microphysics_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_cloud_microphysics::CloudMicrophysicsInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid cloud-microphysics input: {e}")))?;
        let result = crate::planetary_cloud_microphysics::evolve_cloud_microphysics(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize cloud-microphysics result: {e}")))
    }

    /// Evolve a coupled vertical atmospheric column with precipitation transfer and latent heat feedback.
    #[wasm_bindgen]
    pub fn evolve_atmospheric_column_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_atmosphere_column::AtmosphericColumnInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid atmospheric-column input: {e}")))?;
        let result = crate::planetary_atmosphere_column::evolve_atmospheric_column(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize atmospheric-column result: {e}")))
    }

    /// Advance a grey atmospheric column through shortwave and longwave radiative transfer.
    #[wasm_bindgen]
    pub fn evolve_atmospheric_radiative_transfer_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_radiative_transfer::AtmosphericRadiativeTransferInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid radiative-transfer input: {e}")))?;
        let result = crate::planetary_radiative_transfer::evolve_atmospheric_radiative_transfer(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize radiative-transfer result: {e}")))
    }

    /// Derive grey shortwave/longwave optical depths from atmospheric composition.
    #[wasm_bindgen]
    pub fn derive_atmospheric_composition_opacity_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_atmospheric_opacity::CompositionOpacityInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid atmospheric-opacity input: {e}")))?;
        let result = crate::planetary_atmospheric_opacity::derive_atmospheric_composition_opacity(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize atmospheric-opacity result: {e}")))
    }

    /// Apply enthalpy-conserving dry convective adjustment to an atmospheric column.
    #[wasm_bindgen]
    pub fn adjust_atmospheric_convection_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_convection::ConvectiveAdjustmentInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid convective-adjustment input: {e}")))?;
        let result = crate::planetary_convection::adjust_atmospheric_convection(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize convective-adjustment result: {e}")))
    }

    /// Advance an atmospheric column through a radiative step followed by dry convective adjustment.
    #[wasm_bindgen]
    pub fn evolve_radiative_convective_column_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_radiative_convective_column::RadiativeConvectiveColumnInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid radiative-convective column input: {e}")))?;
        let result = crate::planetary_radiative_convective_column::evolve_radiative_convective_column(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize radiative-convective column result: {e}")))
    }

    /// Couple atmospheric radiative-convective evolution to surface, crust and mantle heat flow.
    #[wasm_bindgen]
    pub fn evolve_planetary_atmosphere_geology_coupling_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_atmosphere_geology_coupling::PlanetaryAtmosphereGeologyCouplingInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid atmosphere-geology coupling input: {e}")))?;
        let result = crate::planetary_atmosphere_geology_coupling::evolve_planetary_atmosphere_geology_coupling(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize atmosphere-geology coupling result: {e}")))
    }

    /// Evolve a conservative surface-crust-upper-mantle thermal column.
    #[wasm_bindgen]
    pub fn evolve_planetary_thermal_coupling_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_thermal_coupling::PlanetaryThermalCouplingInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid planetary thermal-coupling input: {e}")))?;
        let result = crate::planetary_thermal_coupling::evolve_planetary_thermal_coupling(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize planetary thermal-coupling result: {e}")))
    }

    /// Advance a conservative thermal column with explicit surface phase-change state.
    #[wasm_bindgen]
    pub fn evolve_planetary_thermal_phase_step_json(input_json: &str) -> Result<String, JsValue> {
        let request: crate::planetary_thermal_properties::PlanetaryThermalPhaseStepInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid phase-aware thermal-step input: {e}")))?;
        let result = crate::planetary_thermal_properties::evolve_planetary_thermal_coupling_with_surface_phase_change(
            &request.thermal_input,
            &request.rock_layers,
            &request.surface_layers,
            &request.phase_layers,
        ).map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize phase-aware thermal step: {e}")))
    }

    /// Exchange explicitly identified surface H2O with atmospheric water vapour.
    #[wasm_bindgen]
    pub fn exchange_surface_atmosphere_water_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_surface_atmosphere_exchange::SurfaceAtmosphereWaterExchangeInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid surface-atmosphere water-exchange input: {e}")))?;
        let result = crate::planetary_surface_atmosphere_exchange::exchange_surface_water_with_atmosphere(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize surface-atmosphere water-exchange result: {e}")))
    }

    /// Couple surface H2O exchange and its latent energy to a conservative thermal step.
    #[wasm_bindgen]
    pub fn evolve_surface_atmosphere_water_thermal_coupling_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_surface_atmosphere_thermal_coupling::SurfaceAtmosphereWaterThermalCouplingInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid surface-atmosphere thermal-coupling input: {e}")))?;
        let result = crate::planetary_surface_atmosphere_thermal_coupling::evolve_surface_atmosphere_water_thermal_coupling(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize surface-atmosphere thermal-coupling result: {e}")))
    }

    /// Evolve surface ice, liquid water and atmospheric H2O vapour with a closed mass budget.
    #[wasm_bindgen]
    pub fn evolve_planetary_surface_water_cycle_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_surface_water_cycle::PlanetarySurfaceWaterCycleInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid planetary surface-water-cycle input: {e}")))?;
        let result = crate::planetary_surface_water_cycle::evolve_planetary_surface_water_cycle(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize planetary surface-water-cycle result: {e}")))
    }

    /// Route liquid surface water through soil, groundwater and accumulated runoff.
    #[wasm_bindgen]
    pub fn evolve_planetary_hydrology_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_hydrology::PlanetaryHydrologyInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid planetary hydrology input: {e}")))?;
        let result = crate::planetary_hydrology::evolve_planetary_hydrology(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize planetary hydrology result: {e}")))
    }

    /// Derive regional pore capacity and vertical hydraulic conductivity from assembled geology.
    #[wasm_bindgen]
    pub fn derive_regional_hydrology_parameters_json(input_json: &str) -> Result<String, JsValue> {
        let request: crate::planetary_hydrology_geology::RegionalHydrologyDerivationRequest =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid regional hydrology derivation request: {e}")))?;
        let result = crate::planetary_hydrology_geology::derive_regional_hydrology_parameters(
            &request.structure, &request.parameters,
        ).map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize regional hydrology parameters: {e}")))
    }

    /// Derive regional soil capacity/conductivity and evolve one conservative hydrology step.
    #[wasm_bindgen]
    pub fn evolve_geological_hydrology_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_geological_hydrology_pipeline::GeologicalHydrologyStepInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid geological hydrology pipeline input: {e}")))?;
        let result = crate::planetary_geological_hydrology_pipeline::evolve_geological_hydrology(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize geological hydrology pipeline result: {e}")))
    }

    /// Exchange an explicitly identified volatile species between a surface frost reservoir and atmosphere.
    #[wasm_bindgen]
    pub fn exchange_planetary_volatile_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_volatile_cycle::PlanetaryVolatileExchangeInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid planetary volatile-exchange input: {e}")))?;
        let result = crate::planetary_volatile_cycle::exchange_planetary_volatile(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize planetary volatile-exchange result: {e}")))
    }

    /// Exchange multiple volatile species simultaneously against one shared atmospheric column.
    #[wasm_bindgen]
    pub fn exchange_planetary_volatile_batch_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_volatile_cycle::PlanetaryVolatileBatchInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid planetary volatile-batch input: {e}")))?;
        let result = crate::planetary_volatile_cycle::exchange_planetary_volatile_batch(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize planetary volatile-batch result: {e}")))
    }

    /// Couple mantle, crust, surface and atmospheric reservoirs for one volatile species.
    #[wasm_bindgen]
    pub fn evolve_planetary_volatile_geology_coupling_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_volatile_geology_coupling::PlanetaryVolatileGeologyCouplingInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid planetary volatile-geology input: {e}")))?;
        let result = crate::planetary_volatile_geology_coupling::evolve_planetary_volatile_geology_coupling(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize planetary volatile-geology result: {e}")))
    }

    /// Move multiple volatile species through mantle, crust, surface and atmosphere in one conservative generation step.
    #[wasm_bindgen]
    pub fn evolve_planetary_volatile_geology_batch_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_volatile_geology_coupling::PlanetaryVolatileGeologyBatchInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid planetary volatile-geology batch input: {e}")))?;
        let result = crate::planetary_volatile_geology_coupling::evolve_planetary_volatile_geology_batch(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize planetary volatile-geology batch result: {e}")))
    }

    /// Run the complete static planetary generation pipeline and return its game-ready passport.
    #[wasm_bindgen]
    pub fn run_planetary_generation_pipeline_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_generation_pipeline::PlanetaryGenerationPipelineInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid planetary-generation pipeline input: {e}")))?;
        let result = crate::planetary_generation_pipeline::run_planetary_generation_pipeline(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize planetary-generation pipeline result: {e}")))
    }

    /// Generate and export a gas/ice giant's unified hydrostatic interior and H/He envelope.
    #[wasm_bindgen]
    pub fn run_planetary_giant_generation_pipeline_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_giant_generation_pipeline::GiantPlanetGenerationPipelineInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid giant-planet generation input: {e}")))?;
        let result = crate::planetary_giant_generation_pipeline::run_giant_planet_generation_pipeline(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize giant-planet generation result: {e}")))
    }

    /// Package final geology, atmosphere and representative thermal state for static game export.
    #[wasm_bindgen]
    pub fn build_planetary_generation_export_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_generation_export::PlanetaryGenerationExportInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid planetary generation-export input: {e}")))?;
        let result = crate::planetary_generation_export::build_planetary_generation_export(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize planetary generation export: {e}")))
    }

    /// Derive a regional surface-crust-upper-mantle thermal column from an assembled planetary structure.
    #[wasm_bindgen]
    pub fn build_planetary_thermal_column_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_thermal_properties::PlanetaryThermalColumnBuildInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid thermal-column build input: {e}")))?;
        let result = crate::planetary_thermal_properties::build_planetary_thermal_column_from_structure(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize derived thermal column: {e}")))
    }

    #[wasm_bindgen]
    pub fn classify_planet_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planet_classification::PlanetClassificationInput = serde_json::from_str(input_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid classification input: {e}")))?;
        let result = crate::planet_classification::classify_planet(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize classification: {e}")))
    }

    /// Run the integrated TypeScript-compatible Stage 10C planetary post-processing pipeline.

    /// Conservatively allocate incoming circumstellar material to a circumplanetary disk.
    #[wasm_bindgen]
    pub fn accrete_circumplanetary_disk_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::satellite_formation::CircumplanetaryAccretionInput = serde_json::from_str(input_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid circumplanetary accretion input: {e}")))?;
        let result = crate::satellite_formation::accrete_circumplanetary_disk(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize circumplanetary accretion result: {e}")))
    }

    /// Evolve a circumplanetary disk with conservative accretion, stripping and transfer ledgers.
    #[wasm_bindgen]
    pub fn evolve_circumplanetary_disk_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::satellite_formation::CircumplanetaryDiskEvolutionInput = serde_json::from_str(input_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid circumplanetary disk evolution input: {e}")))?;
        let result = crate::satellite_formation::evolve_circumplanetary_disk(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize circumplanetary disk evolution result: {e}")))
    }

    /// Form a deterministic, mass-conserving satellite system from a 1D CPD solid profile.
    #[wasm_bindgen]
    pub fn form_satellites_from_circumplanetary_disk_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::satellite_formation::SatelliteDiskInput = serde_json::from_str(input_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid satellite formation input: {e}")))?;
        let result = crate::satellite_formation::form_satellites_from_circumplanetary_disk(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize satellite formation result: {e}")))
    }

    #[wasm_bindgen]
    pub fn post_process_planetary_system_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::planetary_postprocessing::PlanetaryPostProcessingInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid planetary post-processing input: {error}")))?;
        let result = crate::planetary_postprocessing::post_process_planetary_system(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize planetary post-processing snapshot: {error}")))
    }


    /// Evaluate a 10–100 km asteroid capture using its derived physical mass and explicit energy-loss channel.
    #[wasm_bindgen]
    pub fn capture_asteroid_as_satellite_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::satellite_interactions::AsteroidSatelliteCaptureInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid asteroid satellite-capture input: {e}")))?;
        let result = crate::satellite_interactions::capture_asteroid_as_satellite(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize asteroid capture result: {e}")))
    }

    /// Evaluate dissipative capture of a passing satellite with fixed specific angular momentum.
    #[wasm_bindgen]
    pub fn capture_satellite_with_dissipation_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::satellite_interactions::SatelliteCaptureInput = serde_json::from_str(input_json).map_err(|e| JsValue::from_str(&format!("Invalid satellite capture input: {e}")))?;
        let result = crate::satellite_interactions::capture_satellite_with_dissipation(&input).map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize satellite capture result: {e}")))
    }
    /// Evaluate gravitational capture of an incoming body using an explicit dissipation closure.
    #[wasm_bindgen]
    pub fn evaluate_gravitational_capture_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::satellite_interactions::EncounterCaptureInput = serde_json::from_str(input_json).map_err(|e| JsValue::from_str(&format!("Invalid gravitational capture input: {e}")))?;
        let result = crate::satellite_interactions::evaluate_encounter_capture(&input, false).map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize gravitational capture result: {e}")))
    }
    /// Evaluate capture of a star-orbiting planet by a massive planetary host.
    #[wasm_bindgen]
    pub fn evaluate_planetary_capture_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::satellite_interactions::EncounterCaptureInput = serde_json::from_str(input_json).map_err(|e| JsValue::from_str(&format!("Invalid planetary capture input: {e}")))?;
        let result = crate::satellite_interactions::evaluate_encounter_capture(&input, true).map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize planetary capture result: {e}")))
    }
    /// Evolve a particulate ring with conservative transfer into a representative moon/debris reservoir.
    #[wasm_bindgen]
    pub fn evolve_planetary_ring_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::satellite_interactions::RingEvolutionInput = serde_json::from_str(input_json).map_err(|e| JsValue::from_str(&format!("Invalid ring evolution input: {e}")))?;
        let result = crate::satellite_interactions::evolve_planetary_ring(&input).map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize ring evolution result: {e}")))
    }


    /// Evolve a circular satellite orbit and parent spin under constant-Q equilibrium tides.
    #[wasm_bindgen]
    pub fn evolve_satellite_tides_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::satellite_tides::SatelliteTidalEvolutionInput = serde_json::from_str(input_json).map_err(|e| JsValue::from_str(&format!("Invalid satellite tidal input: {e}")))?;
        let result = crate::satellite_tides::evolve_satellite_tides(&input).map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize satellite tidal snapshot: {e}")))
    }


    /// Build circumplanetary disks from the live circumstellar gas/solid snapshot and form satellites.
    #[wasm_bindgen]
    pub fn form_circumplanetary_satellite_systems_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::circumplanetary_formation::CircumplanetaryFormationInput = serde_json::from_str(input_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid CPD formation input: {e}")))?;
        let result = crate::circumplanetary_formation::form_circumplanetary_satellite_systems(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize CPD formation result: {e}")))
    }

    /// Estimate optimistic system-wide satellite capacity without treating it as a moon-count prediction.
    #[wasm_bindgen]
    pub fn estimate_satellite_system_capacity_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::circumplanetary_formation::SatelliteCapacityInput = serde_json::from_str(input_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid satellite-capacity input: {e}")))?;
        let result = crate::circumplanetary_formation::estimate_satellite_system_capacity(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize satellite-capacity result: {e}")))
    }


    /// Analyze finite-interval planetary-system stability with checkpointed N-body integrations.
    #[wasm_bindgen]
    pub fn analyze_long_term_stability_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::stability::StabilityAnalysisInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid stability-analysis input: {error}")))?;
        let result = crate::stability::analyze_long_term_stability(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize stability-analysis result: {error}")))
    }

    /// Integrate a mutually interacting parent-and-satellite system with physical collision detection.
    #[wasm_bindgen]
    pub fn integrate_satellite_system_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::satellite_dynamics::SatelliteSystemDynamicsInput =
            serde_json::from_str(input_json)
                .map_err(|error| JsValue::from_str(&format!("Invalid satellite dynamics input: {error}")))?;
        let result = crate::satellite_dynamics::integrate_satellite_system(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize satellite dynamics result: {error}")))
    }

    /// Run the composed satellite-system lifecycle without inventing encounters or dissipation.
    #[wasm_bindgen]
    pub fn run_satellite_system_pipeline_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::satellite_system_pipeline::SatelliteSystemPipelineInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid satellite-system pipeline input: {e}")))?;
        let result = crate::satellite_system_pipeline::run_satellite_system_pipeline(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize satellite-system pipeline result: {e}")))
    }

    /// Accrete solids from an evolved 2D circumplanetary dust field onto explicit embryos.
    #[wasm_bindgen]
    pub fn accrete_circumplanetary_solids_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::circumplanetary_solid_accretion::CircumplanetarySolidAccretionInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid circumplanetary solid-accretion input: {e}")))?;
        let result = crate::circumplanetary_solid_accretion::accrete_circumplanetary_solids(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize solid-accretion result: {e}")))
    }


    /// Evolve dust/pebbles on a previously evolved 2D circumplanetary gas grid.
    #[wasm_bindgen]
    pub fn evolve_circumplanetary_dust_2d_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::circumplanetary_dust_2d::CircumplanetaryDust2DInput = serde_json::from_str(input_json)
            .map_err(|e| JsValue::from_str(&format!("Invalid 2D CPD dust input: {e}")))?;
        let result = crate::circumplanetary_dust_2d::evolve_circumplanetary_dust_2d(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result).map_err(|e| JsValue::from_str(&format!("Could not serialize 2D CPD dust result: {e}")))
    }

    /// Evolve a non-axisymmetric 2D (r, phi) circumplanetary gas disk.
    #[wasm_bindgen]
    pub fn evolve_circumplanetary_hydrodynamics_2d_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::circumplanetary_hydrodynamics_2d::CircumplanetaryHydro2DInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid 2D CPD hydro input: {e}")))?;
        let result = crate::circumplanetary_hydrodynamics_2d::evolve_circumplanetary_hydrodynamics_2d(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize 2D CPD hydro result: {e}")))
    }

    /// Evolve a viscous, axisymmetric circumplanetary gas disk.
    #[wasm_bindgen]
    pub fn evolve_circumplanetary_hydrodynamics_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::circumplanetary_hydrodynamics::CircumplanetaryHydroInput =
            serde_json::from_str(input_json)
                .map_err(|e| JsValue::from_str(&format!("Invalid CPD hydro input: {e}")))?;
        let result = crate::circumplanetary_hydrodynamics::evolve_circumplanetary_hydrodynamics(&input)
            .map_err(|e| JsValue::from_str(e.as_str()))?;
        serde_json::to_string(&result)
            .map_err(|e| JsValue::from_str(&format!("Could not serialize CPD hydro result: {e}")))
    }

}
