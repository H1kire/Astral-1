use psfe_core::stellar_birth::form_star_from_cloud;
use serde_json::json;

#[test]
fn rust_psfe_forms_and_audits_a_star_from_seeded_cloud_conditions() {
    let seed = "astral1-star-birth-acceptance-01";
    let star = form_star_from_cloud(seed).expect("Rust PSFE must form a star from cloud conditions");

    let mass_solar = star.stellar_mass_kg / 1.98847e30;
    let radius_solar = star.stellar_radius_m / 6.957e8;
    let luminosity_solar = star.stellar_luminosity_w / 3.828e26;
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
            "coreMassClosureKg": star.core_mass_residual_kg,
            "spectralClass": star.spectral_class
        }
    });
    println!("PSFE_STAR_BIRTH_ACCEPTANCE_REPORT={report}");

    assert!(mass_solar >= 0.08 && mass_solar <= 150.0);
    assert!(radius_solar.is_finite() && radius_solar > 0.0);
    assert!(luminosity_solar.is_finite() && luminosity_solar > 0.0);
    assert!(star.collapse_over_jeans_ratio > 1.0);
    assert!(star.core_mass_residual_kg.abs() <= star.core_mass_kg * 1.0e-12);
    assert!(star.free_fall_time_seconds > 0.0);
    assert!(star.mean_accretion_rate_kg_per_second > 0.0);
    assert!(star.initial_disk_mass_kg > 0.0);
    assert!(!star.spectral_class.is_empty());
    assert!(!star.caveats.is_empty());
}
