use psfe_core::stellar_population::{
    generate_stellar_population_systems, PopulationBatchConfig, PopulationScenario,
};
use serde_json::json;

fn config(scenario: PopulationScenario, count: usize, suffix: &str) -> PopulationBatchConfig {
    PopulationBatchConfig {
        seed: format!("astral1-third-acceptance-{suffix}-{count}"),
        scenario,
        star_count: count,
        parallelism: 4,
        cluster_half_mass_radius_pc: 1.0,
        mean_metallicity_dex: -0.05,
        metallicity_scatter_dex: 0.08,
        virial_ratio: 0.5,
        molecular_cloud_radius_pc: 5.0,
        molecular_cloud_temperature_k: 12.0,
        global_star_formation_efficiency: 0.02,
        cloud_mass_solar: if scenario == PopulationScenario::NebularComplex { 2_700.0 } else { 2_500.0 },
        nebula_clump_count: 6,
    }
}

fn run_and_assert(scenario: PopulationScenario, count: usize, suffix: &str) {
    let result = generate_stellar_population_systems(&config(scenario, count, suffix))
        .expect("population batch must finish and return its audit inventory");
    let report = json!({
        "test": "03-stellar-population-full-system-acceptance",
        "scenario": result.scenario,
        "seed": result.seed,
        "requestedStars": result.requested_star_count,
        "generatedStars": result.generated_star_count,
        "completedStars": result.completed_system_count,
        "incompleteSystems": result.incomplete_system_count,
        "totalPlanets": result.total_planet_count,
        "totalSatellites": result.total_satellite_count,
        "runtime": {
            "totalWallMilliseconds": result.total_wall_time_milliseconds,
            "averagePerSystemMilliseconds": result.average_system_wall_time_milliseconds,
            "medianPerSystemMilliseconds": result.median_system_wall_time_milliseconds,
            "maximumPerSystemMilliseconds": result.maximum_system_wall_time_milliseconds,
            "parallelism": result.parallelism_used
        },
        "cloudAudit": result.cloud_audit,
        "nebulaClumps": result.nebula_clumps,
        "clusterDynamics": result.cluster_dynamics,
        "diskPopulationAudit": result.disk_population_audit,
        "zeroPlanetStars": result.disk_population_audit.zero_planet_system_count,
        "systems": result.systems,
        "caveats": result.caveats
    });
    println!("PSFE_STELLAR_POPULATION_REPORT={report}");

    let expected_count = if matches!(scenario, PopulationScenario::MolecularCloud | PopulationScenario::NebularComplex) {
        result.generated_star_count
    } else { count };
    assert_eq!(result.generated_star_count, expected_count);
    assert_eq!(result.completed_system_count, expected_count,
        "every star must have a finalized physical planetary system; failures are not counted as systems");
    assert_eq!(result.systems.len(), expected_count);
    assert_eq!(result.incomplete_system_count, 0);
    // Zero-planet stars are still complete stellar systems, with no satellites by definition.
    let zero_planet_systems = result.systems.iter()
        .filter(|system| system.planet_count == 0).count();
    assert_eq!(result.disk_population_audit.zero_planet_system_count, zero_planet_systems);
    assert_eq!(result.disk_population_audit.disked_system_count, expected_count);
    for system in result.systems.iter().filter(|system| system.planet_count == 0) {
        assert!(system.completed);
        assert!(system.stellar_evolution.is_some());
        assert_eq!(system.satellite_count, 0);
    }
    if expected_count > 1 {
        assert!(result.disk_population_audit.disk_to_star_mass_ratio_max.unwrap()
            > result.disk_population_audit.disk_to_star_mass_ratio_min.unwrap());
        assert!(result.disk_population_audit.disk_outer_radius_au_max.unwrap()
            > result.disk_population_audit.disk_outer_radius_au_min.unwrap());
    }
    // Zero-planet stars and even an empty low-efficiency cloud outcome are valid physical results.
    assert!(result.total_wall_time_milliseconds.is_finite()
        && result.total_wall_time_milliseconds > 0.0);
    for system in &result.systems {
        assert!(system.completed, "system {} is incomplete: {:?}", system.star_id, system.error);
        assert!(system.disk_mass_solar.is_finite() && system.disk_mass_solar > 0.0);
        assert!(system.disk_inner_radius_au > 0.0
            && system.disk_outer_radius_au > system.disk_inner_radius_au);
        assert_eq!(system.planet_count, system.planets.len());
        assert!(system.planets.iter().all(|planet| {
            planet.mass_kg.is_finite() && planet.mass_kg > 0.0
                && planet.radius_m.is_finite() && planet.radius_m > 0.0
                && planet.semi_major_axis_m.is_some_and(|axis| axis.is_finite() && axis > 0.0)
                && planet.game_data.get("structure").is_some()
                && planet.game_data.get("interior").is_some()
                && planet.game_data.get("atmosphere").is_some()
                && planet.game_data.get("thermal").is_some()
                && planet.game_data.get("satellites").and_then(serde_json::Value::as_array).is_some()
        }));
        assert!(system.stellar_evolution.is_some());
        assert_eq!(system.satellite_count,
            system.planets.iter().map(|planet| planet.satellite_count).sum::<usize>());
    }
    match scenario {
        PopulationScenario::MolecularCloud => {
            assert!(result.cloud_audit.as_ref().is_some_and(|cloud| cloud.gravitationally_unstable));
        }
        PopulationScenario::NebularComplex => {
            assert_eq!(result.nebula_clumps.iter().map(|clump| clump.member_star_count).sum::<usize>(), expected_count);
            assert!(result.cloud_audit.is_some());
        }
        PopulationScenario::GravitationalCluster => {
            assert_eq!(result.cluster_dynamics.as_ref().unwrap().star_count, count);
            assert_eq!(result.cluster_dynamics.as_ref().unwrap().steps_completed, 2_000);
        }
        PopulationScenario::IndependentStars => {
            assert!(result.cluster_dynamics.is_none());
            assert!(result.cloud_audit.is_none());
        }
    }
}

#[test]
fn test_1_independent_population_forms_50_full_systems() {
    run_and_assert(PopulationScenario::IndependentStars, 50, "independent-50");
}

#[test]
fn test_1_independent_population_scales_to_100_full_systems() {
    run_and_assert(PopulationScenario::IndependentStars, 100, "independent-100");
}

#[test]
fn test_2_gravitational_cluster_forms_50_full_systems() {
    run_and_assert(PopulationScenario::GravitationalCluster, 50, "cluster-50");
}

#[test]
fn test_3a_molecular_cloud_derives_its_own_star_count() {
    run_and_assert(PopulationScenario::MolecularCloud, 100, "molecular-cloud-derived-count");
}

#[test]
fn test_3b_nebular_complex_derives_its_own_star_count() {
    run_and_assert(PopulationScenario::NebularComplex, 100, "nebula-derived-count");
}
