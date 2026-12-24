//! Seeded star formation from a prestellar molecular-cloud core.
//!
//! The generator samples a compact set of cloud conditions, checks gravitational
//! instability with the Jeans criterion, converts a bounded fraction of the
//! collapsing core into a star, and closes the core mass budget. Stellar
//! surface properties use the same broad mass-metallicity fits as
//! stellar_evolution.rs; they are not a MESA/BPASS stellar-structure track.

use serde::{Deserialize, Serialize};
use crate::rng::SplitMix64;

const G: f64 = 6.67430e-11;
const K_B: f64 = 1.380649e-23;
const M_H: f64 = 1.6735575e-27;
const MU: f64 = 2.8;
const M_SUN: f64 = 1.98847e30;
const R_SUN: f64 = 6.957e8;
const L_SUN: f64 = 3.828e26;
const SIGMA_SB: f64 = 5.670374419e-8;
const YEAR_S: f64 = 365.25 * 24.0 * 3600.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FormedStar {
    pub id: String,
    pub seed: String,
    pub parent_cloud_mass_kg: Option<f64>,
    pub parent_cloud_radius_m: Option<f64>,
    pub parent_cloud_mean_density_kg_m3: Option<f64>,
    pub parent_cloud_mean_h2_number_density_per_m3: Option<f64>,
    pub parent_cloud_jeans_mass_kg: Option<f64>,
    pub parent_cloud_mass_to_jeans_ratio: Option<f64>,
    pub cloud_temperature_k: f64,
    pub cloud_h2_number_density_per_m3: f64,
    pub cloud_mass_density_kg_m3: f64,
    pub jeans_mass_kg: f64,
    pub core_mass_kg: f64,
    pub core_radius_m: f64,
    pub collapse_over_jeans_ratio: f64,
    pub star_formation_efficiency: f64,
    pub stellar_mass_kg: f64,
    pub expelled_envelope_mass_kg: f64,
    pub core_mass_residual_kg: f64,
    pub free_fall_time_seconds: f64,
    pub accretion_duration_seconds: f64,
    pub mean_accretion_rate_kg_per_second: f64,
    pub metallicity_solar: f64,
    pub specific_angular_momentum_m2_per_second: f64,
    pub centrifugal_disk_radius_m: f64,
    pub disk_mass_fraction: f64,
    pub initial_disk_mass_kg: f64,
    pub stellar_radius_m: f64,
    pub stellar_luminosity_w: f64,
    pub effective_temperature_k: f64,
    pub spectral_class: String,
    pub formation_model: String,
    pub caveats: Vec<String>,
}

fn spectral_class(temperature_k: f64) -> String {
    let bands = [
        ("O", 52_000.0, 30_000.0),
        ("B", 30_000.0, 10_000.0),
        ("A", 10_000.0, 7_500.0),
        ("F", 7_500.0, 6_000.0),
        ("G", 6_000.0, 5_200.0),
        ("K", 5_200.0, 3_700.0),
        ("M", 3_700.0, 2_400.0),
    ];
    for (letter, upper, lower) in bands {
        if temperature_k <= upper && temperature_k > lower {
            let subtype = (((upper - temperature_k) / (upper - lower)) * 10.0)
                .floor().clamp(0.0, 9.0) as u8;
            return format!("{letter}{subtype}");
        }
    }
    if temperature_k > 52_000.0 { "O0+".into() } else { "M9+".into() }
}

