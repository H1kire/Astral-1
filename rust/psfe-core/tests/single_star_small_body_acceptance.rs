use psfe_core::contracts::{
    DiskInput, FormationRequest, FormationStage, ScenarioInput, SolverSettings, StellarInput,
    PSFE_SCHEMA_VERSION,
};
use psfe_core::pipeline::run_formation_pipeline;
use psfe_core::stellar_birth::form_star_in_molecular_cloud;
use psfe_core::small_bodies::{Composition, RegionInput, ReservoirKind};
use serde_json::json;

const AU_M: f64 = 1.495978707e11;
const SOLAR_MASS_KG: f64 = 1.98847e30;
const SOLAR_LUMINOSITY_W: f64 = 3.828e26;
const PARSEC_M: f64 = 3.085677581491367e16;
const YEAR_SECONDS: f64 = 365.25 * 24.0 * 60.0 * 60.0;

fn region(
    id: &str,
    kind: ReservoirKind,
    inner: f64,
    outer: f64,
    density: f64,
    minimum_radius: f64,
    maximum_radius: f64,
    composition: Composition,
) -> RegionInput {
    RegionInput {
        id: id.into(),
        kind,
        inner_radius_m: inner,
        outer_radius_m: outer,
        retention_fraction: 1.0,
        bulk_density_kg_m3: density,
        minimum_body_radius_m: minimum_radius,
        maximum_body_radius_m: maximum_radius,
        differential_size_exponent: 3.5,
        size_bin_count: Some(12),
        composition,
    }
}

