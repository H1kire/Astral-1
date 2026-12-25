use psfe_core::stellar_population::{
    generate_stellar_population_systems, PopulationBatchConfig, PopulationScenario,
};

#[test]
fn generate_large_molecular_cloud_stellar_cluster_and_system_passports() {
    let config = PopulationBatchConfig {
        seed: "astral1-large-molecular-cloud-cluster-passport-02".into(),
        scenario: PopulationScenario::MolecularCloud,
        // Для режима молекулярного облака число звёзд рассчитывается из бюджета массы.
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

    let result = generate_stellar_population_systems(&config)
        .expect("large molecular-cloud cluster generation should complete");

    assert!(result.generated_star_count > 0, "cloud should produce a stellar population");
    assert!(result.cloud_audit.as_ref().is_some_and(|audit| audit.gravitationally_unstable));
    assert!(result.completed_system_count > 0, "at least one complete stellar system is expected");
    assert_eq!(result.completed_system_count, result.systems.len(),
        "every generated stellar system must complete its small-body reservoir accounting");
    for system in &result.systems {
        let small_bodies = system.small_body_population.as_ref()
            .expect("every system passport must include a small-body population summary");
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

    let mut interesting = result.systems.clone();
    interesting.sort_by(|a, b| {
        (b.planet_count, b.satellite_count)
            .cmp(&(a.planet_count, a.satellite_count))
            .then_with(|| b.stellar_mass_solar.total_cmp(&a.stellar_mass_solar))
    });
    interesting.truncate(12);

    let report = serde_json::json!({
        "reportType": "large-molecular-cloud-stellar-cluster",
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
        "smallBodyPopulationBySystem": result.systems.iter().map(|system| serde_json::json!({
            "ordinal": system.ordinal,
            "starId": system.star_id,
            "status": system.status,
            "smallBodyPopulation": system.small_body_population
        })).collect::<Vec<_>>(),
        "interestingSystemPassports": interesting,
        "caveats": result.caveats
    });

    println!("PSFE_STELLAR_CLUSTER_PASSPORT_REPORT={}", report);
}


/// Масштабный бенчмарк: объём и масса исходного облака увеличены в 10 раз
/// при сохранении средней плотности, температуры и эффективности звездообразования.
#[test]
fn generate_ten_times_larger_molecular_cloud_cluster_benchmark() {
    let scale = 10.0_f64.cbrt();
    let config = PopulationBatchConfig {
        seed: "astral1-large-molecular-cloud-cluster-passport-02-x10-volume".into(),
        scenario: PopulationScenario::MolecularCloud,
        star_count: 0,
        parallelism: 4,
        cluster_half_mass_radius_pc: 3.0 * scale,
        mean_metallicity_dex: 0.0,
        metallicity_scatter_dex: 0.12,
        virial_ratio: 0.5,
        molecular_cloud_radius_pc: 10.0 * scale,
        molecular_cloud_temperature_k: 12.0,
        global_star_formation_efficiency: 0.002,
        cloud_mass_solar: 100_000.0,
        nebula_clump_count: 6,
    };

    let result = generate_stellar_population_systems(&config)
        .expect("the ten-times-larger molecular-cloud cluster should complete");

    assert!(result.generated_star_count > 100,
        "the larger cloud benchmark must generate more than 100 stars; got {}",
        result.generated_star_count);
    assert!(result.cloud_audit.as_ref().is_some_and(|audit| audit.gravitationally_unstable),
        "the enlarged cloud must remain gravitationally unstable");
    assert!(result.completed_system_count > 0);
    assert_eq!(result.completed_system_count, result.systems.len(),
        "every generated stellar system must complete");
    assert_eq!(result.incomplete_system_count, 0,
        "the benchmark must not silently accept incomplete systems");

    let report = serde_json::json!({
        "reportType": "ten-times-larger-molecular-cloud-cluster-benchmark",
        "seed": result.seed,
        "scenario": result.scenario,
        "cloudInput": {
            "massSolar": config.cloud_mass_solar,
            "radiusPc": config.molecular_cloud_radius_pc,
            "temperatureK": config.molecular_cloud_temperature_k,
            "volumeScale": 10.0,
            "densityHeldConstant": true,
            "starFormationEfficiency": config.global_star_formation_efficiency,
            "parallelism": config.parallelism
        },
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
        "caveats": result.caveats
    });

    println!("PSFE_X10_MOLECULAR_CLOUD_BENCHMARK={}", report);
}
