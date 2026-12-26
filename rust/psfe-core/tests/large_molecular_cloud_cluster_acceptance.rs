use psfe_core::stellar_population::{
    generate_stellar_population_systems, PopulationBatchConfig, PopulationScenario,
};

#[test]
fn generate_large_molecular_cloud_stellar_cluster_and_system_object_information() {
    let config = PopulationBatchConfig {
        seed: "astral1-large-molecular-cloud-cluster-object-information-20261226-25x-volume-b84d21f6".into(),
        scenario: PopulationScenario::MolecularCloud,
        // Для режима молекулярного облака число звёзд рассчитывается из бюджета массы.
        star_count: 0,
        parallelism: 4,
        cluster_half_mass_radius_pc: 3.0,
        mean_metallicity_dex: 0.0,
        metallicity_scatter_dex: 0.12,
        virial_ratio: 0.5,
        molecular_cloud_radius_pc: 29.24017738212866,
        molecular_cloud_temperature_k: 12.0,
        global_star_formation_efficiency: 0.002,
        cloud_mass_solar: 250_000.0,
        nebula_clump_count: 6,
    };

    let result = generate_stellar_population_systems(&config)
        .expect("large molecular-cloud cluster generation should complete");

    assert!(result.generated_star_count > 0, "cloud should produce a stellar population");
    assert!(result.cloud_audit.as_ref().is_some_and(|audit| audit.gravitationally_unstable));
    assert!(result.completed_system_count > 0, "at least one complete stellar system is expected");
    assert_eq!(result.completed_system_count, result.systems.len(),
        "every generated stellar system must complete its small-body reservoir accounting");
    for system in &result.systems {
        let small_bodies = system.small_body_population.as_ref()
            .expect("every system object information must include a small-body population summary");
        assert!(small_bodies.total_expected_object_count.is_finite()
            && small_bodies.total_expected_object_count >= 0.0);
        assert!(small_bodies.total_retained_small_body_mass_kg.is_finite()
            && small_bodies.total_retained_small_body_mass_kg >= 0.0);
        assert!(small_bodies.mass_conservation_error_kg.is_finite());
        assert!(small_bodies.mass_conservation_error_kg.abs()
            <= small_bodies.initial_residual_disk_mass_kg.abs().max(1.0) * 1.0e-9,
            "small-body mass ledger must close for system {}", system.ordinal);
        assert_eq!(small_bodies.size_distribution_by_reservoir.len(), 4);
        for reservoir in &small_bodies.size_distribution_by_reservoir {
            assert_eq!(reservoir.diameter_size_ranges.len(), 10);
            let mut binned_count = 0.0;
            for (index, range) in reservoir.diameter_size_ranges.iter().enumerate() {
                assert!(range.expected_object_count.is_finite() && range.expected_object_count >= 0.0);
                assert_eq!(range.minimum_diameter_m, [1.0, 3.0, 10.0, 30.0, 100.0, 300.0, 1_000.0, 3_000.0, 10_000.0, 30_000.0][index]);
                assert_eq!(range.maximum_diameter_m, [3.0, 10.0, 30.0, 100.0, 300.0, 1_000.0, 3_000.0, 10_000.0, 30_000.0, 100_000.0][index]);
                binned_count += range.expected_object_count;
            }
            let tolerance = reservoir.expected_object_count.abs().max(1.0) * 1.0e-9;
            assert!((binned_count - reservoir.expected_object_count).abs() <= tolerance,
                "diameter ranges must cover the full expected population for {}", reservoir.reservoir_id);
        }
        for planet in &system.planets {
            let Some(population) = planet.game_data.get("circumplanetarySmallBodyPopulation")
                .filter(|value| !value.is_null()) else { continue; };
            let reservoirs = population.get("reservoirs")
                .and_then(serde_json::Value::as_array)
                .expect("circumplanetary population must expose independent reservoirs");
            let mut reservoir_mass = 0.0;
            let mut reservoir_ids = std::collections::HashSet::new();
            for reservoir in reservoirs {
                let id = reservoir.get("id").and_then(serde_json::Value::as_str)
                    .expect("each circumplanetary reservoir must have an ID");
                assert!(reservoir_ids.insert(id), "reservoir IDs must be unique per planet");
                let kind = reservoir.get("kind").and_then(serde_json::Value::as_str)
                    .expect("each circumplanetary reservoir must have a kind");
                assert!(["ring", "debris_belt"].contains(&kind));
                let ranges = reservoir.get("diameterSizeRanges")
                    .and_then(serde_json::Value::as_array)
                    .expect("circumplanetary reservoir must expose its size distribution");
                assert_eq!(ranges.len(), 10);
                for range in ranges {
                    let count = range.get("expectedObjectCount")
                        .and_then(serde_json::Value::as_f64).unwrap_or(f64::NAN);
                    let mass = range.get("massKg")
                        .and_then(serde_json::Value::as_f64).unwrap_or(f64::NAN);
                    assert!(count.is_finite() && count >= 0.0);
                    assert!(mass.is_finite() && mass >= 0.0);
                }
                reservoir_mass += reservoir.get("retainedMassKg")
                    .and_then(serde_json::Value::as_f64).unwrap_or(0.0);
            }
            let total_mass = population.get("totalRetainedMassKg")
                .and_then(serde_json::Value::as_f64).expect("total circumplanetary small-body mass");
            let error = population.get("massConservationErrorKg")
                .and_then(serde_json::Value::as_f64).expect("circumplanetary mass closure");
            assert!(total_mass.is_finite() && total_mass >= 0.0);
            assert!(error.is_finite());
            assert!((reservoir_mass - total_mass).abs() <= total_mass.max(1.0) * 1.0e-9);
        }
    }

    // Prepare and validate a complete searchable object information catalog for every formed system.
    for system in &result.systems {
        let catalog = system.object_information.as_ref().expect("PSFE must precompute object information before returning each completed system");
        assert_eq!(catalog.system_id, system.star_id);
        assert_eq!(catalog.objects.len(), 1 + system.planet_count + system.satellite_count);
        assert!(catalog.get(&system.star_id).is_some(), "star object information must be indexed");
        for planet in &system.planets {
            assert!(catalog.get(&planet.id).is_some(), "planet object information must be indexed");
            for moon in &planet.satellites {
                assert!(catalog.get(&moon.id).is_some(), "satellite object information must be indexed");
            }
        }
        assert!(catalog.objects.iter().all(|object_information| object_information.schema_version == 1));
    }

    assert!(result.cluster_information.is_some(), "PSFE must prepare cluster-level object information");

    // Audit the complete generated population, not only the twelve largest systems.
    // Every planet must carry its resolved static atmosphere and interior snapshot.
    let mut planet_class_counts = std::collections::BTreeMap::<String, usize>::new();
    let mut representative_planet_passports = std::collections::BTreeMap::<String, Vec<serde_json::Value>>::new();
    let mut planets_with_atmosphere = 0usize;
    let mut planets_with_interior = 0usize;
    let mut planets_with_unified_giant_structure = 0usize;
    for system in &result.systems {
        for planet in &system.planets {
            let class = planet.game_data.get("classification")
                .and_then(|value| value.get("classification"))
                .and_then(serde_json::Value::as_str)
                .unwrap_or("unclassified")
                .to_owned();
            *planet_class_counts.entry(class.clone()).or_default() += 1;

            let atmosphere = planet.game_data.get("atmosphere").filter(|value| !value.is_null());
            assert!(atmosphere.is_some(),
                "planet {} in system {} must export its final atmosphere snapshot", planet.id, system.star_id);
            planets_with_atmosphere += 1;

            let interior = planet.game_data.get("interior").filter(|value| !value.is_null());
            assert!(interior.is_some(),
                "planet {} in system {} must export its resolved interior snapshot", planet.id, system.star_id);
            planets_with_interior += 1;

            let giant_structure = planet.game_data.get("giantStructure").filter(|value| !value.is_null());
            if matches!(class.as_str(), "gas-giant" | "ice-giant") {
                let giant = giant_structure.expect("gas/ice giant passports must expose the unified hydrostatic structure");
                assert_eq!(giant.get("converged").and_then(serde_json::Value::as_bool), Some(true),
                    "giant hydrostatic solution must be converged for {}", planet.id);
                let mass_error = giant.get("massConservationErrorKg")
                    .and_then(serde_json::Value::as_f64)
                    .expect("unified giant structure must report its mass-conservation residual");
                assert!(mass_error.is_finite() && mass_error.abs() <= planet.mass_kg.max(1.0) * 1.0e-10,
                    "unified giant structure mass must close for {}", planet.id);
            }
            if giant_structure.is_some() { planets_with_unified_giant_structure += 1; }

            let samples = representative_planet_passports.entry(class).or_default();
            if samples.len() < 3 {
                samples.push(serde_json::json!({
                    "systemId": system.star_id,
                    "planetId": planet.id,
                    "passport": planet.game_data
                }));
            }
        }
    }
    assert_eq!(planets_with_atmosphere, result.total_planet_count,
        "all generated planets must expose atmosphere data in their passports");
    assert_eq!(planets_with_interior, result.total_planet_count,
        "all generated planets must expose interior data in their passports");

    let mut interesting = result.systems.clone();
    interesting.sort_by(|a, b| {
        (b.planet_count, b.satellite_count)
            .cmp(&(a.planet_count, a.satellite_count))
            .then_with(|| b.stellar_mass_solar.total_cmp(&a.stellar_mass_solar))
    });
    interesting.truncate(12);

    let report = serde_json::json!({
        "reportType": "large-molecular-cloud-stellar-cluster-object-information",
        "seed": result.seed,
        "scenario": result.scenario,
        "cloudAudit": result.cloud_audit,
        "population": {
            "generatedStars": result.generated_star_count,
            "completedSystems": result.completed_system_count,
            "incompleteSystems": result.incomplete_system_count,
            "totalPlanets": result.total_planet_count,
            "totalSatellites": result.total_satellite_count,
            "totalRuntimeMs": result.total_wall_time_milliseconds,
            "averageSystemRuntimeMs": result.average_system_wall_time_milliseconds,
            "parallelism": result.parallelism_used
        },
        "diskPopulationAudit": result.disk_population_audit,
        "preparedObjectInformation": { "cluster": result.cluster_information, "systemCatalogCount": result.systems.iter().filter(|system| system.object_information.is_some()).count(), "resolvedObjectCount": result.systems.iter().filter_map(|system| system.object_information.as_ref()).map(|catalog| catalog.objects.len()).sum::<usize>() },
        "planetaryPassportAudit": {
            "planetClassCounts": planet_class_counts,
            "planetCountWithAtmosphere": planets_with_atmosphere,
            "planetCountWithInterior": planets_with_interior,
            "planetCountWithUnifiedGiantStructure": planets_with_unified_giant_structure,
            "representativePlanetPassportsByClass": representative_planet_passports
        },
        "smallBodyPopulationBySystem": result.systems.iter().map(|system| serde_json::json!({
            "ordinal": system.ordinal,
            "starId": system.star_id,
            "status": system.status,
            "smallBodyPopulation": system.small_body_population
        })).collect::<Vec<_>>(),
        "interestingSystemObjectInformation": interesting,
        "caveats": result.caveats
    });

    println!("PSFE_STELLAR_CLUSTER_PASSPORT_REPORT={}", report);
}
