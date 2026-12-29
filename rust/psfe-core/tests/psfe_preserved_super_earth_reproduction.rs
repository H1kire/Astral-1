use psfe_core::stellar_population::{
    generate_stellar_population_systems_with_gas_parameters, PopulationBatchConfig, PopulationScenario,
};
use serde_json::{json, Value};

#[test]
fn reproduce_preserved_cloud_seven_super_earth_and_export_full_passport() {
    let seed = "astral1-ten-cloud-complex-52261229589-1-7";
    let expected_star_id = format!("{seed}-star-021");
    let config = PopulationBatchConfig {
        seed: seed.to_owned(),
        scenario: PopulationScenario::MolecularCloud,
        star_count: 0,
        parallelism: 4,
        cluster_half_mass_radius_pc: 3.0,
        mean_metallicity_dex: 0.0,
        metallicity_scatter_dex: 0.12,
        virial_ratio: 0.5,
        molecular_cloud_radius_pc: 10.0,
        molecular_cloud_temperature_k: 12.0,
        global_star_formation_efficiency: 0.002,
        cloud_mass_solar: 10_000.0,
        nebula_clump_count: 6,
    };
    let result = generate_stellar_population_systems_with_gas_parameters(&config, 0.0, 0.1)
        .expect("the preserved cloud seed must reproduce its stellar population");
    let system = result.systems.iter().find(|system| system.star_id == expected_star_id)
        .expect("preserved star 021 must exist for the saved cloud seed");
    let stellar_evolution = system.stellar_evolution.as_ref()
        .expect("the preserved star must export its stellar evolution record");
    let formation_history = stellar_evolution.get("stellarDiskIrradiationHistory")
        .expect("the star must export its protostellar and pre-main-sequence history");
    let seed_mass = formation_history.get("initialSeedMassKg").and_then(Value::as_f64).unwrap();
    let average_mass = formation_history.get("averageStellarMassKg").and_then(Value::as_f64).unwrap();
    let assembled_mass = formation_history.get("finalAssembledMassKg").and_then(Value::as_f64).unwrap();
    assert!(seed_mass > 0.0 && average_mass > seed_mass && average_mass < assembled_mass,
        "stellar mass assembly must grow from a seed to the final mass during disk evolution");
    // Prefer the historical internal ID, but after adding the physically
    // evolving pre-MS disk boundary, embryo numbering may shift. In that case
    // preserve the closest equivalent water-rich super-Earth around the same
    // deterministic star rather than pinning a transient sequential ID.
    let historical_candidate = system.planets.iter().find(|planet| planet.id == "embryo-076");
    let equivalent_candidate = system.planets.iter()
        .filter(|planet| {
            let class = planet.game_data.get("classification")
                .and_then(|value| value.get("classification"))
                .and_then(Value::as_str);
            let water_ice = planet.game_data.get("solidComposition")
                .and_then(|value| value.get("waterIce"))
                .and_then(Value::as_f64).unwrap_or(0.0);
            let mass_earth = planet.mass_kg / 5.9722e24;
            class == Some("super-earth") && water_ice >= 0.15
                && (2.5..=5.0).contains(&mass_earth)
        })
        .min_by(|a, b| {
            let a_delta = (a.mass_kg / 5.9722e24 - 4.0).abs();
            let b_delta = (b.mass_kg / 5.9722e24 - 4.0).abs();
            a_delta.total_cmp(&b_delta)
        });
    let planet = historical_candidate.or(equivalent_candidate);
    let Some(planet) = planet else {
        let debug = json!({
            "starId": system.star_id,
            "status": system.status,
            "error": system.error,
            "spectralClass": system.spectral_class,
            "stellarMassSolar": system.stellar_mass_solar,
            "stellarEvolution": system.stellar_evolution,
            "planetCount": system.planet_count,
            "planets": system.planets.iter().map(|planet| json!({
                "id": planet.id, "massKg": planet.mass_kg,
                "semiMajorAxisM": planet.semi_major_axis_m,
                "gameData": planet.game_data
            })).collect::<Vec<_>>(),
            "gasAccretionAudit": system.gas_accretion_audit,
        });
        let path = std::env::var_os("PSFE_CANDIDATE_REPORT_PATH")
            .map(std::path::PathBuf::from)
            .unwrap_or_else(|| std::env::temp_dir().join("psfe-preserved-super-earth.json"));
        let _ = std::fs::write(&path, serde_json::to_vec(&debug).unwrap());
        panic!("preserved star must contain either embryo-076 or an equivalent 2.5–5 Earth-mass water-rich super-Earth");
    };
    println!("PRESERVED_SEED_CANDIDATE star={} candidate={} historical_id_found={}",
        system.star_id, planet.id, historical_candidate.is_some());
    let debug_candidate = json!({
        "starId": system.star_id, "candidateId": planet.id,
        "candidateMassKg": planet.mass_kg, "candidateGameData": planet.game_data,
        "stellarEvolution": system.stellar_evolution
    });
    let debug_path = std::env::var_os("PSFE_CANDIDATE_REPORT_PATH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("psfe-preserved-super-earth.json"));
    let _ = std::fs::write(&debug_path, serde_json::to_vec(&debug_candidate).unwrap());
    let classification = planet.game_data.get("classification")
        .and_then(|value| value.get("classification"))
        .and_then(Value::as_str).unwrap_or("unclassified");
    assert_eq!(classification, "super-earth",
        "the saved candidate must remain the same super-Earth class");

    let solid_composition = planet.game_data.get("solidComposition")
        .cloned().unwrap_or(Value::Null);
    let surface_environment = planet.game_data.get("surfaceEnvironment")
        .cloned().unwrap_or(Value::Null);
    let water_phase = surface_environment.get("waterPhaseAssessment")
        .cloned().unwrap_or(Value::Null);
    let water_layer = surface_environment.get("waterLayerAccessibilityAssessment")
        .cloned().unwrap_or(Value::Null);
    assert!(!solid_composition.is_null(), "candidate must export its solid composition");
    assert!(!water_phase.is_null(), "candidate must export the high-pressure water phase assessment");
    assert!(!water_layer.is_null(), "candidate must export resolved water-layer accessibility");
    assert!(solid_composition.get("waterIce").and_then(Value::as_f64).unwrap_or(0.0)>=0.15,
        "preserved candidate must retain its water-rich solid inventory");
    // Для цього seed зоря вже білий карлик: правильний стан води — високобаричний лід VI/VII, а не рідка поверхня.
    assert!(!surface_environment.get("surfaceLiquidWaterCompatible").and_then(Value::as_bool).unwrap_or(true),
        "the evolved white-dwarf system must not retain a false liquid-water surface");
    assert!(surface_environment.get("equilibriumTemperatureK").and_then(Value::as_f64).unwrap_or(f64::INFINITY)<273.16,
        "the cooled white-dwarf irradiation must place the planet below the liquid-water melting point");
    assert_eq!(water_phase.get("phase").and_then(Value::as_str), Some("outside-reference-range"),
        "the surface water phase must reflect the cold white-dwarf irradiation");
    let outer_water_phase = water_layer.get("outermostWaterLayerPhase")
        .and_then(Value::as_str).unwrap_or("");
    assert!(matches!(outer_water_phase,
        "high-pressure-water-ice-vi" | "high-pressure-water-ice-vii"),
        "the retained outer water layer must remain in a high-pressure ice phase");
    assert!(water_layer.get("highPressureWaterIceViiSampleCount").and_then(Value::as_u64).unwrap_or(0)>=2,
        "the frozen water layer must span multiple resolved high-pressure ice samples");
    assert_eq!(water_layer.get("liquidWaterSampleCount").and_then(Value::as_u64).unwrap_or(0),0,
        "the cooled system must not report liquid-water samples");
    assert!(water_layer.get("waterInventoryMassKg").and_then(Value::as_f64).unwrap_or(0.0)>1.0e24,
        "the super-Earth must retain its large primordial water inventory");
    let atmosphere = planet.game_data.get("atmosphere").cloned().unwrap_or(Value::Null);
    assert!(atmosphere.get("atmosphericMassKg").and_then(Value::as_f64).unwrap_or(0.0)>1.0e22,
        "stellar evolution must not erase the planet's retained atmosphere");
    assert!(atmosphere.get("massConservationErrorKg").and_then(Value::as_f64).unwrap_or(f64::INFINITY).abs()<1.0e10,
        "the atmosphere mass ledger must remain closed");

    let report = json!({
        "reportType": "preserved-super-earth-reproduction",
        "seed": seed,
        "starId": system.star_id,
        "planetId": planet.id,
        "planetMassKg": planet.mass_kg,
        "physicalRadiusM": planet.radius_m,
        "semiMajorAxisM": planet.semi_major_axis_m,
        "classification": classification,
        "stellarDiskIrradiationHistory": formation_history,
        "solidComposition": solid_composition,
        "surfaceEnvironment": surface_environment,
        "atmosphere": planet.game_data.get("atmosphere").cloned().unwrap_or(Value::Null),
        "interior": planet.game_data.get("interior").cloned().unwrap_or(Value::Null),
        "interiorPhaseProfile": planet.game_data.get("interiorPhaseProfile").cloned().unwrap_or(Value::Null),
        "planetaryStructure": planet.game_data.get("planetaryStructure").cloned().unwrap_or(Value::Null),
        "fullPlanetPassport": planet.game_data,
        "reproduction": {
            "generatedStars": result.generated_star_count,
            "completedSystems": result.completed_system_count,
            "incompleteSystems": result.incomplete_system_count,
            "totalPlanets": result.total_planet_count,
            "totalSatellites": result.total_satellite_count
        }
    });
    let path = std::env::var_os("PSFE_CANDIDATE_REPORT_PATH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("psfe-preserved-super-earth.json"));
    let bytes = serde_json::to_vec(&report).expect("candidate report serialization");
    std::fs::write(&path, &bytes).expect("candidate report write");
    println!("PSFE_PRESERVED_SUPER_EARTH_REPORT_FILE={}", path.display());
    println!("PSFE_PRESERVED_SUPER_EARTH_SUMMARY seed={} star={} planet={} class={} mass_earth={:.6} bytes={}",
        seed, system.star_id, planet.id, classification, planet.mass_kg / 5.9722e24, bytes.len());
}
