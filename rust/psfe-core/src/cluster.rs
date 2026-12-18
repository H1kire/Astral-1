//! Deterministic initial-condition sampler for a young stellar cluster.
//!
//! This is the first Rust/WASM migration slice, not yet a full cluster N-body
//! solver or a complete PSFE system generator. It samples a Kroupa-like IMF,
//! Plummer spatial distribution, approximate isotropic virial velocities,
//! and a shared cluster metallicity with per-star scatter.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const G: f64 = 6.67430e-11;
const SOLAR_MASS_KG: f64 = 1.98847e30;
const PARSEC_M: f64 = 3.085677581491367e16;
const MIN_STELLAR_MASS_SOLAR: f64 = 0.08;
const MAX_STELLAR_MASS_SOLAR: f64 = 100.0;
const IMF_BREAK_SOLAR: f64 = 0.5;
const LOW_ALPHA: f64 = 1.3;
const HIGH_ALPHA: f64 = 2.3;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClusterConfig {
    pub seed: u64,
    pub star_count: usize,
    pub half_mass_radius_pc: f64,
    /// Mean cluster metallicity relative to solar, expressed in dex.
    pub mean_metallicity_dex: f64,
    /// One-sigma star-to-star metallicity scatter, in dex.
    pub metallicity_scatter_dex: f64,
    /// Initial virial ratio K/|W|; 0.5 is virial equilibrium.
    pub virial_ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClusterStar {
    pub id: String,
    pub initial_mass_solar: f64,
    pub initial_mass_kg: f64,
    pub metallicity_dex: f64,
    /// Cluster-centred Cartesian position in metres.
    pub position_m: [f64; 3],
    /// Cluster-centred Cartesian velocity in metres per second.
    pub velocity_m_per_second: [f64; 3],
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StellarCluster {
    pub seed: u64,
    pub star_count: usize,
    pub total_stellar_mass_kg: f64,
    pub half_mass_radius_m: f64,
    pub mean_metallicity_dex: f64,
    pub virial_ratio: f64,
    pub mass_function: String,
    pub spatial_model: String,
    pub velocity_model: String,
    pub stars: Vec<ClusterStar>,
}

#[derive(Debug, Clone)]
struct SplitMix64 {
    state: u64,
}

impl SplitMix64 {
    fn new(seed: u64) -> Self { Self { state: seed } }

    fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E3779B97F4A7C15);
        let mut z = self.state;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D049BB133111EB);
        z ^ (z >> 31)
    }

    fn uniform(&mut self) -> f64 {
        // Strictly inside (0, 1), avoiding singular inverse-CDF endpoints.
        ((self.next_u64() >> 11) as f64 + 0.5) / ((1u64 << 53) as f64)
    }

    fn normal(&mut self) -> f64 {
        let u1 = self.uniform();
        let u2 = self.uniform();
        (-2.0 * u1.ln()).sqrt() * (2.0 * PI * u2).cos()
    }
}

fn power_law_integral(low: f64, high: f64, alpha: f64, coefficient: f64) -> f64 {
    coefficient * (high.powf(1.0 - alpha) - low.powf(1.0 - alpha)) / (1.0 - alpha)
}

fn sample_power_law(rng: &mut SplitMix64, low: f64, high: f64, alpha: f64) -> f64 {
    let exponent = 1.0 - alpha;
    (low.powf(exponent) + rng.uniform() * (high.powf(exponent) - low.powf(exponent)))
        .powf(1.0 / exponent)
}

/// Sample a two-segment Kroupa-like IMF with continuity at 0.5 solar masses.
fn sample_stellar_mass_solar(rng: &mut SplitMix64) -> f64 {
    let low_weight = power_law_integral(MIN_STELLAR_MASS_SOLAR, IMF_BREAK_SOLAR, LOW_ALPHA, 1.0);
    let high_weight = power_law_integral(IMF_BREAK_SOLAR, MAX_STELLAR_MASS_SOLAR, HIGH_ALPHA, IMF_BREAK_SOLAR);
    if rng.uniform() < low_weight / (low_weight + high_weight) {
        sample_power_law(rng, MIN_STELLAR_MASS_SOLAR, IMF_BREAK_SOLAR, LOW_ALPHA)
    } else {
        sample_power_law(rng, IMF_BREAK_SOLAR, MAX_STELLAR_MASS_SOLAR, HIGH_ALPHA)
    }
}

fn normalize_weighted_vectors(vectors: &mut [[f64; 3]], masses: &[f64]) {
    let total_mass: f64 = masses.iter().sum();
    let mut centre = [0.0; 3];
    for (vector, mass) in vectors.iter().zip(masses) {
        for axis in 0..3 { centre[axis] += vector[axis] * mass; }
    }
    for axis in 0..3 { centre[axis] /= total_mass; }
    for vector in vectors {
        for axis in 0..3 { vector[axis] -= centre[axis]; }
    }
}

fn sample_plummer_position(rng: &mut SplitMix64, scale_radius_m: f64) -> [f64; 3] {
    let u = rng.uniform();
    let radius = scale_radius_m / (u.powf(-2.0 / 3.0) - 1.0).sqrt();
    let cosine = 2.0 * rng.uniform() - 1.0;
    let sine = (1.0 - cosine * cosine).sqrt();
    let azimuth = 2.0 * PI * rng.uniform();
    [
        radius * sine * azimuth.cos(),
        radius * sine * azimuth.sin(),
        radius * cosine,
    ]
}