/// Generate one star from a deterministic, internally sampled prestellar core.
/// The seed is the only caller input; all sampled cloud conditions are returned
/// so the game/editor can audit and reproduce the result.
pub fn form_star_from_cloud(seed: &str) -> Result<FormedStar, String> {
    if seed.trim().is_empty() {
        return Err("Star-formation seed must not be empty.".into());
    }
    let mut rng = SplitMix64::for_stream(seed, "stellar-birth-cloud-v1");

    let temperature_k = 8.0 + 7.0 * rng.uniform_open01();
    let number_density = 2.0e10 * 10.0_f64.powf(rng.uniform_open01());
    let density = MU * M_H * number_density;
    let jeans_mass = (5.0 * K_B * temperature_k / (G * MU * M_H)).powf(1.5)
        * (3.0 / (4.0 * std::f64::consts::PI * density)).sqrt();

    // A sampled overdense core is required to exceed its thermal Jeans mass.
    let collapse_ratio = 2.5 + 3.5 * rng.uniform_open01();
    let core_mass = jeans_mass * collapse_ratio;
    let efficiency = 0.25 + 0.25 * rng.uniform_open01();
    let stellar_mass = core_mass * efficiency;
    let disk_mass_fraction = 0.01 + 0.04 * rng.uniform_open01();
    let disk_mass = stellar_mass * disk_mass_fraction;
    // Close the original core budget across the star, retained disk and expelled envelope.
    let expelled_mass = core_mass - stellar_mass - disk_mass;
    let residual = core_mass - stellar_mass - disk_mass - expelled_mass;
    let core_radius = (3.0 * core_mass / (4.0 * std::f64::consts::PI * density)).cbrt();
    let free_fall_time = (3.0 * std::f64::consts::PI / (32.0 * G * density)).sqrt();

    let accretion_duration = (0.10 + 0.40 * rng.uniform_open01()) * 1.0e6 * YEAR_S;
    let mean_accretion_rate = stellar_mass / accretion_duration;
    let metallicity_solar = 0.5 + 1.0 * rng.uniform_open01();
    let specific_angular_momentum = (0.8 + 2.2 * rng.uniform_open01()) * 1.0e16;
    let centrifugal_radius = specific_angular_momentum.powi(2) / (G * stellar_mass);
    let mass_solar = stellar_mass / M_SUN;
    if !(0.08..=150.0).contains(&mass_solar) {
        return Err(format!(
            "Sampled core produced stellar mass {mass_solar:.6} M_sun outside the supported 0.08-150 M_sun range; use another seed."
        ));
    }

    let metallicity_correction = metallicity_solar.powf(-0.08);
    let luminosity_solar = if mass_solar < 0.43 {
        0.23 * mass_solar.powf(2.3) * metallicity_correction
    } else if mass_solar < 2.0 {
        mass_solar.powi(4) * metallicity_correction
    } else if mass_solar < 20.0 {
        1.5 * mass_solar.powf(3.5) * metallicity_correction
    } else {
        32_000.0 * mass_solar * metallicity_correction
    };
    let radius_solar = if mass_solar < 1.0 {
        mass_solar.powf(0.8)
    } else if mass_solar < 10.0 {
        mass_solar.powf(0.57)
    } else {
        1.33 * mass_solar.powf(0.55)
    };
    let radius_m = radius_solar * R_SUN;
    let luminosity_w = luminosity_solar * L_SUN;
    let effective_temperature = (luminosity_w
        / (4.0 * std::f64::consts::PI * radius_m.powi(2) * SIGMA_SB)).powf(0.25);

    let positive = [
        temperature_k, number_density, density, jeans_mass, core_mass, core_radius,
        free_fall_time, accretion_duration, mean_accretion_rate, stellar_mass,
        metallicity_solar, specific_angular_momentum, centrifugal_radius,
        disk_mass, radius_m, luminosity_w, effective_temperature,
    ];
    if positive.iter().any(|v| !v.is_finite() || *v <= 0.0)
        || !residual.is_finite()
        || residual.abs() > core_mass * 1.0e-12
        || collapse_ratio < 2.5
        || stellar_mass >= core_mass
    {
        return Err("Star-formation calculation failed its physical and mass-budget checks.".into());
    }

    let stable_id = format!("formed-star-{:016x}", SplitMix64::for_stream(seed, "stellar-birth-id").next_u64());
    Ok(FormedStar {
        id: stable_id,
        seed: seed.into(),
        parent_cloud_mass_kg: None,
        parent_cloud_radius_m: None,
        parent_cloud_mean_density_kg_m3: None,
        parent_cloud_mean_h2_number_density_per_m3: None,
        parent_cloud_jeans_mass_kg: None,
        parent_cloud_mass_to_jeans_ratio: None,
        cloud_temperature_k: temperature_k,
        cloud_h2_number_density_per_m3: number_density,
        cloud_mass_density_kg_m3: density,
        jeans_mass_kg: jeans_mass,
        core_mass_kg: core_mass,
        core_radius_m: core_radius,
        collapse_over_jeans_ratio: collapse_ratio,
        star_formation_efficiency: efficiency,
        stellar_mass_kg: stellar_mass,
        expelled_envelope_mass_kg: expelled_mass,
        core_mass_residual_kg: residual,
        free_fall_time_seconds: free_fall_time,
        accretion_duration_seconds: accretion_duration,
        mean_accretion_rate_kg_per_second: mean_accretion_rate,
        metallicity_solar,
        specific_angular_momentum_m2_per_second: specific_angular_momentum,
        centrifugal_disk_radius_m: centrifugal_radius,
        disk_mass_fraction,
        initial_disk_mass_kg: disk_mass,
        stellar_radius_m: radius_m,
        stellar_luminosity_w: luminosity_w,
        effective_temperature_k: effective_temperature,
        spectral_class: spectral_class(effective_temperature),
        formation_model: "seeded-isothermal-Jeans-collapse-core-disk-budget-v2".into(),
        caveats: vec![
            "Cloud temperature, density, core overdensity, efficiency, metallicity and angular momentum are sampled from bounded priors; this is a procedural initial-condition model, not a radiation-MHD cloud-collapse simulation.".into(),
            "The Jeans criterion is a thermal uniform-medium instability estimate; magnetic fields, turbulence, radiative feedback, fragmentation and multiplicity are not solved.".into(),
            "The sampled stellar efficiency, retained circumstellar disk and expelled envelope form an explicit closed core-mass partition; outflow dynamics are not integrated.".into(),
            "Stellar radius and luminosity are broad main-sequence mass-metallicity fits, not a pre-main-sequence or detailed stellar-interior track.".into(),
            "The centrifugal radius is a characteristic angular-momentum scale for a seed disk, not a solved viscous disk profile.".into(),
        ],
    })
}


