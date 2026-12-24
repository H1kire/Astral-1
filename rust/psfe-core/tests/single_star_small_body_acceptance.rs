use psfe_core::contracts::{
    DiskInput, FormationRequest, FormationStage, ScenarioInput, SolverSettings, StellarInput,
    PSFE_SCHEMA_VERSION,
};
use psfe_core::pipeline::run_formation_pipeline;
use psfe_core::stellar_birth::form_star_from_cloud;
use psfe_core::small_bodies::{Composition, RegionInput, ReservoirKind};
use serde_json::json;

const AU_M: f64 = 1.495978707e11;
const SOLAR_MASS_KG: f64 = 1.98847e30;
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
    let seed = "astral1-single-cloud-star-small-bodies-01";
    let star = form_star_from_cloud(seed)
        .expect("the selected molecular-cloud core must form one supported star");

    let inner_radius = (5.0 * star.stellar_radius_m).max(0.01 * AU_M);
    let characteristic_radius = star.centrifugal_disk_radius_m.max(inner_radius * 2.0);
    let outer_radius = characteristic_radius * 5.0;
    let radial_span = outer_radius - inner_radius;

    // Four non-overlapping diagnostic annuli scale with this star's derived disk.
    // They are not fixed Solar-System AU boundaries or a claim of long-term N-body evolution.
    let regions = vec![
        region(
            "rocky-asteroid-reservoir",
            ReservoirKind::AsteroidBelt,
            inner_radius + 0.08 * radial_span,
            inner_radius + 0.18 * radial_span,
            2_500.0,
            1.0,
            5.0e5,
            Composition { silicates: 0.55, carbonaceous: 0.25, water_ice: 0.05, metals: 0.15 },
        ),
        region(
            "classical-icy-reservoir",
            ReservoirKind::ClassicalKuiperBelt,
            inner_radius + 0.30 * radial_span,
            inner_radius + 0.48 * radial_span,
            1_200.0,
            10.0,
            1.0e6,
            Composition { silicates: 0.20, carbonaceous: 0.10, water_ice: 0.60, metals: 0.10 },
        ),
        region(
            "scattered-icy-reservoir",
            ReservoirKind::ScatteredDisk,
            inner_radius + 0.48 * radial_span,
            inner_radius + 0.72 * radial_span,
            1_000.0,
            10.0,
            5.0e5,
            Composition { silicates: 0.20, carbonaceous: 0.10, water_ice: 0.60, metals: 0.10 },
        ),
        region(
            "detached-comet-reservoir",
            ReservoirKind::DetachedCometReservoir,
            inner_radius + 0.72 * radial_span,
            inner_radius + 0.95 * radial_span,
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
        "circumstellarDisk": {
            "massKg": request.disk.mass_kg,
            "innerRadiusAu": request.disk.inner_radius_m / AU_M,
            "characteristicRadiusAu": request.disk.characteristic_radius_m / AU_M,
            "outerRadiusAu": request.disk.outer_radius_m / AU_M
        },
        "system": final_system,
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
            "radialZones": "non-overlapping annuli scaled to this generated disk, not fixed Solar-System distances"
        },
        "caveats": [
            "The current star-birth model samples one dense prestellar core; it does not yet simulate the full parsec-scale molecular cloud, turbulence, magnetic fields or cloud fragmentation.",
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
