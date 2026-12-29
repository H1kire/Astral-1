//! Release-gate acceptance tests for the precomputed stellar-evolution model.
//! These tests exercise the public Rust API consumed by the PSFE pipeline.

use psfe_core::stellar_tracks::{
    evolve_stellar_track, StellarTrackEventKind, StellarTrackInput, StellarTrackRemnant,
    StellarTrackStage,
};

const M_SUN: f64 = 1.98847e30;
const YEAR: f64 = 365.25 * 86_400.0;
const GYR: f64 = 1.0e9 * YEAR;

fn input(id: &str, mass_solar: f64, age_gyr: f64, metallicity_solar: f64) -> StellarTrackInput {
    StellarTrackInput {
        id: id.to_owned(),
        initial_mass_kg: mass_solar * M_SUN,
        age_seconds: age_gyr * GYR,
        metallicity_solar: Some(metallicity_solar),
        neutron_star_birth_period_seconds: None,
        neutron_star_surface_field_tesla: None,
    }
}

fn assert_positive_finite(value: f64, label: &str) {
    assert!(value.is_finite() && value > 0.0, "{label}: {value}");
}

fn assert_mass_ledger(track: &psfe_core::stellar_tracks::StellarTrackSnapshot) {
    let residual = track.initial_mass_kg + track.engulfed_planet_mass_kg
        - track.current_mass_kg - track.mass_lost_kg;
    assert!(residual.abs() <= track.initial_mass_kg * 1.0e-8,
        "stellar mass ledger residual {} kg for {}", residual, track.id);
}

#[test]
fn low_mass_star_reaches_white_dwarf_with_closed_mass_budget() {
    let track = evolve_stellar_track(&input("acceptance-white-dwarf", 1.0, 13.0, 1.0)).unwrap();
    assert_eq!(track.stage, StellarTrackStage::WhiteDwarf);
    assert_eq!(track.remnant, StellarTrackRemnant::WhiteDwarf);
    assert_positive_finite(track.current_mass_kg, "white dwarf mass");
    assert_positive_finite(track.luminosity_w, "white dwarf luminosity");
    assert_positive_finite(track.radius_m.unwrap(), "white dwarf radius");
    assert_mass_ledger(&track);
}

#[test]
fn massive_star_reaches_neutron_star_and_exposes_collapse_event_and_kick() {
    let track = evolve_stellar_track(&input("acceptance-neutron-star", 15.0, 13.0, 1.0)).unwrap();
    assert!(matches!(track.stage,
        StellarTrackStage::NeutronStar | StellarTrackStage::Pulsar | StellarTrackStage::Magnetar));
    assert_eq!(track.remnant, StellarTrackRemnant::NeutronStar);
    assert!(track.events.iter().any(|event|
        event.kind == StellarTrackEventKind::CoreCollapseSupernova));
    assert!(track.natal_kick_velocity_m_s.is_some());
    assert_positive_finite(track.current_mass_kg, "neutron star mass");
    assert_positive_finite(track.luminosity_w, "neutron star luminosity");
    assert_mass_ledger(&track);
}

#[test]
fn black_hole_branch_is_explicitly_excluded_from_current_game_scope() {
    // Black holes remain outside the current game scope. The model must identify
    // this branch explicitly rather than fabricate a photospheric surface.
    let track = evolve_stellar_track(&input("acceptance-high-mass", 40.0, 13.0, 1.0)).unwrap();
    assert_eq!(track.stage, StellarTrackStage::CompactRemnantExcluded);
    assert_eq!(track.remnant, StellarTrackRemnant::ExcludedCompactRemnant);
    assert!(track.radius_m.is_none());
    assert!(track.effective_temperature_k.is_none());
    assert_mass_ledger(&track);
}

#[test]
fn low_mass_dwarf_remains_on_main_sequence_at_old_age() {
    let track = evolve_stellar_track(&input("acceptance-red-dwarf", 0.3, 13.0, 1.0)).unwrap();
    assert_eq!(track.stage, StellarTrackStage::MainSequence);
    assert_positive_finite(track.radius_m.unwrap(), "red dwarf radius");
    assert_positive_finite(track.effective_temperature_k.unwrap(), "red dwarf temperature");
}

#[test]
fn representative_mass_metallicity_age_grid_has_finite_conserved_outputs() {
    let mut samples = 0usize;
    for mass in [0.08, 0.1, 0.2, 0.3, 0.5, 0.8, 1.0, 2.0, 5.0, 7.5, 12.0, 15.0, 25.0, 40.0, 100.0, 150.0] {
        for metallicity in [0.05, 0.1, 1.0, 2.0, 3.0] {
            for age_gyr in [0.0, 0.001, 0.1, 1.0, 5.0, 13.0] {
                let track = evolve_stellar_track(&input(
                    &format!("grid-{mass}-{metallicity}-{age_gyr}"),
                    mass, age_gyr, metallicity,
                )).unwrap_or_else(|error| panic!(
                    "track failed for M={mass} Z={metallicity} age={age_gyr} Gyr: {error}"
                ));
                assert_positive_finite(track.current_mass_kg, "current stellar/remnant mass");
                assert_positive_finite(track.luminosity_w, "luminosity");
                assert!(track.stage_progress.is_finite()
                    && (0.0..=1.0).contains(&track.stage_progress));
                assert!(track.mass_lost_kg.is_finite() && track.mass_lost_kg >= 0.0);
                assert_mass_ledger(&track);
                if let Some(radius) = track.radius_m {
                    assert_positive_finite(radius, "photospheric/remnant radius");
                    assert_positive_finite(track.effective_temperature_k.unwrap(),
                        "effective temperature");
                } else {
                    assert!(track.effective_temperature_k.is_none());
                }
                samples += 1;
            }
        }
    }
    assert_eq!(samples, 480);
    println!("PSFE stellar evolution acceptance grid: {samples} samples passed");
}
