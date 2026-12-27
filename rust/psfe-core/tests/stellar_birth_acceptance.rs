use psfe_core::stellar_birth::form_star_from_cloud;
use serde_json::json;

#[test]
fn rust_psfe_forms_and_audits_a_star_from_seeded_cloud_conditions() {
    let seed = "astral1-star-birth-acceptance-01";
    let star = form_star_from_cloud(seed).expect("Rust PSFE must form a star from cloud conditions");

    let mass_solar = star.stellar_mass_kg / 1.98847e30;
    let radius_solar = star.stellar_radius_m / 6.957e8;
    let luminosity_solar = star.stellar_luminosity_w / 3.828e26;
    let recomputed_density = 2.8 * 1.6735575e-27 * star.cloud_h2_number_density_per_m3;
    let recomputed_jeans = (5.0 * 1.380649e-23 * star.cloud_temperature_k / (6.67430e-11 * 2.8 * 1.6735575e-27)).powf(1.5)
        * (3.0 / (4.0 * std::f64::consts::PI * recomputed_density)).sqrt();
    let recomputed_temperature = (star.stellar_luminosity_w
        / (4.0 * std::f64::consts::PI * star.stellar_radius_m.powi(2) * 5.670374419e-8)).powf(0.25);
    let recomputed_free_fall = (3.0 * std::f64::consts::PI
        / (32.0 * 6.67430e-11 * recomputed_density)).sqrt();
    let report = json!({
        "test": "01-independent-star-formation",
        "engine": "rust",
        "seed": seed,
        "result": "formed",
        "star": star,
        "derivedChecks": {
            "stellarMassSolar": mass_solar,
            "stellarRadiusSolar": radius_solar,
            "stellarLuminositySolar": luminosity_solar,
            "effectiveTemperatureFromStefanBoltzmannK": star.effective_temperature_k,
            "coreToJeansRatio": star.collapse_over_jeans_ratio,
            "independentJeansMassRecalculationKg": recomputed_jeans,
            "independentFreeFallRecalculationSeconds": recomputed_free_fall,
            "independentStefanBoltzmannTemperatureK": recomputed_temperature,
            "coreMassClosureKg": star.core_mass_residual_kg,
            "diskMassKg": star.initial_disk_mass_kg,
            "expelledEnvelopeMassKg": star.expelled_envelope_mass_kg,
            "coreMassPartitionResidualKg": star.core_mass_kg - star.stellar_mass_kg - star.initial_disk_mass_kg - star.expelled_envelope_mass_kg,
            "spectralClass": star.spectral_class
        }
    });
    println!("PSFE_STAR_BIRTH_ACCEPTANCE_REPORT={report}");

    assert!(mass_solar >= 0.08 && mass_solar <= 150.0);
    assert!(radius_solar.is_finite() && radius_solar > 0.0);
    assert!(luminosity_solar.is_finite() && luminosity_solar > 0.0);
    assert!(star.collapse_over_jeans_ratio > 1.0);
    assert!((recomputed_density / star.cloud_mass_density_kg_m3 - 1.0).abs() < 1.0e-12);
    assert!((recomputed_jeans / star.jeans_mass_kg - 1.0).abs() < 1.0e-12);
    assert!((recomputed_temperature / star.effective_temperature_k - 1.0).abs() < 1.0e-12);
    assert!((recomputed_free_fall / star.free_fall_time_seconds - 1.0).abs() < 1.0e-12);
    assert!((star.stellar_mass_kg / star.core_mass_kg - star.star_formation_efficiency).abs() < 1.0e-12);
    assert!((star.initial_disk_mass_kg / star.stellar_mass_kg - star.disk_mass_fraction).abs() < 1.0e-12);
    assert!(star.core_mass_residual_kg.abs() <= star.core_mass_kg * 1.0e-12);
    let partition_residual = star.core_mass_kg - star.stellar_mass_kg - star.initial_disk_mass_kg - star.expelled_envelope_mass_kg;
    assert!(partition_residual.abs() <= star.core_mass_kg * 1.0e-12);
    assert!(star.expelled_envelope_mass_kg > 0.0);
    assert!((star.centrifugal_disk_radius_m * 6.67430e-11 * star.stellar_mass_kg
        / star.specific_angular_momentum_m2_per_second.powi(2) - 1.0).abs() < 1.0e-12);
    assert!(star.free_fall_time_seconds > 0.0);
    assert!(star.mean_accretion_rate_kg_per_second > 0.0);
    assert!(star.initial_disk_mass_kg > 0.0);
    assert!(!star.spectral_class.is_empty());
    assert!(!star.caveats.is_empty());
}
