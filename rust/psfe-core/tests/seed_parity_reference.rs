use psfe_core::contracts::{
    DiskInput, FormationRequest, ScenarioInput, SolverSettings, StellarInput, PSFE_SCHEMA_VERSION,
};
use psfe_core::pipeline::run_formation_pipeline;
use serde_json::json;

const SOLAR_MASS_KG: f64 = 1.98847e30;
const SOLAR_RADIUS_M: f64 = 6.957e8;
const SOLAR_LUMINOSITY_W: f64 = 3.828e26;
const AU_M: f64 = 1.495978707e11;
const YEAR_SECONDS: f64 = 365.25 * 24.0 * 60.0 * 60.0;

#[test]
fn emit_rust_report_for_reference_seed() {
    let request = FormationRequest {
        schema_version: PSFE_SCHEMA_VERSION,
        seed: "astral1-10d32-solar-analog-ensemble-03".into(),
        model_version: "psfe-seed-parity-reference".into(),
        star: StellarInput {
            id: "solar-g2v".into(),
            mass_kg: SOLAR_MASS_KG,
            radius_m: SOLAR_RADIUS_M,
            luminosity_w: SOLAR_LUMINOSITY_W,
            metallicity_solar: 1.0,
        },
        disk: DiskInput {
            id: "solar-nebula-reference".into(),
            mass_kg: 0.02 * SOLAR_MASS_KG,
            inner_radius_m: 0.1 * AU_M,
            outer_radius_m: 100.0 * AU_M,
            characteristic_radius_m: 35.0 * AU_M,
            metallicity_dex: 0.0,
            alpha_viscosity: 1.0e-4,
            gas_to_dust_ratio: 100.0,
            dust_stokes_number: Some(0.003),
            photoevaporation_rate_kg_per_second: 1.0e-10 * SOLAR_MASS_KG / YEAR_SECONDS,
        },
        scenario: ScenarioInput {
            id: "solar-system-formation-4p567gyr".into(),
            disk_lifetime_seconds: 2.0e6 * YEAR_SECONDS,
            solid_growth_duration_seconds: 5.0e5 * YEAR_SECONDS,
            embryo_accretion_duration_seconds: 2.5e6 * YEAR_SECONDS,
            endpoint_age_seconds: 4.567e9 * YEAR_SECONDS,
            encounter_integration_seconds: 1.0e8,
            maximum_embryos: 48,
        },
        impact_events: Vec::new(),
        small_body_regions: Vec::new(),
        collision_radii_m: Default::default(),
        collision_impact_settings: Vec::new(),
        satellite_lifecycle: None,
        solvers: SolverSettings::default(),
    };

    let result = run_formation_pipeline(&request).expect("Rust PSFE reference run must complete its pipeline");
    let planets = result.final_system.as_ref()
        .and_then(|system| system.get("planets"))
        .and_then(serde_json::Value::as_array)
        .cloned()
        .unwrap_or_default();

    let report = json!({
        "engine": "rust",
        "seed": result.seed,
        "seedAffectsSolver": true,
        "seedInfluence": { "diskAndEmbryoSeeding": false, "nBodyOrbitalPhases": true, "stream": "typescript-compatible-fnv1a-per-body-v1" },
        "completed": result.completed,
        "input": {
            "star": request.star,
            "disk": request.disk,
            "scenario": request.scenario,
            "solverSettings": request.solvers,
            "typescriptOptionsNotRepresentedInRustContract": {
                "gasSupplyMode": "shared-throughput",
                "globalFlowBudgetFraction": 0.25,
                "minimumEmbryoSeedMassKg": 5.0e23,
                "minimumSeedSpacingMutualHillRadii": 8.0,
                "runawayAccretionExponent": 0.0
            }
        },
        "summary": {
            "planetCount": planets.len(),
            "diagnosticStages": result.diagnostics.iter().map(|d| format!("{:?}", d.stage)).collect::<Vec<_>>(),
            "stageSnapshotNames": result.stage_snapshots.iter()
                .filter_map(|s| s.get("stage").and_then(serde_json::Value::as_str))
                .collect::<Vec<_>>(),
        },
        "planets": planets,
        "stellar": result.final_system.as_ref().and_then(|s| s.get("stellar")).cloned(),
        "stageSnapshots": result.stage_snapshots.iter()
            .filter(|snapshot| {
                matches!(
                    snapshot.get("stage").and_then(serde_json::Value::as_str),
                    Some("disk-hydrodynamics" | "radial-disk-evolution" | "dust-growth" | "planetesimal-formation" | "embryo-seeding" | "solid-accretion" | "pebble-accretion" | "orbital-migration" | "n-body-encounters" | "circumplanetary-satellites")
                )
            })
            .cloned()
            .collect::<Vec<_>>(),
        "diagnostics": result.diagnostics,
        "caveats": result.caveats,
    });

    println!("PSFE_RUST_SEED_PARITY_REPORT={}", report);

    // Это отдельный acceptance gate Rust PSFE: проверяем именно конечную
    // игровую систему, а не только успешное выполнение промежуточных стадий.
    assert_eq!(result.seed, "astral1-10d32-solar-analog-ensemble-03");
    assert_eq!(request.disk.mass_kg, 0.02 * SOLAR_MASS_KG);
    assert!(result.completed, "Rust PSFE must mark a successful planetary-system run as completed.");

    let system = result.final_system.as_ref()
        .expect("Rust PSFE must return a finalized star system when planets survive");
    let stellar = system.get("stellar")
        .and_then(serde_json::Value::as_object)
        .expect("Final system must include stellar properties");
    for field in ["massKg", "radiusM", "luminosityW", "ageSeconds"] {
        let value = stellar.get(field).and_then(serde_json::Value::as_f64)
            .unwrap_or_else(|| panic!("Stellar field '{field}' must be numeric"));
        assert!(value.is_finite() && value > 0.0, "Stellar field '{field}' must be finite and positive");
    }

    let final_planets = system.get("planets")
        .and_then(serde_json::Value::as_array)
        .expect("Final system must include a planets array");
    assert!(!final_planets.is_empty(), "Rust PSFE must form at least one planet for the acceptance seed");

    let mut has_bound_orbit = false;
    for planet in final_planets {
        let id = planet.get("id").and_then(serde_json::Value::as_str)
            .expect("Every planet must have a stable ID");
        for field in ["massKg", "physicalRadiusM", "bulkDensityKgM3"] {
            let value = planet.get(field).and_then(serde_json::Value::as_f64)
                .unwrap_or_else(|| panic!("Planet '{id}' field '{field}' must be numeric"));
            assert!(value.is_finite() && value > 0.0, "Planet '{id}' field '{field}' must be finite and positive");
        }
        let orbital = planet.get("orbital")
            .and_then(serde_json::Value::as_object)
            .unwrap_or_else(|| panic!("Planet '{id}' must include orbital properties"));
        if let Some(axis) = orbital.get("semiMajorAxisM").and_then(serde_json::Value::as_f64) {
            assert!(axis.is_finite() && axis > 0.0, "Planet '{id}' semimajor axis must be finite and positive");
            has_bound_orbit = true;
        }
        let eccentricity = orbital.get("eccentricity").and_then(serde_json::Value::as_f64)
            .unwrap_or_else(|| panic!("Planet '{id}' must include orbital eccentricity"));
        assert!(eccentricity.is_finite() && eccentricity >= 0.0, "Planet '{id}' eccentricity must be finite and non-negative");
        for field in ["structure", "interior", "atmosphere", "thermal"] {
            assert!(planet.get(field).is_some_and(|value| value.is_object()),
                "Planet '{id}' must include '{field}' game data");
        }
        assert!(planet.get("satellites").is_some_and(|value| value.is_array()),
            "Planet '{id}' must include a satellites array (which may be empty)");
    }
    assert!(has_bound_orbit, "At least one generated planet must have a bound semimajor axis");

    assert!(system.get("satelliteSystems").is_some(),
        "Final system must include satellite-system output");
    assert!(system.get("stellarEvolution").is_some(),
        "Final system must include the evolved stellar state");
    assert!(system.get("circumplanetaryMaterialLedger").is_some(),
        "Final system must include the circumplanetary material ledger");
    assert!(result.stage_snapshots.iter().any(|snapshot|
        snapshot.get("stage").and_then(serde_json::Value::as_str) == Some("finalization")
    ), "The run must retain the finalization stage snapshot");
}