#[test]
fn one_cloud_core_forms_one_star_and_reports_small_body_populations() {
    let seed = "astral1-molecular-cloud-10pc-10000msun-small-bodies-01";
    // Parent cloud: 10 pc radius and 10,000 solar masses; one dense core is selected.
    let parent_cloud_mass_kg = 10_000.0 * SOLAR_MASS_KG;
    let parent_cloud_radius_m = 10.0 * PARSEC_M;
    let star = form_star_in_molecular_cloud(seed, parent_cloud_mass_kg, parent_cloud_radius_m)
        .expect("one dense core inside the parent molecular cloud must form one supported star");
    assert!(star.core_mass_kg < parent_cloud_mass_kg, "the selected dense core must fit inside the parent cloud");
    assert!(star.parent_cloud_mass_to_jeans_ratio.unwrap_or(0.0) > 1.0,
        "the selected parent cloud must be thermally Jeans-unstable");
    assert!(star.parent_cloud_mean_h2_number_density_per_m3.unwrap_or(0.0) > 0.0,
        "the parent cloud mean density must be reported");

    let inner_radius = (5.0 * star.stellar_radius_m).max(0.01 * AU_M);
    let characteristic_radius = star.centrifugal_disk_radius_m.max(inner_radius * 2.0);
    // The outer edge is a multiple of the core-derived centrifugal scale, not a fixed AU value.
    let outer_radius = characteristic_radius * 15.0;
    let snow_line_m = 2.7 * (star.stellar_luminosity_w / SOLAR_LUMINOSITY_W).sqrt() * AU_M;

    // The rocky zone follows the stellar snow-line scale; icy reservoirs follow
    // the available outer disk. These are explicit diagnostic regions, not
    // a claim that resonant Kuiper/Oort-cloud dynamics are already integrated.
    let asteroid_inner = inner_radius.max(0.7 * snow_line_m);
    let asteroid_outer = (1.8 * snow_line_m).min(0.25 * outer_radius);
    let kuiper_inner = (5.0 * snow_line_m).max(0.30 * outer_radius);
    let kuiper_outer = 0.60 * outer_radius;
    let scattered_outer = 0.82 * outer_radius;
    let detached_outer = 0.97 * outer_radius;
    assert!(asteroid_outer > asteroid_inner, "the generated disk must contain a non-empty rocky reservoir");
    assert!(kuiper_outer > kuiper_inner, "the generated disk must contain a non-empty outer icy reservoir");

    let regions = vec![
        region(
            "rocky-asteroid-reservoir",
            ReservoirKind::AsteroidBelt,
            asteroid_inner,
            asteroid_outer,
            2_500.0,
            1.0,
            5.0e5,
            Composition { silicates: 0.55, carbonaceous: 0.25, water_ice: 0.05, metals: 0.15 },
        ),
        region(
            "classical-icy-reservoir",
            ReservoirKind::ClassicalKuiperBelt,
            kuiper_inner,
            kuiper_outer,
            1_200.0,
            10.0,
            1.0e6,
            Composition { silicates: 0.20, carbonaceous: 0.10, water_ice: 0.60, metals: 0.10 },
        ),
        region(
            "scattered-icy-reservoir",
            ReservoirKind::ScatteredDisk,
            kuiper_outer,
            scattered_outer,
            1_000.0,
            10.0,
            5.0e5,
            Composition { silicates: 0.20, carbonaceous: 0.10, water_ice: 0.60, metals: 0.10 },
        ),
        region(
            "detached-comet-reservoir",
            ReservoirKind::DetachedCometReservoir,
            scattered_outer,
            detached_outer,
            800.0,
            10.0,
            1.0e6,
            Composition { silicates: 0.10, carbonaceous: 0.05, water_ice: 0.75, metals: 0.10 },
        ),
    ];

    let request = FormationRequest {
        schema_version: PSFE_SCHEMA_VERSION,
        seed: seed.into(),
        model_version: "psfe-single-cloud-star-small-body-statistics-v1".into(),
        star: StellarInput {
            id: star.id.clone(),
            mass_kg: star.stellar_mass_kg,
            radius_m: star.stellar_radius_m,
            luminosity_w: star.stellar_luminosity_w,
            metallicity_solar: star.metallicity_solar,
        },
        disk: DiskInput {
            id: format!("{}-circumstellar-disk", star.id),
            mass_kg: star.initial_disk_mass_kg,
            inner_radius_m: inner_radius,
            outer_radius_m: outer_radius,
            characteristic_radius_m: characteristic_radius,
            metallicity_dex: star.metallicity_solar.log10(),
            alpha_viscosity: 1.0e-4,
            gas_to_dust_ratio: 100.0,
            dust_stokes_number: Some(0.003),
            photoevaporation_rate_kg_per_second: 1.0e-10 * SOLAR_MASS_KG / YEAR_SECONDS,
        },
        scenario: ScenarioInput {
            id: "single-cloud-star-system-evolution".into(),
            disk_lifetime_seconds: 2.0e6 * YEAR_SECONDS,
            solid_growth_duration_seconds: 5.0e5 * YEAR_SECONDS,
            embryo_accretion_duration_seconds: 2.5e6 * YEAR_SECONDS,
            endpoint_age_seconds: 5.0e9 * YEAR_SECONDS,
            encounter_integration_seconds: 1.0e8,
            maximum_embryos: 48,
        },
        impact_events: Vec::new(),
        small_body_regions: regions,
        collision_radii_m: Default::default(),
        collision_impact_settings: Vec::new(),
        satellite_lifecycle: None,
        solvers: SolverSettings::default(),
    };

    let result = run_formation_pipeline(&request)
        .expect("the single-star planetary-system and small-body pipeline must complete");
    assert!(result.completed, "PSFE must finalize the generated stellar system");
    assert!(result.diagnostics.iter().any(|item| item.stage == FormationStage::SmallBodyReservoirs),
        "the run must execute the small-body-reservoir stage");

    let final_system = result.final_system.as_ref()
        .expect("the run must return the final stellar system");
    let satellite_systems = final_system.get("satelliteSystems")
        .and_then(serde_json::Value::as_object)
        .expect("the final system must include circumplanetary satellite statistics");
    let cpd_planets = satellite_systems.get("planets")
        .and_then(serde_json::Value::as_array)
        .expect("satellite statistics must include per-planet results");
    let reported_satellite_count = satellite_systems.get("satelliteCount")
        .and_then(serde_json::Value::as_u64)
        .expect("satellite statistics must report the total moon count") as usize;
    let actual_satellite_count: usize = cpd_planets.iter()
        .map(|planet| planet.get("satellites").and_then(serde_json::Value::as_array)
            .map_or(0, |satellites| satellites.len()))
        .sum();
    assert_eq!(reported_satellite_count, actual_satellite_count,
        "system moon count must equal the sum of physically formed per-planet satellites");
    let formed_satellite_mass_kg = cpd_planets.iter()
        .flat_map(|planet| planet.get("satellites").and_then(serde_json::Value::as_array)
            .into_iter().flatten())
        .map(|moon| moon.get("massKg").and_then(serde_json::Value::as_f64).unwrap_or(0.0))
        .sum::<f64>();
    let reported_satellite_mass_kg = satellite_systems.get("totalSatelliteMassKg")
        .and_then(serde_json::Value::as_f64)
        .expect("satellite statistics must report formed moon mass");
    assert!((formed_satellite_mass_kg - reported_satellite_mass_kg).abs()
        <= reported_satellite_mass_kg.abs().max(1.0) * 1.0e-10,
        "formed moon masses must close against the system satellite ledger");
    for planet in cpd_planets {
        if let Some(formation) = planet.get("formation").and_then(serde_json::Value::as_object) {
            let roche = formation.get("fluidRocheLimitM").and_then(serde_json::Value::as_f64)
                .expect("satellite formation must report its Roche limit");
            let stable_outer = formation.get("stableOuterRadiusM").and_then(serde_json::Value::as_f64)
                .expect("satellite formation must report its stable Hill boundary");
            for moon in planet.get("satellites").and_then(serde_json::Value::as_array)
                .into_iter().flatten() {
                let axis = moon.get("semiMajorAxisM").and_then(serde_json::Value::as_f64)
                    .expect("every formed moon must report its orbit");
                assert!(axis > roche && axis <= stable_outer,
                    "every formed moon must orbit outside Roche and inside the stable Hill region");
                assert!(moon.get("massKg").and_then(serde_json::Value::as_f64).unwrap_or(0.0) > 0.0,
                    "every exported moon must have positive physical mass");
            }
        }
    }
    let satellite_formation_summary = json!({
        "planetCountWithCircumplanetaryResults": cpd_planets.len(),
        "reportedSatelliteCount": reported_satellite_count,
        "actualSatelliteCount": actual_satellite_count,
        "formedSatelliteMassKg": formed_satellite_mass_kg,
        "capturedSolidMassKg": satellite_systems.get("totalCapturedSolidMassKg"),
        "initialCircumstellarSolidMassKg": satellite_systems.get("initialCircumstellarSolidMassKg"),
        "remainingCircumstellarSolidMassKg": satellite_systems.get("remainingCircumstellarSolidMassKg"),
        "solidMassConservationErrorKg": satellite_systems.get("solidMassConservationErrorKg"),
        "perPlanet": cpd_planets.iter().map(|planet| json!({
            "parentId": planet.get("parentId"),
            "status": planet.get("status"),
            "satelliteCount": planet.get("satelliteCount"),
            "capturedSolidMassKg": planet.get("capturedSolidMassKg"),
            "satellites": planet.get("satellites")
        })).collect::<Vec<_>>()
    });
    let small_bodies = final_system.get("smallBodyReservoirs")
        .and_then(serde_json::Value::as_object)
        .expect("the final system must include small-body population statistics");
    let reservoirs = small_bodies.get("reservoirs")
        .and_then(serde_json::Value::as_array)
        .expect("small-body output must include reservoir records");

    let expected_count = |kind: &str| -> f64 {
        reservoirs.iter()
            .filter(|reservoir| reservoir.get("kind").and_then(serde_json::Value::as_str) == Some(kind))
            .filter_map(|reservoir| reservoir.get("expectedObjectCount").and_then(serde_json::Value::as_f64))
            .sum()
    };
    let asteroid_count = expected_count("asteroid-belt");
    let kuiper_count = expected_count("classical-kuiper-belt");
    let scattered_count = expected_count("scattered-disk");
    let detached_count = expected_count("detached-comet-reservoir");
    let total_count = asteroid_count + kuiper_count + scattered_count + detached_count;
    let comet_reservoir_count = scattered_count + detached_count;
    let mass_error = small_bodies.get("massConservationErrorKg")
        .and_then(serde_json::Value::as_f64)
        .expect("small-body output must report mass-conservation error");
    let initial_residual_mass = small_bodies.get("initialResidualDiskMassKg")
        .and_then(serde_json::Value::as_f64)
        .unwrap_or(0.0);

    let report = json!({
        "test": "single-star-from-cloud-with-small-body-statistics",
        "engine": "rust-psfe",
        "seed": seed,
        "formedStar": star,
        "parentMolecularCloud": {
            "massSolar": parent_cloud_mass_kg / SOLAR_MASS_KG,
            "radiusParsecs": parent_cloud_radius_m / PARSEC_M,
            "meanDensityKgM3": star.parent_cloud_mean_density_kg_m3,
            "meanH2NumberDensityPerCm3": star.parent_cloud_mean_h2_number_density_per_m3.map(|n| n / 1.0e6),
            "jeansMassSolar": star.parent_cloud_jeans_mass_kg.map(|m| m / SOLAR_MASS_KG),
            "massToJeansRatio": star.parent_cloud_mass_to_jeans_ratio,
            "selectedCoreMassSolar": star.core_mass_kg / SOLAR_MASS_KG
        },
        "circumstellarDisk": {
            "massKg": request.disk.mass_kg,
            "innerRadiusAu": request.disk.inner_radius_m / AU_M,
            "characteristicRadiusAu": request.disk.characteristic_radius_m / AU_M,
            "outerRadiusAu": request.disk.outer_radius_m / AU_M
        },
        "system": final_system,
        "satelliteFormationSummary": satellite_formation_summary,
        "smallBodyPopulationSummary": {
            "asteroidExpectedObjectCount": asteroid_count,
            "classicalKuiperExpectedObjectCount": kuiper_count,
            "scatteredDiskExpectedObjectCount": scattered_count,
            "detachedCometExpectedObjectCount": detached_count,
            "cometReservoirExpectedObjectCount": comet_reservoir_count,
            "totalExpectedObjectCount": total_count,
            "initialResidualDiskMassKg": initial_residual_mass,
            "massConservationErrorKg": mass_error
        },
        "interpretation": {
            "countType": "statistical expected counts; not individually generated N-body objects",
            "retentionAssumption": "100% of dynamically stable mass retained in configured reservoirs",
            "sizeLaw": "differential power law exponent 3.5; radii 1 m to 1000 km depending on reservoir",
            "radialZones": "rocky reservoir scaled to the stellar snow line; outer icy/comet reservoirs scaled to the generated disk edge"
        },
        "caveats": [
            "The parent cloud is represented by its 10 pc radius and 10,000 solar-mass global properties; one dense prestellar core is sampled inside it, while full cloud-scale turbulence, magnetic fields and fragmentation are not simulated.",
            "Small-body counts depend on the explicit minimum/maximum body radii, size-law exponent and retention assumption.",
            "The reservoir model uses post-solid-accretion residual disk mass and planetary chaotic-zone clearing, but is not a multi-billion-year small-body N-body integration.",
            "The reported counts are statistical expectations, not individually tracked asteroid/comet identities and orbits."
        ]
    });
    println!("PSFE_SINGLE_STAR_SMALL_BODY_REPORT={report}");

    assert_eq!(reservoirs.len(), 4);
    assert!(total_count.is_finite() && total_count >= 0.0);
    assert!(mass_error.abs() <= initial_residual_mass.abs().max(1.0) * 1.0e-9);
}