pub fn generate_cluster(config: &ClusterConfig) -> Result<StellarCluster, String> {
    if !(1..=100_000).contains(&config.star_count) {
        return Err("starCount must be between 1 and 100000.".into());
    }
    if !config.half_mass_radius_pc.is_finite() || config.half_mass_radius_pc <= 0.0 {
        return Err("halfMassRadiusPc must be finite and positive.".into());
    }
    if !config.mean_metallicity_dex.is_finite() {
        return Err("meanMetallicityDex must be finite.".into());
    }
    if !config.metallicity_scatter_dex.is_finite() || config.metallicity_scatter_dex < 0.0 {
        return Err("metallicityScatterDex must be finite and non-negative.".into());
    }
    if !config.virial_ratio.is_finite() || !(0.0..=2.0).contains(&config.virial_ratio) {
        return Err("virialRatio must be finite and in [0, 2].".into());
    }

    let mut rng = SplitMix64::new(config.seed);
    let masses_solar: Vec<f64> = (0..config.star_count)
        .map(|_| sample_stellar_mass_solar(&mut rng))
        .collect();
    let masses_kg: Vec<f64> = masses_solar.iter().map(|mass| mass * SOLAR_MASS_KG).collect();
    let total_mass: f64 = masses_kg.iter().sum();
    let half_mass_radius_m = config.half_mass_radius_pc * PARSEC_M;
    // Plummer's projected/3-D scale relation: r_half ~= 1.305 a.
    let plummer_scale_m = half_mass_radius_m / 1.3047660265041068;

    let mut positions: Vec<[f64; 3]> = (0..config.star_count)
        .map(|_| sample_plummer_position(&mut rng, plummer_scale_m))
        .collect();
    normalize_weighted_vectors(&mut positions, &masses_kg);

    // For a Plummer model, the global 1-D dispersion at virial ratio Q is
    // sigma^2 = Q*pi*G*M/(16*a). Gaussian velocities are an approximation to
    // the equilibrium distribution function, not an exact Plummer DF sample.
    let sigma = (config.virial_ratio * PI * G * total_mass / (16.0 * plummer_scale_m)).sqrt();
    let mut velocities: Vec<[f64; 3]> = (0..config.star_count)
        .map(|_| [rng.normal() * sigma, rng.normal() * sigma, rng.normal() * sigma])
        .collect();
    normalize_weighted_vectors(&mut velocities, &masses_kg);

    let stars = masses_solar.iter().enumerate().map(|(index, mass_solar)| {
        let metallicity_dex = config.mean_metallicity_dex
            + config.metallicity_scatter_dex * rng.normal();
        ClusterStar {
            id: format!("cluster-{}-star-{:05}", config.seed, index + 1),
            initial_mass_solar: *mass_solar,
            initial_mass_kg: masses_kg[index],
            metallicity_dex,
            position_m: positions[index],
            velocity_m_per_second: velocities[index],
        }
    }).collect::<Vec<_>>();

    Ok(StellarCluster {
        seed: config.seed,
        star_count: config.star_count,
        total_stellar_mass_kg: total_mass,
        half_mass_radius_m,
        mean_metallicity_dex: config.mean_metallicity_dex,
        virial_ratio: config.virial_ratio,
        mass_function: "Kroupa-like two-segment IMF (0.08-100 Msun)".into(),
        spatial_model: "Plummer sphere".into(),
        velocity_model: "isotropic Gaussian scaled to target virial ratio; approximate".into(),
        stars,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn config() -> ClusterConfig {
        ClusterConfig {
            seed: 42,
            star_count: 64,
            half_mass_radius_pc: 1.0,
            mean_metallicity_dex: -0.1,
            metallicity_scatter_dex: 0.05,
            virial_ratio: 0.5,
        }
    }

    #[test]
    fn cluster_generation_is_deterministic() {
        let first = generate_cluster(&config()).unwrap();
        let second = generate_cluster(&config()).unwrap();
        assert_eq!(serde_json::to_string(&first).unwrap(), serde_json::to_string(&second).unwrap());
    }

    #[test]
    fn generated_population_respects_mass_and_finite_state_bounds() {
        let cluster = generate_cluster(&config()).unwrap();
        assert_eq!(cluster.stars.len(), 64);
        assert!(cluster.stars.iter().all(|star| {
            (MIN_STELLAR_MASS_SOLAR..=MAX_STELLAR_MASS_SOLAR).contains(&star.initial_mass_solar)
                && star.initial_mass_kg.is_finite()
                && star.position_m.iter().all(|value| value.is_finite())
                && star.velocity_m_per_second.iter().all(|value| value.is_finite())
                && star.metallicity_dex.is_finite()
        }));
        let sum: f64 = cluster.stars.iter().map(|star| star.initial_mass_kg).sum();
        assert!((sum - cluster.total_stellar_mass_kg).abs() / sum < 1e-12);
    }

    #[test]
    fn invalid_cluster_parameters_are_rejected() {
        let mut invalid = config();
        invalid.star_count = 0;
        assert!(generate_cluster(&invalid).is_err());
        invalid = config();
        invalid.virial_ratio = f64::NAN;
        assert!(generate_cluster(&invalid).is_err());
    }

    #[test]
    fn weighted_cluster_centres_are_zero() {
        let cluster = generate_cluster(&config()).unwrap();
        let mut position = [0.0; 3];
        let mut velocity = [0.0; 3];
        for star in &cluster.stars {
            for axis in 0..3 {
                position[axis] += star.position_m[axis] * star.initial_mass_kg;
                velocity[axis] += star.velocity_m_per_second[axis] * star.initial_mass_kg;
            }
        }
        for axis in 0..3 {
            assert!(position[axis].abs() / cluster.total_stellar_mass_kg < cluster.half_mass_radius_m * 1e-12);
            assert!(velocity[axis].abs() / cluster.total_stellar_mass_kg < 1e-8);
        }
    }
}
