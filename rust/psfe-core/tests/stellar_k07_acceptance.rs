use psfe_core::stellar_birth::{
    form_star_for_temperature_target, StellarTemperatureTarget,
};
use serde_json::json;

#[test]
fn rust_cloud_collapse_independently_forms_a_k07_star() {
    // Approximate dwarf calibration: K0V ~ 5250 K, K1V ~ 5100 K;
    // K0.7V is interpolated to 5145 K. This is a declared tolerance band,
    // not a stellar property injected into the generated result.
    let target = StellarTemperatureTarget {
        label: "K0.7V".into(),
        effective_temperature_k: 5145.0,
        tolerance_k: 35.0,
        maximum_candidates: 100_000,
    };
    let result = form_star_for_temperature_target(
        "astral1-rust-independent-k07-cloud-search-01",
        &target,
    ).expect("Rust must find a physically admissible cloud solution for K0.7");

    let star = &result.formed_star;
    let mass_solar = star.stellar_mass_kg / 1.98847e30;
    let radius_solar = star.stellar_radius_m / 6.957e8;
    let luminosity_solar = star.stellar_luminosity_w / 3.828e26;
    let density_recalculated = 2.8 * 1.6735575e-27 * star.cloud_h2_number_density_per_m3;
    let jeans_recalculated = (5.0 * 1.380649e-23 * star.cloud_temperature_k
        / (6.67430e-11 * 2.8 * 1.6735575e-27)).powf(1.5)
        * (3.0 / (4.0 * std::f64::consts::PI * density_recalculated)).sqrt();
    let free_fall_recalculated = (3.0 * std::f64::consts::PI
        / (32.0 * 6.67430e-11 * density_recalculated)).sqrt();
    let temperature_recalculated = (star.stellar_luminosity_w
        / (4.0 * std::f64::consts::PI * star.stellar_radius_m.powi(2) * 5.670374419e-8)).powf(0.25);
    let mass_residual = star.core_mass_kg - star.stellar_mass_kg
        - star.initial_disk_mass_kg - star.expelled_envelope_mass_kg;

    let report = json!({
        "test": "02-independent-k07-star-formation",
        "engine": "rust-only",
        "typescriptReferenceUsed": false,
        "target": result.target,
        "selection": {
            "method": result.selection_method,
            "candidatesExamined": result.candidates_examined,
            "candidatesRejected": result.candidates_rejected,
            "temperatureResidualK": result.temperature_residual_k,
            "auditPassed": result.audit_passed
        },
        "formedStar": star,
        "derivedAudit": {
            "stellarMassSolar": mass_solar,
            "stellarRadiusSolar": radius_solar,
            "stellarLuminositySolar": luminosity_solar,
            "independentDensityKgM3": density_recalculated,
            "independentJeansMassKg": jeans_recalculated,
            "independentFreeFallTimeSeconds": free_fall_recalculated,
            "independentStefanBoltzmannTemperatureK": temperature_recalculated,
            "coreToJeansRatio": star.collapse_over_jeans_ratio,
            "coreMassPartitionResidualKg": mass_residual,
            "centrifugalDiskRadiusM": star.centrifugal_disk_radius_m,
            "spectralBand": star.spectral_class,
            "targetSubtype": result.target.label
        }
    });
    println!("PSFE_K07_ACCEPTANCE_REPORT={report}");

    assert!(result.audit_passed);
    assert!(result.candidates_examined > 0);
    assert!(result.temperature_residual_k.abs() <= target.tolerance_k);
    assert!((temperature_recalculated - star.effective_temperature_k).abs() < 1.0e-8);
    assert!((jeans_recalculated / star.jeans_mass_kg - 1.0).abs() < 1.0e-12);
    assert!((free_fall_recalculated / star.free_fall_time_seconds - 1.0).abs() < 1.0e-12);
    assert!((density_recalculated / star.cloud_mass_density_kg_m3 - 1.0).abs() < 1.0e-12);
    assert!(mass_solar > 0.0 && mass_solar < 1.0, "K0.7 solution should be a sub-solar dwarf in this calibration");
    assert!(radius_solar.is_finite() && radius_solar > 0.0);
    assert!(luminosity_solar.is_finite() && luminosity_solar > 0.0);
    assert!(star.collapse_over_jeans_ratio > 1.0);
    assert!(mass_residual.abs() <= star.core_mass_kg * 1.0e-12);
    assert!(star.initial_disk_mass_kg > 0.0 && star.expelled_envelope_mass_kg > 0.0);
    assert!((star.centrifugal_disk_radius_m * 6.67430e-11 * star.stellar_mass_kg
        / star.specific_angular_momentum_m2_per_second.powi(2) - 1.0).abs() < 1.0e-12);
    assert!(star.spectral_class.starts_with('K'));
}

#[test]
fn targeted_solver_rejects_an_unreachable_temperature_window() {
    let impossible = StellarTemperatureTarget {
        label: "unphysical-target".into(),
        effective_temperature_k: 1.0e9,
        tolerance_k: 1.0,
        maximum_candidates: 64,
    };
    let error = form_star_for_temperature_target("k07-negative-control", &impossible)
        .expect_err("solver must not relabel an unrelated star as the requested target");
    assert!(error.contains("No cloud solution reached target"));
}
