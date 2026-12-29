use psfe_core::stellar_tracks::{evolve_stellar_track, StellarTrackInput, StellarTrackStage};
use serde_json::json;

const M_SUN: f64 = 1.98847e30;
const GYR: f64 = 1.0e9 * 365.25 * 86400.0;

#[test]
fn stellar_track_mass_metallicity_grid_has_finite_physical_outputs() {
    let mut records = Vec::new();
    for mass in [0.3, 0.8, 1.0, 2.0, 5.0, 8.0, 15.0, 24.0, 40.0] {
        for metallicity in [0.1, 1.0, 2.0] {
            let result = evolve_stellar_track(&StellarTrackInput {
                id: format!("track-{mass}-{metallicity}"),
                initial_mass_kg: mass * M_SUN,
                age_seconds: 13.0 * GYR,
                metallicity_solar: Some(metallicity),
                neutron_star_birth_period_seconds: None,
                neutron_star_surface_field_tesla: None,
            }).expect("track should return a valid state");
            assert!(result.current_mass_kg.is_finite() && result.current_mass_kg > 0.0);
            assert!(result.luminosity_w.is_finite() && result.luminosity_w > 0.0);
            assert!(result.radius_m.is_none_or(|r| r.is_finite() && r > 0.0));
            assert!(result.stage_progress.is_finite() && (0.0..=1.0).contains(&result.stage_progress));
            records.push(json!({"massSolar":mass,"metallicitySolar":metallicity,"stage":result.stage,
                "currentMassKg":result.current_mass_kg,"luminosityW":result.luminosity_w,
                "radiusM":result.radius_m,"massLostKg":result.mass_lost_kg}));
        }
    }
    println!("PSFE_STELLAR_TRACK_GRID={}", json!({"samples":records.len(),"records":records}));
    assert!(records.len() == 27);
    assert!(matches!(evolve_stellar_track(&StellarTrackInput {
        id:"low-mass".into(), initial_mass_kg:0.3*M_SUN, age_seconds:13.0*GYR,
        metallicity_solar:Some(1.0), neutron_star_birth_period_seconds:None,
        neutron_star_surface_field_tesla:None
    }).unwrap().stage, StellarTrackStage::MainSequence));
}
