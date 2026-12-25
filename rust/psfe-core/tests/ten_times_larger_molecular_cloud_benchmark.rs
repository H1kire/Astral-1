use psfe_core::stellar_population::{
    generate_stellar_population_systems, PopulationBatchConfig, PopulationScenario,
};

/// Dedicated scale benchmark: same cloud physics and density as the 10,000 M☉
/// passport test, but with ten times the cloud volume and mass.
#[test]
fn generate_ten_times_larger_molecular_cloud_cluster_benchmark() {
    let config = PopulationBatchConfig {
        seed: "astral1-large-molecular-cloud-cluster-passport-02-x10-volume".into(),
        scenario: PopulationScenario::MolecularCloud,
        star_count: 0,
        parallelism: 4,
        cluster_half_mass_radius_pc: 3.0 * 10.0_f64.cbrt(),
        mean_metallicity_dex: 0.0,
        metallicity_scatter_dex: 0.12,
        virial_ratio: 0.5,
        molecular_cloud_radius_pc: 10.0 * 10.0_f64.cbrt(),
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
