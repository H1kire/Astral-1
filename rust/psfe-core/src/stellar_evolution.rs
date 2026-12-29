//! PSFE stellar endpoint evolution (ported from TypeScript stage 9D).
//!
//! This is the same bounded population prescription as the TypeScript reference,
//! not a detailed stellar-track or hydrodynamics solver.

use serde::{Deserialize, Serialize};

const SOLAR_MASS_KG: f64 = 1.98847e30;
const SOLAR_RADIUS_M: f64 = 695_700_000.0;
const SOLAR_LUMINOSITY_W: f64 = 3.828e26;
const SOLAR_TEMPERATURE_K: f64 = 5772.0;
const YEAR_SECONDS: f64 = 365.25 * 24.0 * 60.0 * 60.0;
const GYR_SECONDS: f64 = 1.0e9 * YEAR_SECONDS;
const CHANDRASEKHAR_MASS_SOLAR: f64 = 1.44;
const STEFAN_BOLTZMANN: f64 = 5.670374419e-8;
const GRAVITATIONAL_CONSTANT: f64 = 6.6743e-11;
const SPEED_OF_LIGHT: f64 = 299_792_458.0;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum StellarEndpointState {
    MainSequence,
    Subgiant,
    Giant,
    Supergiant,
    WhiteDwarf,
    NeutronStar,
    BlackHole,
    CompactRemnantExcluded,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum StellarMassLossRegime {
    None,
    Adiabatic,
    Impulsive,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum StellarRemnant {
    None,
    WhiteDwarf,
    NeutronStar,
    BlackHole,
    ExcludedCompactRemnant,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StellarEvolutionInput {
    pub id: String,
    pub initial_mass_kg: f64,
    pub initial_age_seconds: f64,
    pub endpoint_age_seconds: f64,
    pub metallicity_solar: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StellarEvolutionSnapshot {
    pub id: String,
    pub initial_mass_kg: f64,
    pub final_mass_kg: f64,
    pub initial_radius_m: f64,
    pub final_radius_m: f64,
    pub initial_luminosity_w: f64,
    pub final_luminosity_w: f64,
    pub initial_effective_temperature_k: f64,
    pub final_effective_temperature_k: f64,
    pub initial_age_seconds: f64,
    pub final_age_seconds: f64,
    pub metallicity_solar: f64,
    pub main_sequence_lifetime_seconds: f64,
    pub time_since_main_sequence_seconds: f64,
    pub mass_lost_kg: f64,
    pub mass_loss_regime: StellarMassLossRegime,
    pub initial_state: StellarEndpointState,
    pub final_state: StellarEndpointState,
    pub remnant: StellarRemnant,
    pub adiabatic_orbit_expansion_factor: Option<f64>,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

fn non_negative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{name} must be finite and non-negative."));
    }
    Ok(())
}

fn clamp(value: f64, lower: f64, upper: f64) -> f64 {
    value.max(lower).min(upper)
}

fn main_sequence_luminosity_solar(mass_solar: f64, metallicity_solar: f64) -> f64 {
    let metallicity_correction = metallicity_solar.powf(-0.08);
    if mass_solar < 0.43 {
        0.23 * mass_solar.powf(2.3) * metallicity_correction
    } else if mass_solar < 2.0 {
        mass_solar.powi(4) * metallicity_correction
    } else if mass_solar < 20.0 {
        1.5 * mass_solar.powf(3.5) * metallicity_correction
    } else {
        32_000.0 * mass_solar * metallicity_correction
    }
}

fn main_sequence_radius_solar(mass_solar: f64) -> f64 {
    if mass_solar < 1.0 {
        mass_solar.powf(0.8)
    } else if mass_solar < 10.0 {
        mass_solar.powf(0.57)
    } else {
        1.33 * mass_solar.powf(0.55)
    }
}

fn effective_temperature(luminosity_w: f64, radius_m: f64) -> f64 {
    (luminosity_w / (4.0 * std::f64::consts::PI * radius_m.powi(2) * STEFAN_BOLTZMANN))
        .powf(0.25)
}

fn white_dwarf_radius_m(mass_kg: f64) -> f64 {
    let mass_solar = mass_kg / SOLAR_MASS_KG;
    let ratio = clamp(mass_solar / CHANDRASEKHAR_MASS_SOLAR, 1.0e-6, 0.999_999);
    0.0112 * SOLAR_RADIUS_M
        * ((1.0 / ratio).powf(2.0 / 3.0) - ratio.powf(2.0 / 3.0)).sqrt()
}

/// Evolve one isolated star to an endpoint epoch using the TS reference prescription.
pub fn evolve_star_to_endpoint(
    input: &StellarEvolutionInput,
) -> Result<StellarEvolutionSnapshot, String> {
    if input.id.trim().is_empty() {
        return Err("id must not be empty.".into());
    }
    positive(input.initial_mass_kg, "initialMassKg")?;
    non_negative(input.initial_age_seconds, "initialAgeSeconds")?;
    positive(input.endpoint_age_seconds, "endpointAgeSeconds")?;
    let metallicity_solar = input.metallicity_solar.unwrap_or(1.0);
    positive(metallicity_solar, "metallicitySolar")?;
    if !(0.05..=3.0).contains(&metallicity_solar) {
        return Err("metallicitySolar must be between 0.05 and 3.".into());
    }
    if input.endpoint_age_seconds < input.initial_age_seconds {
        return Err("endpointAgeSeconds cannot precede initialAgeSeconds.".into());
    }

    let initial_mass_solar = input.initial_mass_kg / SOLAR_MASS_KG;
    if !(0.08..=150.0).contains(&initial_mass_solar) {
        return Err("initialMassKg must correspond to a 0.08–150 solar-mass star.".into());
    }

    let initial_luminosity_w = main_sequence_luminosity_solar(initial_mass_solar, metallicity_solar)
        * SOLAR_LUMINOSITY_W;
    let initial_radius_m = main_sequence_radius_solar(initial_mass_solar) * SOLAR_RADIUS_M;
    let initial_effective_temperature_k =
        effective_temperature(initial_luminosity_w, initial_radius_m);
    let main_sequence_lifetime_seconds = 10.0
        * GYR_SECONDS
        * initial_mass_solar.powf(-2.5)
        * metallicity_solar.powf(0.12);
    let age = input.endpoint_age_seconds - input.initial_age_seconds;
    let time_since_main_sequence_seconds = (age - main_sequence_lifetime_seconds).max(0.0);

    let mut final_mass_kg = input.initial_mass_kg;
    let mut final_radius_m = initial_radius_m;
    let mut final_luminosity_w = initial_luminosity_w;
    let mut final_state = StellarEndpointState::MainSequence;
    let mut remnant = StellarRemnant::None;
    let mut mass_loss_regime = StellarMassLossRegime::None;
    let mut adiabatic_orbit_expansion_factor = Some(1.0_f64);

    if age < main_sequence_lifetime_seconds {
        // Remains on the main sequence at the requested epoch.
    } else if initial_mass_solar >= 7.0 {
        let supergiant_duration = 0.05 * main_sequence_lifetime_seconds;
        if age < main_sequence_lifetime_seconds + supergiant_duration {
            let progress = clamp(
                time_since_main_sequence_seconds / supergiant_duration,
                0.0,
                1.0,
            );
            final_state = StellarEndpointState::Supergiant;
            let radius_multiplier = 20.0 + 80.0 * progress;
            let luminosity_multiplier = 2.0 + 98.0 * progress;
            final_radius_m = initial_radius_m * radius_multiplier;
            final_luminosity_w = initial_luminosity_w * luminosity_multiplier;
            mass_loss_regime = StellarMassLossRegime::Impulsive;
            adiabatic_orbit_expansion_factor = None;
        } else if initial_mass_solar < 25.0 {
            final_state = StellarEndpointState::NeutronStar;
            remnant = StellarRemnant::NeutronStar;
            final_mass_kg = 1.4 * SOLAR_MASS_KG;
            final_radius_m = 12_000.0;
            let cooling_age = age - main_sequence_lifetime_seconds - supergiant_duration;
            final_luminosity_w = SOLAR_LUMINOSITY_W
                * 1.0e-3
                * (1.0 + cooling_age / (1.0e6 * YEAR_SECONDS)).powf(-1.2);
            mass_loss_regime = StellarMassLossRegime::Impulsive;
            adiabatic_orbit_expansion_factor = None;
        } else {
            // Compact remnants above the current neutron-star mass branch are
            // deliberately excluded; do not synthesize a black-hole object.
            final_state = StellarEndpointState::CompactRemnantExcluded;
            remnant = StellarRemnant::ExcludedCompactRemnant;
            final_mass_kg = input.initial_mass_kg;
            final_radius_m = initial_radius_m;
            final_luminosity_w = initial_luminosity_w;
            mass_loss_regime = StellarMassLossRegime::None;
            adiabatic_orbit_expansion_factor = Some(1.0);
        }
    } else {
        let subgiant_duration = 0.01 * main_sequence_lifetime_seconds;
        let giant_duration = 0.09 * main_sequence_lifetime_seconds;
        let white_dwarf_mass_kg =
            (0.109 * initial_mass_solar + 0.394) * SOLAR_MASS_KG;

        if time_since_main_sequence_seconds < subgiant_duration {
            let progress = clamp(
                time_since_main_sequence_seconds / subgiant_duration,
                0.0,
                1.0,
            );
            final_state = StellarEndpointState::Subgiant;
            final_radius_m = initial_radius_m * (1.0 + 2.0 * progress);
            final_luminosity_w = initial_luminosity_w * (1.0 + progress);
            mass_loss_regime = StellarMassLossRegime::Adiabatic;
        } else if time_since_main_sequence_seconds < subgiant_duration + giant_duration {
            let progress = clamp(
                (time_since_main_sequence_seconds - subgiant_duration) / giant_duration,
                0.0,
                1.0,
            );
            final_state = StellarEndpointState::Giant;
            final_radius_m = initial_radius_m * (3.0 + 97.0 * progress);
            final_luminosity_w = initial_luminosity_w * (2.0 + 198.0 * progress);
            let mass_loss_progress = progress * progress;
            final_mass_kg = input.initial_mass_kg
                - (input.initial_mass_kg - white_dwarf_mass_kg) * mass_loss_progress;
            mass_loss_regime = StellarMassLossRegime::Adiabatic;
        } else {
            final_state = StellarEndpointState::WhiteDwarf;
            remnant = StellarRemnant::WhiteDwarf;
            final_mass_kg = white_dwarf_mass_kg;
            final_radius_m = white_dwarf_radius_m(final_mass_kg);
            let cooling_age = time_since_main_sequence_seconds
                - subgiant_duration
                - giant_duration;
            final_luminosity_w = SOLAR_LUMINOSITY_W
                * 0.01
                * (1.0 + cooling_age / (100.0e6 * YEAR_SECONDS)).powf(-1.2);
            mass_loss_regime = StellarMassLossRegime::Adiabatic;
        }
        if mass_loss_regime == StellarMassLossRegime::Adiabatic {
            adiabatic_orbit_expansion_factor = Some(input.initial_mass_kg / final_mass_kg);
        }
    }

    if final_mass_kg > input.initial_mass_kg {
        return Err("The stellar endpoint prescription cannot increase stellar mass.".into());
    }
    let final_effective_temperature_k = effective_temperature(final_luminosity_w, final_radius_m);
    let values = [
        final_mass_kg,
        final_radius_m,
        final_luminosity_w,
        initial_effective_temperature_k,
        final_effective_temperature_k,
        main_sequence_lifetime_seconds,
    ];
    if values.iter().any(|value| !value.is_finite() || *value <= 0.0)
        || !time_since_main_sequence_seconds.is_finite()
        || time_since_main_sequence_seconds < 0.0
    {
        return Err("Stellar evolution produced a non-finite or invalid physical value.".into());
    }

    Ok(StellarEvolutionSnapshot {
        id: input.id.clone(),
        initial_mass_kg: input.initial_mass_kg,
        final_mass_kg,
        initial_radius_m,
        final_radius_m,
        initial_luminosity_w,
        final_luminosity_w,
        initial_effective_temperature_k,
        final_effective_temperature_k,
        initial_age_seconds: input.initial_age_seconds,
        final_age_seconds: input.endpoint_age_seconds,
        metallicity_solar,
        main_sequence_lifetime_seconds,
        time_since_main_sequence_seconds,
        mass_lost_kg: input.initial_mass_kg - final_mass_kg,
        mass_loss_regime,
        initial_state: StellarEndpointState::MainSequence,
        final_state,
        remnant,
        adiabatic_orbit_expansion_factor,
        caveats: vec![
            "Main-sequence luminosity, radius and lifetime use broad mass-metallicity power-law fits, not a calibrated stellar-evolution track library.".into(),
            "Subgiant and giant durations, luminosity/radius expansion and giant-branch mass loss are parameterized phase approximations.".into(),
            "White-dwarf masses use a simple initial-final mass relation; cooling luminosity and radius are approximate.".into(),
            "Core-collapse neutron stars use a representative mass/radius; higher-mass compact remnants are explicitly excluded rather than modelled as black holes.".into(),
            "Low/intermediate-mass isotropic winds are treated as adiabatic for planetary orbits. Core-collapse mass loss is treated as impulsive; natal kicks are not modeled.".into(),
            "The model assumes a single isolated star and does not include rotation, magnetic braking, binary mass transfer, mergers or detailed composition-dependent tracks.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(mass_solar: f64, endpoint_gyr: f64) -> StellarEvolutionInput {
        StellarEvolutionInput {
            id: "test-star".into(),
            initial_mass_kg: mass_solar * SOLAR_MASS_KG,
            initial_age_seconds: 0.0,
            endpoint_age_seconds: endpoint_gyr * GYR_SECONDS,
            metallicity_solar: None,
        }
    }

    #[test]
    fn solar_mass_star_becomes_a_white_dwarf_at_thirteen_gyr() {
        let result = evolve_star_to_endpoint(&input(1.0, 13.0)).unwrap();
        assert_eq!(result.final_state, StellarEndpointState::WhiteDwarf);
        assert_eq!(result.remnant, StellarRemnant::WhiteDwarf);
        assert!(result.final_mass_kg < result.initial_mass_kg);
        assert!(result.adiabatic_orbit_expansion_factor.unwrap() > 1.0);
        assert!(result.final_radius_m < result.initial_radius_m);
        assert!((result.final_mass_kg / SOLAR_MASS_KG - 0.503).abs() < 1.0e-12);
    }

    #[test]
    fn low_mass_red_dwarf_remains_on_main_sequence() {
        let result = evolve_star_to_endpoint(&input(0.3, 13.0)).unwrap();
        assert_eq!(result.final_state, StellarEndpointState::MainSequence);
        assert_eq!(result.final_mass_kg, result.initial_mass_kg);
        assert_eq!(result.mass_loss_regime, StellarMassLossRegime::None);
    }

    #[test]
    fn massive_stars_enter_supergiant_and_remnant_phases() {
        let mut supergiant_input = input(15.0, 0.0);
        let lifetime = 10.0 * GYR_SECONDS * 15.0_f64.powf(-2.5);
        supergiant_input.endpoint_age_seconds = lifetime + 0.025 * lifetime;
        let supergiant = evolve_star_to_endpoint(&supergiant_input).unwrap();
        assert_eq!(supergiant.final_state, StellarEndpointState::Supergiant);
        assert_eq!(supergiant.mass_loss_regime, StellarMassLossRegime::Impulsive);
        assert!(supergiant.adiabatic_orbit_expansion_factor.is_none());

        let neutron_star = evolve_star_to_endpoint(&input(15.0, 13.0)).unwrap();
        assert_eq!(neutron_star.final_state, StellarEndpointState::NeutronStar);
        assert_eq!(neutron_star.remnant, StellarRemnant::NeutronStar);
        assert_eq!(neutron_star.final_mass_kg / SOLAR_MASS_KG, 1.4);
        assert!(neutron_star.adiabatic_orbit_expansion_factor.is_none());

        let black_hole = evolve_star_to_endpoint(&input(30.0, 13.0)).unwrap();
        assert_eq!(black_hole.final_state, StellarEndpointState::CompactRemnantExcluded);
        assert_eq!(black_hole.remnant, StellarRemnant::ExcludedCompactRemnant);
        assert_eq!(black_hole.final_mass_kg, black_hole.initial_mass_kg);
        assert_eq!(black_hole.mass_loss_regime, StellarMassLossRegime::None);
    }

    #[test]
    fn resolves_subgiant_and_giant_phases_and_adiabatic_expansion() {
        let lifetime = 10.0 * GYR_SECONDS;
        let mut subgiant_input = input(1.0, 0.0);
        subgiant_input.endpoint_age_seconds = lifetime + 0.005 * lifetime;
        let subgiant = evolve_star_to_endpoint(&subgiant_input).unwrap();
        assert_eq!(subgiant.final_state, StellarEndpointState::Subgiant);
        assert!(subgiant.final_radius_m > subgiant.initial_radius_m);

        let mut giant_input = input(1.0, 0.0);
        giant_input.endpoint_age_seconds = lifetime + 0.01 * lifetime + 0.045 * lifetime;
        let giant = evolve_star_to_endpoint(&giant_input).unwrap();
        assert_eq!(giant.final_state, StellarEndpointState::Giant);
        assert!(giant.final_mass_kg < giant.initial_mass_kg);
        assert!(giant.adiabatic_orbit_expansion_factor.unwrap() > 1.0);
    }

    #[test]
    fn validates_mass_epoch_and_metallicity_ranges() {
        let mut too_small = input(0.05, 13.0);
        assert!(evolve_star_to_endpoint(&too_small).is_err());
        too_small.initial_mass_kg = SOLAR_MASS_KG;
        too_small.initial_age_seconds = 2.0 * GYR_SECONDS;
        too_small.endpoint_age_seconds = GYR_SECONDS;
        assert!(evolve_star_to_endpoint(&too_small).is_err());
        too_small.initial_age_seconds = 0.0;
        too_small.endpoint_age_seconds = 13.0 * GYR_SECONDS;
        too_small.metallicity_solar = Some(0.01);
        assert!(evolve_star_to_endpoint(&too_small).is_err());
    }

    #[test]
    fn serializes_ts_compatible_kebab_case_states_and_camel_case_fields() {
        let result = evolve_star_to_endpoint(&input(1.0, 13.0)).unwrap();
        let json = serde_json::to_value(result).unwrap();
        assert_eq!(json["finalState"], "white-dwarf");
        assert_eq!(json["massLossRegime"], "adiabatic");
        assert_eq!(json["initialState"], "main-sequence");
        assert!(json.get("finalMassKg").is_some());
        assert!(json.get("adiabaticOrbitExpansionFactor").is_some());
    }
}