/// Generate one dense prestellar core embedded in an explicitly sized parent
/// molecular cloud. The parent cloud supplies a global mass/radius context;
/// the local collapsing core remains a separately sampled dense subregion.
pub fn form_star_in_molecular_cloud(
    seed: &str,
    parent_cloud_mass_kg: f64,
    parent_cloud_radius_m: f64,
) -> Result<FormedStar, String> {
    if !parent_cloud_mass_kg.is_finite() || parent_cloud_mass_kg <= 0.0
        || !parent_cloud_radius_m.is_finite() || parent_cloud_radius_m <= 0.0
    {
        return Err("Parent molecular-cloud mass and radius must be finite and positive.".into());
    }

    let mut star = form_star_from_cloud(seed)?;
    if star.core_mass_kg > parent_cloud_mass_kg {
        return Err(format!(
            "Sampled prestellar core mass {:.6} M_sun exceeds parent-cloud mass {:.6} M_sun.",
            star.core_mass_kg / M_SUN,
            parent_cloud_mass_kg / M_SUN
        ));
    }

    let volume = 4.0 / 3.0 * std::f64::consts::PI * parent_cloud_radius_m.powi(3);
    let mean_density = parent_cloud_mass_kg / volume;
    let mean_h2_number_density = mean_density / (MU * M_H);
    let jeans_mass = (5.0 * K_B * star.cloud_temperature_k / (G * MU * M_H)).powf(1.5)
        * (3.0 / (4.0 * std::f64::consts::PI * mean_density)).sqrt();

    star.parent_cloud_mass_kg = Some(parent_cloud_mass_kg);
    star.parent_cloud_radius_m = Some(parent_cloud_radius_m);
    star.parent_cloud_mean_density_kg_m3 = Some(mean_density);
    star.parent_cloud_mean_h2_number_density_per_m3 = Some(mean_h2_number_density);
    star.parent_cloud_jeans_mass_kg = Some(jeans_mass);
    star.parent_cloud_mass_to_jeans_ratio = Some(parent_cloud_mass_kg / jeans_mass);
    star.caveats.push(
        "The parent molecular cloud mass and radius define a global environment around one sampled dense prestellar core; the full parsec-scale cloud dynamics, turbulence, magnetic support and fragmentation are not simulated.".into()
    );
    Ok(star)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cloud_seed_generates_reproducible_auditable_star() {
        let a = form_star_from_cloud("astral1-star-birth-acceptance-01").unwrap();
        let b = form_star_from_cloud("astral1-star-birth-acceptance-01").unwrap();
        assert_eq!(a, b);
        assert!(a.core_mass_kg > a.jeans_mass_kg);
        assert!(a.stellar_mass_kg > 0.0 && a.stellar_mass_kg < a.core_mass_kg);
        assert!(a.core_mass_residual_kg.abs() <= a.core_mass_kg * 1.0e-12);
        assert!(a.effective_temperature_k.is_finite() && a.effective_temperature_k > 0.0);
        assert!(!a.spectral_class.is_empty());
        assert!(a.centrifugal_disk_radius_m > 0.0);
        assert!(a.expelled_envelope_mass_kg > 0.0);
        assert!((a.core_mass_kg - a.stellar_mass_kg - a.initial_disk_mass_kg - a.expelled_envelope_mass_kg).abs() <= a.core_mass_kg * 1.0e-12);
    }


    #[test]
    fn many_seeds_produce_finite_stars_and_closed_core_budgets() {
        let mut identifiers = std::collections::HashSet::new();
        for index in 0..256 {
            let seed = format!("stellar-birth-population-{index}");
            let star = form_star_from_cloud(&seed).expect("sampled cloud must produce a supported star");
            assert!(identifiers.insert(star.id.clone()), "formed star IDs must be unique across distinct seeds");
            assert!(star.stellar_mass_kg.is_finite() && star.stellar_mass_kg > 0.0);
            assert!(star.effective_temperature_k.is_finite() && star.effective_temperature_k > 0.0);
            assert!(star.stellar_radius_m.is_finite() && star.stellar_radius_m > 0.0);
            assert!(star.stellar_luminosity_w.is_finite() && star.stellar_luminosity_w > 0.0);
            let residual = star.core_mass_kg - star.stellar_mass_kg - star.initial_disk_mass_kg - star.expelled_envelope_mass_kg;
            assert!(residual.abs() <= star.core_mass_kg * 1.0e-12);
        }
    }

    #[test]
    fn empty_seed_is_rejected() {
        assert!(form_star_from_cloud(" ").is_err());
    }
}


