//! Statistical collision-rate kernel for size-binned small-body populations.
//!
//! Intrinsic collision probabilities and relative velocities are caller-supplied.
//! This module estimates event rates only; it does not mutate populations or invent
//! fragment outcomes. Each size bin is represented by its mean object mass/radius.
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::f64::consts::PI;

const GRAVITATIONAL_CONSTANT: f64 = 6.67430e-11;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionalPopulationBin {
    pub id: String,
    pub expected_object_count: f64,
    pub total_mass_kg: f64,
    pub bulk_density_kg_m3: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionPairKernel {
    pub bin_a_id: String,
    pub bin_b_id: String,
    /// Intrinsic collision probability per unit geometric cross-section (m^-2 s^-1).
    pub intrinsic_collision_probability_per_m2_second: f64,
    pub relative_speed_m_per_second: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SmallBodyCollisionRateInput {
    pub time_step_seconds: f64,
    pub population_bins: Vec<CollisionalPopulationBin>,
    pub pair_kernels: Vec<CollisionPairKernel>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionPairRate {
    pub bin_a_id: String,
    pub bin_b_id: String,
    pub representative_radius_a_m: f64,
    pub representative_radius_b_m: f64,
    pub geometric_cross_section_m2: f64,
    pub gravitational_focusing_factor: f64,
    pub collision_probability_per_pair: f64,
    pub expected_collision_count: f64,
    pub expected_mass_processed_kg: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SmallBodyCollisionRateResult {
    pub time_step_seconds: f64,
    pub expected_collision_count: f64,
    pub expected_mass_processed_kg: f64,
    pub pair_rates: Vec<CollisionPairRate>,
    pub expected_participants_by_bin: Vec<(String, f64)>,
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

fn representative_radius(mass_kg: f64, density_kg_m3: f64) -> f64 {
    (3.0 * mass_kg / (4.0 * PI * density_kg_m3)).cbrt()
}

/// Estimate collision counts for explicit size-bin pairs over one fixed timestep.
///
/// Counts are statistical expectations. Within-bin pair counts use the Poisson
/// factorial moment N²/2; cross-bin pair counts use N_a*N_b. The caller supplies
/// intrinsic collision probabilities and relative velocities for every pair.
pub fn estimate_small_body_collision_rates(
    input: &SmallBodyCollisionRateInput,
) -> Result<SmallBodyCollisionRateResult, String> {
    positive(input.time_step_seconds, "timeStepSeconds")?;
    if input.population_bins.is_empty() {
        return Err("populationBins must not be empty.".into());
    }

    let mut bins = HashMap::with_capacity(input.population_bins.len());
    let mut radii = HashMap::with_capacity(input.population_bins.len());
    for bin in &input.population_bins {
        if bin.id.trim().is_empty() || bins.contains_key(bin.id.as_str()) {
            return Err("Population-bin IDs must be non-empty and unique.".into());
        }
        non_negative(bin.expected_object_count, &format!("{}.expectedObjectCount", bin.id))?;
        non_negative(bin.total_mass_kg, &format!("{}.totalMassKg", bin.id))?;
        positive(bin.bulk_density_kg_m3, &format!("{}.bulkDensityKgM3", bin.id))?;
        if (bin.expected_object_count == 0.0) != (bin.total_mass_kg == 0.0) {
            return Err(format!("{}.expectedObjectCount and totalMassKg must both be zero or both be positive.", bin.id));
        }
        let radius = if bin.expected_object_count > 0.0 {
            representative_radius(
                bin.total_mass_kg / bin.expected_object_count,
                bin.bulk_density_kg_m3,
            )
        } else {
            0.0
        };
        if !radius.is_finite() {
            return Err(format!("{}.representativeRadius is not representable.", bin.id));
        }
        bins.insert(bin.id.as_str(), bin);
        radii.insert(bin.id.as_str(), radius);
    }

    let mut seen_pairs = HashSet::new();
    let mut pair_rates = Vec::with_capacity(input.pair_kernels.len());
    let mut participants: HashMap<String, f64> = HashMap::new();
    let mut total_collisions = 0.0;
    let mut total_mass_processed = 0.0;

    for kernel in &input.pair_kernels {
        let a = bins.get(kernel.bin_a_id.as_str())
            .ok_or_else(|| format!("Unknown collision bin '{}'.", kernel.bin_a_id))?;
        let b = bins.get(kernel.bin_b_id.as_str())
            .ok_or_else(|| format!("Unknown collision bin '{}'.", kernel.bin_b_id))?;
        if kernel.bin_a_id == kernel.bin_b_id {
            if a.expected_object_count <= 0.0 {
                // Empty populations cannot collide; still validate the supplied kernel.
            }
        }
        let pair_key = if kernel.bin_a_id <= kernel.bin_b_id {
            (kernel.bin_a_id.as_str(), kernel.bin_b_id.as_str())
        } else {
            (kernel.bin_b_id.as_str(), kernel.bin_a_id.as_str())
        };
        if !seen_pairs.insert(pair_key) {
            return Err(format!("Duplicate collision kernel for bins '{}' and '{}'.", pair_key.0, pair_key.1));
        }
        non_negative(
            kernel.intrinsic_collision_probability_per_m2_second,
            "intrinsicCollisionProbabilityPerM2Second",
        )?;
        positive(kernel.relative_speed_m_per_second, "relativeSpeedMPerSecond")?;

        let radius_a = radii[kernel.bin_a_id.as_str()];
        let radius_b = radii[kernel.bin_b_id.as_str()];
        let mass_a = if a.expected_object_count > 0.0 {
            a.total_mass_kg / a.expected_object_count
        } else { 0.0 };
        let mass_b = if b.expected_object_count > 0.0 {
            b.total_mass_kg / b.expected_object_count
        } else { 0.0 };
        let combined_radius = radius_a + radius_b;
        let geometric_cross_section = PI * combined_radius * combined_radius;
        let combined_mass = mass_a + mass_b;
        let escape_speed_squared = if combined_radius > 0.0 {
            2.0 * GRAVITATIONAL_CONSTANT * combined_mass / combined_radius
        } else { 0.0 };
        let focusing = 1.0 + escape_speed_squared
            / kernel.relative_speed_m_per_second.powi(2);
        let pair_probability = kernel.intrinsic_collision_probability_per_m2_second
            * geometric_cross_section * focusing * input.time_step_seconds;
        if !geometric_cross_section.is_finite() || !focusing.is_finite()
            || !pair_probability.is_finite() || pair_probability > 1.0 {
            return Err(format!(
                "Collision probability for bins '{}'/'{}' is not representable or exceeds 1; reduce the timestep or review the supplied kernel.",
                kernel.bin_a_id, kernel.bin_b_id
            ));
        }

        let possible_pairs = if kernel.bin_a_id == kernel.bin_b_id {
            0.5 * a.expected_object_count * a.expected_object_count
        } else {
            a.expected_object_count * b.expected_object_count
        };
        let expected = possible_pairs * pair_probability;
        let processed_mass = expected * combined_mass;
        if !expected.is_finite() || !processed_mass.is_finite() {
            return Err("Expected collision count or processed mass is not representable.".into());
        }
        *participants.entry(kernel.bin_a_id.clone()).or_insert(0.0) += expected;
        *participants.entry(kernel.bin_b_id.clone()).or_insert(0.0) += expected;
        total_collisions += expected;
        total_mass_processed += processed_mass;
        pair_rates.push(CollisionPairRate {
            bin_a_id: kernel.bin_a_id.clone(),
            bin_b_id: kernel.bin_b_id.clone(),
            representative_radius_a_m: radius_a,
            representative_radius_b_m: radius_b,
            geometric_cross_section_m2: geometric_cross_section,
            gravitational_focusing_factor: focusing,
            collision_probability_per_pair: pair_probability,
            expected_collision_count: expected,
            expected_mass_processed_kg: processed_mass,
        });
    }

    let mut expected_participants_by_bin = Vec::with_capacity(participants.len());
    for (id, count) in participants {
        let population = bins[id.as_str()].expected_object_count;
        if count > population + population.max(1.0) * 1.0e-12 {
            return Err(format!(
                "Expected collision participation in bin '{}' exceeds its available expected population; reduce the timestep or split it into smaller steps.",
                id
            ));
        }
        expected_participants_by_bin.push((id, count));
    }
    expected_participants_by_bin.sort_by(|a, b| a.0.cmp(&b.0));

    Ok(SmallBodyCollisionRateResult {
        time_step_seconds: input.time_step_seconds,
        expected_collision_count: total_collisions,
        expected_mass_processed_kg: total_mass_processed,
        pair_rates,
        expected_participants_by_bin,
        caveats: vec![
            "Each bin is represented by its mean object mass and volume-equivalent radius; broad bins may require subdivision for accuracy.".into(),
            "Within-bin pair counts use a Poisson population assumption with expected pair count N^2/2.".into(),
            "Intrinsic collision probability and relative speed are supplied by the caller; this kernel does not infer orbital encounter rates.".into(),
            "Gravitational focusing uses an isolated two-body escape-speed correction; velocity dispersion, vertical structure and multi-body effects must be represented in the supplied intrinsic probability or a more detailed kernel.".into(),
            "This stage estimates collision rates only. It does not yet remove colliders, redistribute size bins, resolve fragments or evolve the population across successive timesteps.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> SmallBodyCollisionRateInput {
        SmallBodyCollisionRateInput {
            time_step_seconds: 1.0e6,
            population_bins: vec![
                CollisionalPopulationBin {
                    id: "small".into(), expected_object_count: 1.0e6,
                    total_mass_kg: 1.0e18, bulk_density_kg_m3: 2500.0,
                },
                CollisionalPopulationBin {
                    id: "large".into(), expected_object_count: 1.0e3,
                    total_mass_kg: 1.0e18, bulk_density_kg_m3: 2500.0,
                },
            ],
            pair_kernels: vec![
                CollisionPairKernel {
                    bin_a_id: "small".into(), bin_b_id: "small".into(),
                    intrinsic_collision_probability_per_m2_second: 1.0e-20,
                    relative_speed_m_per_second: 1000.0,
                },
                CollisionPairKernel {
                    bin_a_id: "small".into(), bin_b_id: "large".into(),
                    intrinsic_collision_probability_per_m2_second: 1.0e-20,
                    relative_speed_m_per_second: 1000.0,
                },
            ],
        }
    }

    #[test]
    fn estimates_within_and_cross_bin_rates_deterministically() {
        let request = input();
        let first = estimate_small_body_collision_rates(&request).unwrap();
        let second = estimate_small_body_collision_rates(&request).unwrap();
        assert_eq!(first, second);
        assert_eq!(first.pair_rates.len(), 2);
        assert!(first.expected_collision_count > 0.0);
        assert!(first.pair_rates.iter().all(|rate| rate.collision_probability_per_pair <= 1.0));
    }

    #[test]
    fn zero_probability_produces_no_collisions() {
        let mut request = input();
        for pair in &mut request.pair_kernels {
            pair.intrinsic_collision_probability_per_m2_second = 0.0;
        }
        let result = estimate_small_body_collision_rates(&request).unwrap();
        assert_eq!(result.expected_collision_count, 0.0);
        assert_eq!(result.expected_mass_processed_kg, 0.0);
    }

    #[test]
    fn gravitational_focusing_increases_rate_at_lower_velocity() {
        let mut slow = input();
        let mut fast = input();
        // Keep the expected number of participants below the finite-bin inventory
        // while isolating the velocity dependence of gravitational focusing.
        slow.time_step_seconds = 1.0e5;
        fast.time_step_seconds = 1.0e5;
        for pair in &mut slow.pair_kernels { pair.relative_speed_m_per_second = 10.0; }
        for pair in &mut fast.pair_kernels { pair.relative_speed_m_per_second = 10_000.0; }
        let slow_result = estimate_small_body_collision_rates(&slow).unwrap();
        let fast_result = estimate_small_body_collision_rates(&fast).unwrap();
        assert!(slow_result.expected_collision_count > fast_result.expected_collision_count);
    }

    #[test]
    fn rejects_overlarge_timestep_and_duplicate_pairs() {
        let mut request = input();
        request.time_step_seconds = 1.0e30;
        assert!(estimate_small_body_collision_rates(&request).is_err());
        let mut request = input();
        request.pair_kernels.push(CollisionPairKernel {
            bin_a_id: "large".into(), bin_b_id: "small".into(),
            intrinsic_collision_probability_per_m2_second: 1.0e-20,
            relative_speed_m_per_second: 1000.0,
        });
        assert!(estimate_small_body_collision_rates(&request).is_err());
    }

    #[test]
    fn rejects_unknown_bins_and_inconsistent_empty_bins() {
        let mut request = input();
        request.pair_kernels[0].bin_a_id = "missing".into();
        assert!(estimate_small_body_collision_rates(&request).is_err());
        let mut request = input();
        request.population_bins[0].expected_object_count = 0.0;
        assert!(estimate_small_body_collision_rates(&request).is_err());
    }
}
