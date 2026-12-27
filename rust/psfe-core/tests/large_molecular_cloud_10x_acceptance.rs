use psfe_core::stellar_population::{
    generate_stellar_population_systems, PopulationBatchConfig, PopulationScenario,
};

#[test]
fn generate_10x_volume_molecular_cloud_stellar_cluster_and_satellite_passports() {
    let config = PopulationBatchConfig {
        seed: std::env::var("PSFE_CLOUD_SEED").unwrap_or_else(|_| "astral1-cloud-10x-volume-satellite-passports-20261227-a94d6e2c".into()),
        scenario: PopulationScenario::MolecularCloud,
        // Для режима молекулярного облака число звёзд рассчитывается из бюджета массы.
        star_count: 0,
        parallelism: 4,
        cluster_half_mass_radius_pc: 3.0,
        mean_metallicity_dex: 0.0,
        metallicity_scatter_dex: 0.12,
        virial_ratio: 0.5,
        molecular_cloud_radius_pc: 21.544346900318832,
        molecular_cloud_temperature_k: 12.0,
        global_star_formation_efficiency: 0.002,
        cloud_mass_solar: 100_000.0,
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

    // Every generated moon must carry its own completed static interior, surface,
    // atmosphere/cloud (when retained), and versioned generation-export passport.
    let mut satellites_with_passports = 0usize;
    let mut satellites_with_interior = 0usize;
    let mut satellites_with_rocky_crust = 0usize;
    let mut satellites_with_ice_surface = 0usize;
    let mut satellites_with_atmosphere_profile = 0usize;
    let mut satellites_with_cloud_export = 0usize;
    let mut satellites_with_ocean_screen = 0usize;
    let mut satellites_with_ocean_candidates = 0usize;
    for system in &result.systems {
        for planet in &system.planets {
            let passports = planet.game_data.get("satellitePassports")
                .and_then(serde_json::Value::as_object)
                .expect("every generated planet must expose its satellite passport map");
            assert_eq!(passports.len(), planet.satellite_count,
                "every moon of planet {} must have exactly one passport", planet.id);
            for moon in &planet.satellites {
                let passport = passports.get(&moon.id)
                    .unwrap_or_else(|| panic!("moon {} has no full passport", moon.id));
                satellites_with_passports += 1;
                assert_eq!(passport.get("id").and_then(serde_json::Value::as_str), Some(moon.id.as_str()));
                assert_eq!(passport.get("parentId").and_then(serde_json::Value::as_str), Some(planet.id.as_str()));
                let mass = passport.get("massKg").and_then(serde_json::Value::as_f64)
                    .expect("moon passport must expose final mass");
                let radius = passport.get("physicalRadiusM").and_then(serde_json::Value::as_f64)
                    .expect("moon passport must expose physical radius");
                assert!(mass.is_finite() && mass > 0.0);
                assert!(radius.is_finite() && radius > 0.0);
                assert!((mass - moon.mass_kg).abs() / mass <= 1.0e-12,
                    "moon record and passport must expose the same final mass");
                assert!((radius - moon.radius_m).abs() / radius <= 1.0e-12,
                    "moon record and passport must expose the same final physical radius");
                assert!(passport.get("solidComposition").is_some_and(|value| value.is_object()));
                let interior = passport.get("interior")
                    .expect("every moon must export its own EOS interior");
                let interior_layers = interior.get("layers").and_then(serde_json::Value::as_array)
                    .expect("moon interior must expose radial material layers");
                assert!(!interior_layers.is_empty(), "moon {} must have at least one interior layer", moon.id);
                let interior_error = interior.get("massConservationErrorKg")
                    .and_then(serde_json::Value::as_f64)
                    .expect("moon interior must report mass-conservation residual");
                assert!(interior_error.is_finite() && interior_error.abs() <= mass.max(1.0) * 1.0e-8);
                satellites_with_interior += 1;

                let structure = passport.get("planetaryStructure")
                    .expect("moon must export its assembled crust/ice surface structure");
                let archetype = structure.get("archetype").and_then(serde_json::Value::as_str)
                    .expect("moon structure must expose its physical archetype");
                if archetype == "icy" {
                    let regions = structure.get("surfaceRegions").and_then(serde_json::Value::as_array)
                        .expect("icy moon must expose surface ice regions");
                    assert!(!regions.is_empty());
                    let ice_shell = passport.get("iceShell").and_then(serde_json::Value::as_object)
                        .expect("icy moon must export its volatile-rich ice-shell model");
                    let ocean = ice_shell.get("subsurfaceOcean").and_then(serde_json::Value::as_object)
                        .expect("icy moon must export a static subsurface-ocean phase screen");
                    let ocean_status = ocean.get("status").and_then(serde_json::Value::as_str)
                        .expect("subsurface-ocean screen must declare its status");
                    assert!(ocean_status == "candidate" || ocean_status == "not-indicated");
                    if ocean_status == "candidate" {
                        let inner = ocean.get("innerRadiusM").and_then(serde_json::Value::as_f64)
                            .expect("ocean candidate must expose inner radius");
                        let outer = ocean.get("outerRadiusM").and_then(serde_json::Value::as_f64)
                            .expect("ocean candidate must expose outer radius");
                        assert!(inner.is_finite() && outer.is_finite() && outer >= inner);
                        satellites_with_ocean_candidates += 1;
                    }
                    satellites_with_ocean_screen += 1;
                    satellites_with_ice_surface += 1;
                } else {
                    assert!(structure.get("crust").is_some_and(|value| !value.is_null()),
                        "rocky moon {} must export a crust model", moon.id);
                    satellites_with_rocky_crust += 1;
                }

                let atmosphere_regime = passport.get("atmosphereRegime")
                    .and_then(serde_json::Value::as_str)
                    .expect("moon must declare whether its atmosphere is retained or absent");
                if atmosphere_regime == "profiled" {
                    let profile = passport.get("atmosphereProfile")
                        .and_then(serde_json::Value::as_object)
                        .expect("retained moon atmosphere must have a vertical profile");
                    let layers = profile.get("layers").and_then(serde_json::Value::as_array)
                        .expect("moon atmospheric profile must expose vertical layers");
                    assert!(!layers.is_empty());
                    satellites_with_atmosphere_profile += 1;
                    let clouds = passport.get("cloudCondensation")
                        .and_then(serde_json::Value::as_object)
                        .expect("retained moon atmosphere must have a cloud-condensation result");
                    let cloud_layers = clouds.get("layers").and_then(serde_json::Value::as_array)
                        .expect("moon cloud export must expose layers");
                    assert_eq!(cloud_layers.len(), layers.len());
                    let export = passport.get("export")
                        .expect("moon must export a versioned static generation artifact");
                    assert_eq!(export.get("schemaVersion").and_then(serde_json::Value::as_u64), Some(1));
                    assert!(export.get("atmosphereProfile").is_some_and(|value| !value.is_null()));
                    assert!(export.get("cloudCondensation").is_some_and(|value| !value.is_null()));
                    satellites_with_cloud_export += 1;
                } else {
                    assert_eq!(atmosphere_regime, "airless",
                        "moon atmosphere regime must be either profiled or airless");
                    assert!(passport.get("atmosphereProfile").is_none_or(serde_json::Value::is_null));
                    assert!(passport.get("cloudCondensation").is_none_or(serde_json::Value::is_null));
                }
            }
        }
    }
    assert!(result.total_satellite_count > 0,
        "the 10x-volume molecular-cloud seed must exercise real satellite generation");
    assert_eq!(satellites_with_passports, result.total_satellite_count,
        "every generated satellite must receive a full passport");
    assert_eq!(satellites_with_interior, result.total_satellite_count,
        "every generated satellite must export its own interior");
    assert_eq!(satellites_with_rocky_crust + satellites_with_ice_surface, result.total_satellite_count,
        "every moon must have either a rocky crust or an icy surface model");

    let mut interesting = result.systems.clone();
    interesting.sort_by(|a, b| {
        (b.planet_count, b.satellite_count)
            .cmp(&(a.planet_count, a.satellite_count))
            .then_with(|| b.stellar_mass_solar.total_cmp(&a.stellar_mass_solar))
    });
    interesting.truncate(12);

    let volume_ratio = (config.molecular_cloud_radius_pc / 10.0).powi(3);
    let mass_ratio = config.cloud_mass_solar / 10_000.0;
    assert!((volume_ratio - 10.0).abs() <= 1.0e-9);
    assert!((mass_ratio - 10.0).abs() <= 1.0e-9);

    let report = serde_json::json!({
        "reportType": "10x-volume-molecular-cloud-satellite-passport-acceptance",
        "cloudScale": {
            "baselineRadiusPc": 10.0,
            "baselineMassSolar": 10_000.0,
            "radiusPc": config.molecular_cloud_radius_pc,
            "massSolar": config.cloud_mass_solar,
            "volumeRatio": volume_ratio,
            "massRatio": mass_ratio,
            "temperatureK": config.molecular_cloud_temperature_k
        },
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
            "satelliteCountWithPassports": satellites_with_passports,
            "satelliteCountWithInterior": satellites_with_interior,
            "satelliteCountWithRockyCrust": satellites_with_rocky_crust,
            "satelliteCountWithIceSurface": satellites_with_ice_surface,
            "satelliteCountWithAtmosphereProfile": satellites_with_atmosphere_profile,
            "satelliteCountWithCloudExport": satellites_with_cloud_export,
            "satelliteCountWithOceanScreen": satellites_with_ocean_screen,
            "satelliteCountWithOceanCandidates": satellites_with_ocean_candidates,
            "representativePlanetPassportsByClass": representative_planet_passports
        },
        "smallBodyPopulationBySystem": result.systems.iter().map(|system| serde_json::json!({
            "ordinal": system.ordinal,
            "starId": system.star_id,
            "status": system.status,
            "smallBodyPopulation": system.small_body_population
        })).collect::<Vec<_>>(),
        "interestingSystemObjectInformation": interesting.iter().map(|system| serde_json::json!({
            "ordinal": system.ordinal,
            "starId": system.star_id,
            "status": system.status,
            "stellarMassSolar": system.stellar_mass_solar,
            "planetCount": system.planet_count,
            "satelliteCount": system.satellite_count,
            "planets": system.planets.iter().map(|planet| serde_json::json!({
                "id": planet.id,
                "massKg": planet.mass_kg,
                "classification": planet.game_data.get("classification")
                    .cloned().unwrap_or(serde_json::Value::Null),
                "satelliteCount": planet.satellite_count,
                "satellites": planet.satellites.iter().map(|moon| serde_json::json!({
                    "id": moon.id,
                    "massKg": moon.mass_kg,
                    "physicalRadiusM": moon.radius_m
                })).collect::<Vec<_>>()
            })).collect::<Vec<_>>()
        })).collect::<Vec<_>>(),
        "caveats": result.caveats
    });

    let report_path = std::env::var_os("PSFE_REPORT_PATH")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::env::temp_dir().join("psfe-10x-cloud-report.json"));
    let report_json = serde_json::to_vec(&report)
        .expect("PSFE acceptance report must serialize to valid JSON");
    std::fs::write(&report_path, &report_json)
        .unwrap_or_else(|error| panic!("failed to persist PSFE acceptance report to {}: {}", report_path.display(), error));
    println!("PSFE_REPORT_FILE={}", report_path.display());
    println!(
        "PSFE_REPORT_SUMMARY seed={} stars={} systems={} planets={} satellites={} report_bytes={}",
        result.seed,
        result.generated_star_count,
        result.completed_system_count,
        result.total_planet_count,
        result.total_satellite_count,
        report_json.len()
    );
}
