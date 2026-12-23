use psfe_core::stellar_population::{
    generate_stellar_population_systems, PopulationBatchConfig, PopulationScenario,
};
use serde_json::json;

#[test]
fn one_random_star_from_a_small_molecular_cloud_full_psfe_run() {
    // This deterministic seed was selected from the existing Kroupa-like IMF
    // stream so a 0.12 Msun stellar-core budget retains exactly one random draw.
    let config = PopulationBatchConfig {
        seed: "astral1-single-cloud-check-00001".into(),
        scenario: PopulationScenario::MolecularCloud,
        star_count: 0, // cloud mode derives its own count from gas mass + IMF
        parallelism: 1,
        cluster_half_mass_radius_pc: 0.02,
        mean_metallicity_dex: -0.05,
        metallicity_scatter_dex: 0.0,
        virial_ratio: 0.5,
        molecular_cloud_radius_pc: 0.02,
        molecular_cloud_temperature_k: 12.0,
        global_star_formation_efficiency: 0.01,
        cloud_mass_solar: 12.0,
        nebula_clump_count: 6,
    };

    let result = generate_stellar_population_systems(&config)
        .expect("small molecular-cloud run must complete");
    let report = json!({
        "experiment": "single-random-star-from-small-molecular-cloud",
        "seed": result.seed,
        "scenario": result.scenario,
        "cloud": result.cloud_audit,
        "generatedStars": result.generated_star_count,
        "completedStars": result.completed_system_count,
        "incompleteStars": result.incomplete_system_count,
        "planetCount": result.total_planet_count,
        "satelliteCount": result.total_satellite_count,
        "timing": {
            "totalRunMilliseconds": result.total_wall_time_milliseconds,
            "starSystemMilliseconds": result.systems.first().map(|s| s.system_wall_time_milliseconds),
            "formationPipelineMilliseconds": result.systems.first().map(|s| s.pipeline_wall_time_milliseconds),
            "summedFormationStageMilliseconds": result.systems.first().map(|s| s.stage_wall_time_milliseconds),
        },
        "system": result.systems.first(),
        "caveats": result.caveats,
    });
    println!("PSFE_SINGLE_STAR_CLOUD_REPORT={report}");

    assert_eq!(result.generated_star_count, 1,
        "the selected small-cloud IMF draw must produce exactly one star");
    assert_eq!(result.completed_system_count, 1,
        "the one star must complete the full PSFE pipeline");
    assert_eq!(result.incomplete_system_count, 0);
    assert_eq!(result.systems.len(), 1);
    let star = &result.systems[0];
    assert!(star.completed, "single star did not finalize: {:?}", star.error);
    assert!(star.stellar_evolution.is_some());
    assert!(star.disk_mass_solar > 0.0);
    assert!(star.system_wall_time_milliseconds > 0.0);
    assert!(star.pipeline_wall_time_milliseconds > 0.0);
    assert_eq!(star.planet_count, star.planets.len());
    assert_eq!(star.satellite_count,
        star.planets.iter().map(|p| p.satellite_count).sum::<usize>());
}
