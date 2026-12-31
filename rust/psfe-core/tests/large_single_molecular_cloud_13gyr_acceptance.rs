use psfe_core::stellar_population::{
    generate_stellar_population_systems, PopulationBatchConfig, PopulationScenario,
};
use serde_json::json;

fn find_stellar_track(value: &serde_json::Value) -> Option<&serde_json::Value> {
    if value.get("ageSeconds").and_then(serde_json::Value::as_f64).is_some()
        && value.get("stage").is_some()
        && value.get("remnant").is_some()
        && value.get("initialMassKg").is_some()
    {
        return Some(value);
    }
    match value {
        serde_json::Value::Object(object) => object.values().find_map(find_stellar_track),
        serde_json::Value::Array(items) => items.iter().find_map(find_stellar_track),
        _ => None,
    }
}

#[test]
fn generate_one_150000_solar_mass_cloud_and_evolve_population_to_13_gyr() {
    const ENDPOINT_AGE_YEARS: f64 = 13.0e9;
    let config = PopulationBatchConfig {
        seed: std::env::var("PSFE_CLOUD_SEED")
            .unwrap_or_else(|_| "astral1-single-cloud-30pc-150000msun-13gyr-v1".into()),
        scenario: PopulationScenario::MolecularCloud,
        star_count: 0,
        // Each system is deterministic and independent; allow bounded native workers
        // so this large acceptance run can finish within the hosted-runner lifetime.
        parallelism: 4,
        // A diffuse, cloud-scale stellar birth environment; the cloud radius
        // and gas mass are the requested values, not a 10-cloud surrogate.
        cluster_half_mass_radius_pc: 8.0,
        mean_metallicity_dex: 0.0,
        metallicity_scatter_dex: 0.12,
        virial_ratio: 0.5,
        molecular_cloud_radius_pc: 30.0,
        molecular_cloud_temperature_k: 12.0,
        // Keep the same deliberately conservative efficiency used by the
        // ordinary 10,000 Msun cloud baseline; the IMF determines the members.
        global_star_formation_efficiency: 0.002,
        cloud_mass_solar: 150_000.0,
        nebula_clump_count: 6,
    };

    let result = generate_stellar_population_systems(&config)
        .expect("the single massive molecular cloud should generate successfully");
    let audit = result.cloud_audit.as_ref().expect("molecular cloud audit");
    assert_eq!(audit.cloud_mass_solar, 150_000.0);
    assert_eq!(audit.cloud_radius_pc, 30.0);
    assert_eq!(audit.cloud_temperature_k, 12.0);
    assert!(audit.gravitationally_unstable);
    assert!(audit.jeans_mass_solar.is_finite() && audit.jeans_mass_solar > 0.0);
    assert!(audit.cloud_to_jeans_mass_ratio > 1.0);
    assert!(audit.free_fall_time_years.is_finite() && audit.free_fall_time_years > 0.0);
    assert!(result.generated_star_count > 0);

    let incomplete_systems = result.systems.iter()
        .filter(|system| !system.completed)
        .map(|system| json!({
            "ordinal": system.ordinal,
            "id": system.star_id,
            "status": system.status,
            "error": system.error,
            "stellarMassSolar": system.stellar_mass_solar,
            "metallicityDex": system.metallicity_dex,
            "diskMassSolar": system.disk_mass_solar,
            "diskLifetimeMyr": system.disk_lifetime_myr,
            "hasStellarEvolution": system.stellar_evolution.is_some(),
            "hasSmallBodyPopulation": system.small_body_population.is_some()
        }))
        .collect::<Vec<_>>();

    let mut spectral_classes = std::collections::BTreeMap::<String, usize>::new();
    let mut evolutionary_stages = std::collections::BTreeMap::<String, usize>::new();
    let mut planet_classes = std::collections::BTreeMap::<String, usize>::new();
    let mut stars = Vec::with_capacity(result.systems.len());
    let mut total_planets = 0usize;
    let mut total_satellites = 0usize;
    let mut satellite_multiplicity = std::collections::BTreeMap::<usize, usize>::new();
    let mut satellites_below_one_km = 0usize;
    let mut minimum_satellite_radius_m = f64::INFINITY;
    let mut maximum_satellites_per_planet = 0usize;

    for system in &result.systems {
        if !system.completed {
            continue;
        }
        *spectral_classes.entry(system.spectral_class.clone()).or_default() += 1;
        let evolution = system.stellar_evolution.as_ref()
            .expect("every completed star must export its final stellar evolution track");
        let track = find_stellar_track(evolution)
            .expect("stellar evolution export must contain its resolved stellar track");
        let actual_track_age_seconds = track.get("ageSeconds")
            .and_then(serde_json::Value::as_f64)
            .expect("stellar track must expose its final age");
        let expected_track_age_seconds =
            (ENDPOINT_AGE_YEARS - system.stellar_formation_time_offset_myr * 1.0e6)
                * 365.25 * 24.0 * 3600.0;
        assert!(
            (actual_track_age_seconds - expected_track_age_seconds).abs()
                <= expected_track_age_seconds * 1.0e-9,
            "star {} did not reach the requested 13 Gyr cloud-epoch endpoint",
            system.star_id
        );
        if let Some(stage) = track.get("stage").and_then(serde_json::Value::as_str) {
            *evolutionary_stages.entry(stage.to_owned()).or_default() += 1;
        } else if let Some(stage) = track.get("evolutionaryStage").and_then(serde_json::Value::as_str) {
            *evolutionary_stages.entry(stage.to_owned()).or_default() += 1;
        }

        total_planets += system.planet_count;
        total_satellites += system.satellite_count;
        let exported_satellite_count: usize = system.planets.iter()
            .map(|planet| planet.satellites.len())
            .sum();
        assert_eq!(system.satellite_count, exported_satellite_count,
            "system {} satellite count must match its exported per-planet moon lists",
            system.star_id);
        let planets = system.planets.iter().map(|planet| {
            assert_eq!(planet.satellite_count, planet.satellites.len(),
                "planet {} satellite count must match its exported moon list", planet.id);
            *satellite_multiplicity.entry(planet.satellite_count).or_default() += 1;
            maximum_satellites_per_planet = maximum_satellites_per_planet.max(planet.satellite_count);
            for moon in &planet.satellites {
                assert!(moon.mass_kg.is_finite() && moon.mass_kg > 0.0,
                    "moon {} must have positive finite mass", moon.id);
                assert!(moon.radius_m.is_finite() && moon.radius_m > 0.0,
                    "moon {} must have positive finite radius", moon.id);
                let axis = moon.semi_major_axis_m
                    .expect("every exported moon must include its semi-major axis");
                assert!(axis.is_finite() && axis > planet.radius_m,
                    "moon {} must orbit outside its parent planet", moon.id);
                minimum_satellite_radius_m = minimum_satellite_radius_m.min(moon.radius_m);
                if moon.radius_m < 1_000.0 {
                    satellites_below_one_km += 1;
                }
            }
            let class = planet.game_data.get("classification")
                .and_then(|value| value.get("classification"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("unclassified");
            *planet_classes.entry(class.to_owned()).or_default() += 1;
            json!({
                "id": planet.id,
                "massKg": planet.mass_kg,
                "radiusM": planet.radius_m,
                "semiMajorAxisM": planet.semi_major_axis_m,
                "classification": class,
                "satelliteCount": planet.satellite_count,
                "satellites": planet.satellites.iter().map(|moon| json!({
                    "id": moon.id,
                    "massKg": moon.mass_kg,
                    "radiusM": moon.radius_m,
                    "semiMajorAxisM": moon.semi_major_axis_m
                })).collect::<Vec<_>>()
            })
        }).collect::<Vec<_>>();

        stars.push(json!({
            "ordinal": system.ordinal,
            "id": system.star_id,
            "spectralClass": system.spectral_class,
            "initialMassSolar": system.stellar_mass_solar,
            "metallicityDex": system.metallicity_dex,
            "formationTimeOffsetMyr": system.stellar_formation_time_offset_myr,
            "endpointAgeYears": ENDPOINT_AGE_YEARS - system.stellar_formation_time_offset_myr * 1.0e6,
            "stellarEvolution": evolution,
            "verifiedStellarTrackAgeSeconds": actual_track_age_seconds,
            "planetCount": system.planet_count,
            "satelliteCount": system.satellite_count,
            "planets": planets
        }));
    }

    assert_eq!(
        evolutionary_stages.values().sum::<usize>(),
        result.completed_system_count,
        "every completed star must contribute its resolved final stellar-track stage",
    );

    let report = json!({
        "schemaVersion": 1,
        "experiment": "single-molecular-cloud-30pc-150000msun-13gyr",
        "seed": result.seed,
        "requested": {
            "cloudCount": 1,
            "cloudMassSolar": 150_000.0,
            "cloudRadiusPc": 30.0,
            "cloudTemperatureK": 12.0,
            "globalStarFormationEfficiencyTarget": 0.002,
            "stellarPopulationEndpointAgeYears": ENDPOINT_AGE_YEARS,
            "meanMetallicityDex": 0.0,
            "metallicityScatterDex": 0.12,
            "virialRatio": 0.5,
            "clusterHalfMassRadiusPc": 8.0
        },
        "cloudAudit": audit,
        "population": {
            "generatedStars": result.generated_star_count,
            "completedSystems": result.completed_system_count,
            "incompleteSystems": result.incomplete_system_count,
            "totalPlanets": total_planets,
            "totalSatellites": total_satellites,
            "satelliteMultiplicityCounts": satellite_multiplicity,
            "maximumSatellitesPerPlanet": maximum_satellites_per_planet,
            "minimumSatelliteRadiusM": if minimum_satellite_radius_m.is_finite() { Some(minimum_satellite_radius_m) } else { None },
            "satellitesBelowOneKm": satellites_below_one_km,
            "actualStarFormationEfficiency": audit.global_star_formation_efficiency,
            "spectralClassCounts": spectral_classes,
            "finalEvolutionaryStageCounts": evolutionary_stages,
            "planetClassCounts": planet_classes,
            "wallTimeMilliseconds": result.total_wall_time_milliseconds,
            "diskPopulationAudit": result.disk_population_audit
        },
        "stars": stars,
        "incompleteSystemDetails": incomplete_systems,
        "caveats": result.caveats
    });

    std::fs::create_dir_all("target").expect("create target output directory");
    std::fs::write(
        "target/psfe-single-cloud-150000msun-30pc-13gyr.json",
        serde_json::to_vec_pretty(&report).expect("serialize experiment report"),
    ).expect("write complete experiment report");

    println!("PSFE_SINGLE_CLOUD_AUDIT={}", serde_json::to_string(audit).unwrap());
    println!(
        "PSFE_SINGLE_CLOUD_RESULT stars={} completed={} planets={} satellites={} elapsed_ms={:.0}",
        result.generated_star_count,
        result.completed_system_count,
        total_planets,
        total_satellites,
        result.total_wall_time_milliseconds
    );
    println!("PSFE_SINGLE_CLOUD_INCOMPLETE={}", serde_json::to_string(&incomplete_systems).unwrap());
    println!("PSFE_SINGLE_CLOUD_REPORT=target/psfe-single-cloud-150000msun-30pc-13gyr.json");

    assert_eq!(result.completed_system_count, result.generated_star_count,
        "every formed star must finish; incomplete details were written to the report above");
    assert_eq!(result.incomplete_system_count, 0);
    assert_eq!(
        satellites_below_one_km,
        0,
        "sub-kilometre debris must remain in the small-body/ring reservoirs, not export as resolved moons",
    );
    assert!(minimum_satellite_radius_m.is_finite() || total_satellites == 0);
}