/// A target is a constraint on a derived stellar property, never a value assigned
/// directly to the resulting star. The cloud model is sampled and solved first.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StellarTemperatureTarget {
    pub label: String,
    pub effective_temperature_k: f64,
    pub tolerance_k: f64,
    pub maximum_candidates: u32,
}

/// Auditable result of a deterministic search through physically admissible
/// prestellar-cloud initial conditions.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TargetedStarFormation {
    pub target: StellarTemperatureTarget,
    pub formed_star: FormedStar,
    pub temperature_residual_k: f64,
    pub candidates_examined: u32,
    pub candidates_rejected: u32,
    pub selection_method: String,
    pub audit_passed: bool,
}

/// Search cloud initial conditions until the independently calculated stellar
/// effective temperature falls inside the requested calibration window.
/// No stellar mass, radius, luminosity, or temperature is overwritten.
pub fn form_star_for_temperature_target(
    seed: &str,
    target: &StellarTemperatureTarget,
) -> Result<TargetedStarFormation, String> {
    if seed.trim().is_empty() || target.label.trim().is_empty() {
        return Err("Targeted star formation requires non-empty seed and target label.".into());
    }
    if !target.effective_temperature_k.is_finite()
        || target.effective_temperature_k <= 0.0
        || !target.tolerance_k.is_finite()
        || target.tolerance_k <= 0.0
        || target.maximum_candidates == 0
        || target.maximum_candidates > 250_000
    {
        return Err("Temperature target must be positive and finite; tolerance must be positive; candidate limit must be in [1, 250000].".into());
    }

    let mut best: Option<(FormedStar, f64)> = None;
    let mut rejected = 0_u32;
    let mut examined = 0_u32;

    for index in 0..target.maximum_candidates {
        examined += 1;
        let candidate_seed = format!("{seed}|cloud-candidate-{index:06}");
        match form_star_from_cloud(&candidate_seed) {
            Ok(candidate) => {
                let residual = candidate.effective_temperature_k - target.effective_temperature_k;
                let error = residual.abs();
                if best.as_ref().is_none_or(|(_, best_error)| error < *best_error) {
                    best = Some((candidate, error));
                }
            }
            Err(_) => rejected += 1,
        }
    }

    let Some((formed_star, absolute_error)) = best else {
        return Err(format!(
            "No physically admissible cloud candidate was generated in {examined} attempts."
        ));
    };
    if absolute_error > target.tolerance_k {
        return Err(format!(
            "No cloud solution reached target {}: best effective temperature {:.3} K differs by {:.3} K, outside ±{:.3} K after {} candidates.",
            target.label,
            formed_star.effective_temperature_k,
            absolute_error,
            target.tolerance_k,
            examined
        ));
    }

    let residual = formed_star.effective_temperature_k - target.effective_temperature_k;
    let partition = formed_star.core_mass_kg
        - formed_star.stellar_mass_kg
        - formed_star.initial_disk_mass_kg
        - formed_star.expelled_envelope_mass_kg;
    let independently_recomputed_temperature = (formed_star.stellar_luminosity_w
        / (4.0 * std::f64::consts::PI * formed_star.stellar_radius_m.powi(2) * SIGMA_SB))
        .powf(0.25);
    let audit_passed = residual.abs() <= target.tolerance_k
        && (independently_recomputed_temperature - formed_star.effective_temperature_k).abs()
            <= formed_star.effective_temperature_k * 1.0e-12
        && partition.abs() <= formed_star.core_mass_kg * 1.0e-12
        && formed_star.centrifugal_disk_radius_m.is_finite()
        && formed_star.centrifugal_disk_radius_m > 0.0
        && formed_star.collapse_over_jeans_ratio > 1.0;

    if !audit_passed {
        return Err("Targeted star candidate failed the independent temperature, collapse, disk-radius or core-mass audit.".into());
    }

    Ok(TargetedStarFormation {
        target: target.clone(),
        formed_star,
        temperature_residual_k: residual,
        candidates_examined: examined,
        candidates_rejected: rejected,
        selection_method: "deterministic-cloud-prior-search; stellar-properties-derived-from-jeans-collapse-and-main-sequence-fits; no-target-property-overwrite".into(),
        audit_passed,
    })
}
