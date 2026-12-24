//! Mass-conserving evolution of statistical small-body populations through collisions.
//!
//! Collision frequencies and material laws are explicit caller inputs. Expected
//! collision counts are applied statistically; no individual bodies are sampled.
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

use crate::small_bodies::{
    resolve_small_body_impact, DisruptionStrengthLaw, SizeBin, SmallBodyImpactInput,
};
use crate::small_body_collision_rates::{
    estimate_small_body_collision_rates, CollisionalPopulationBin,
    SmallBodyCollisionRateInput,
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SmallBodyPopulationEvolutionInput {
    pub collision_input: SmallBodyCollisionRateInput,
    pub strength_law: DisruptionStrengthLaw,
    pub minimum_fragment_radius_m: f64,
    pub fragment_size_exponent: f64,
    pub fragment_size_bin_count: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CollisionProductSpectrum {
    pub bin_a_id: String,
    pub bin_b_id: String,
    pub expected_collision_count: f64,
    pub largest_remnant_mass_kg: f64,
    pub largest_remnant_radius_m: f64,
    pub expected_largest_remnant_count: f64,
    pub fragment_mass_kg: f64,
    pub fragments: Vec<SizeBin>,
    pub impact_specific_energy_j_per_kg: f64,
    pub disruption_ratio: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SmallBodyPopulationEvolutionResult {
    pub time_step_seconds: f64,
    pub initial_population_mass_kg: f64,
    pub surviving_population_mass_kg: f64,
    pub collision_product_mass_kg: f64,
    pub final_population_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub expected_collision_count: f64,
    pub surviving_population_bins: Vec<CollisionalPopulationBin>,
    pub collision_products: Vec<CollisionProductSpectrum>,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

/// Apply the expected collision events to a size-binned population for one timestep.
///
/// Competing collision kernels share a single participant budget per source bin.
/// Collision outcomes are retained as explicit statistical remnant/fragment spectra;
/// a later timestep can re-bin these spectra together with surviving bodies.
pub fn evolve_small_body_population(
    input: &SmallBodyPopulationEvolutionInput,
) -> Result<SmallBodyPopulationEvolutionResult, String> {
    positive(input.minimum_fragment_radius_m, "minimumFragmentRadiusM")?;
    if !input.fragment_size_exponent.is_finite()
        || !(1.0..4.0).contains(&input.fragment_size_exponent)
    {
        return Err("fragmentSizeExponent must be finite and in [1, 4).".into());
    }
    if !(2..=256).contains(&input.fragment_size_bin_count) {
        return Err("fragmentSizeBinCount must be between 2 and 256.".into());
    }

    let rates = estimate_small_body_collision_rates(&input.collision_input)?;
    let source_by_id: HashMap<&str, &CollisionalPopulationBin> = input.collision_input
        .population_bins.iter().map(|bin| (bin.id.as_str(), bin)).collect();
    let participants: HashMap<&str, f64> = rates.expected_participants_by_bin.iter()
        .map(|(id, count)| (id.as_str(), *count)).collect();

    let mut surviving_population_bins = Vec::with_capacity(input.collision_input.population_bins.len());
    let mut surviving_mass = 0.0;
    for source in &input.collision_input.population_bins {
        let consumed = participants.get(source.id.as_str()).copied().unwrap_or(0.0);
        let remaining_count = source.expected_object_count - consumed;
        let tolerance = source.expected_object_count.max(1.0) * 1.0e-12;
        if remaining_count < -tolerance {
            return Err(format!("Collision allocation over-consumes population bin '{}'.", source.id));
        }
        let remaining_count = remaining_count.max(0.0);
        let remaining_mass = if source.expected_object_count > 0.0 {
            source.total_mass_kg * (remaining_count / source.expected_object_count)
        } else {
            0.0
        };
        surviving_mass += remaining_mass;
        surviving_population_bins.push(CollisionalPopulationBin {
            id: source.id.clone(),
            expected_object_count: remaining_count,
            total_mass_kg: remaining_mass,
            bulk_density_kg_m3: source.bulk_density_kg_m3,
        });
    }

    let mut collision_products = Vec::new();
    let mut products_mass = 0.0;
    for rate in &rates.pair_rates {
        let events = rate.expected_collision_count;
        if events == 0.0 {
            continue;
        }
        let a = source_by_id[rate.bin_a_id.as_str()];
        let b = source_by_id[rate.bin_b_id.as_str()];
        let mass_a = a.total_mass_kg / a.expected_object_count;
        let mass_b = b.total_mass_kg / b.expected_object_count;
        let combined_mass = mass_a + mass_b;
        let combined_volume = mass_a / a.bulk_density_kg_m3 + mass_b / b.bulk_density_kg_m3;
        let combined_density = combined_mass / combined_volume;
        let impact = resolve_small_body_impact(&SmallBodyImpactInput {
            target_mass_kg: mass_a,
            impactor_mass_kg: mass_b,
            relative_speed_m_per_second: input.collision_input.pair_kernels.iter()
                .find(|kernel| {
                    (kernel.bin_a_id == rate.bin_a_id && kernel.bin_b_id == rate.bin_b_id)
                        || (kernel.bin_a_id == rate.bin_b_id && kernel.bin_b_id == rate.bin_a_id)
                })
                .ok_or_else(|| "Collision-rate kernel could not be matched to its impact input.".to_string())?
                .relative_speed_m_per_second,
            bulk_density_kg_m3: combined_density,
            strength_law: input.strength_law.clone(),
            minimum_fragment_radius_m: input.minimum_fragment_radius_m,
            fragment_size_exponent: input.fragment_size_exponent,
            fragment_size_bin_count: input.fragment_size_bin_count,
        })?;

        let fragments: Vec<SizeBin> = impact.fragments.iter().map(|bin| SizeBin {
            minimum_radius_m: bin.minimum_radius_m,
            maximum_radius_m: bin.maximum_radius_m,
            expected_object_count: bin.expected_object_count * events,
            mass_kg: bin.mass_kg * events,
        }).collect();
        let remnant_mass = impact.largest_remnant_mass_kg * events;
        let fragment_mass = impact.fragment_mass_kg * events;
        products_mass += remnant_mass + fragment_mass;
        collision_products.push(CollisionProductSpectrum {
            bin_a_id: rate.bin_a_id.clone(),
            bin_b_id: rate.bin_b_id.clone(),
            expected_collision_count: events,
            largest_remnant_mass_kg: remnant_mass,
            largest_remnant_radius_m: impact.largest_remnant_radius_m,
            expected_largest_remnant_count: events,
            fragment_mass_kg: fragment_mass,
            fragments,
            impact_specific_energy_j_per_kg: impact.impact_specific_energy_j_per_kg,
            disruption_ratio: impact.disruption_ratio,
        });
    }

    let initial_mass: f64 = input.collision_input.population_bins.iter()
        .map(|bin| bin.total_mass_kg).sum();
    let final_mass = surviving_mass + products_mass;
    let conservation_error = initial_mass - final_mass;
    if !initial_mass.is_finite() || !surviving_mass.is_finite()
        || !products_mass.is_finite() || !final_mass.is_finite()
        || conservation_error.abs() > initial_mass.max(1.0) * 1.0e-9
    {
        return Err(format!(
            "Population collision step failed mass conservation (error: {conservation_error} kg)."
        ));
    }

    Ok(SmallBodyPopulationEvolutionResult {
        time_step_seconds: rates.time_step_seconds,
        initial_population_mass_kg: initial_mass,
        surviving_population_mass_kg: surviving_mass,
        collision_product_mass_kg: products_mass,
        final_population_mass_kg: final_mass,
        mass_conservation_error_kg: conservation_error,
        expected_collision_count: rates.expected_collision_count,
        surviving_population_bins,
        collision_products,
        caveats: vec![
            "Collision counts and participant allocations are statistical expectations, not individually sampled impacts.".into(),
            "Each collision pair uses the mean mass and bulk density of its source bins; broad bins should be subdivided where this approximation is inadequate.".into(),
            "The supplied disruption law and fragment power law are reduced-order material closures, not universal hydrocode-calibrated outcomes.".into(),
            "Remnants and fragments are returned as explicit spectra; orbital redistribution, reaccretion, fragmentation cascades and dynamical removal require subsequent evolution modules.".into(),
            "All collision kernels compete for a shared expected participant budget in each source bin; reduce the timestep if the rate estimator reports over-consumption.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::small_body_collision_rates::{CollisionPairKernel, CollisionalPopulationBin};

    fn input(probability: f64) -> SmallBodyPopulationEvolutionInput {
        SmallBodyPopulationEvolutionInput {
            collision_input: SmallBodyCollisionRateInput {
                time_step_seconds: 1.0e3,
                population_bins: vec![
                    CollisionalPopulationBin {
                        id: "small".into(), expected_object_count: 1.0e6,
                        total_mass_kg: 1.0e18, bulk_density_kg_m3: 2500.0,
                    },
                    CollisionalPopulationBin {
                        id: "large".into(), expected_object_count: 1.0e3,
                        total_mass_kg: 1.0e18, bulk_density_kg_m3: 3000.0,
                    },
                ],
                pair_kernels: vec![CollisionPairKernel {
                    bin_a_id: "small".into(), bin_b_id: "large".into(),
                    intrinsic_collision_probability_per_m2_second: probability,
                    relative_speed_m_per_second: 1000.0,
                }],
            },
            strength_law: DisruptionStrengthLaw {
                strength_regime_j_per_kg: 1.0e4,
                gravity_regime_j_per_kg: 1.0e3,
                transition_radius_m: 100.0,
                strength_exponent: -0.3,
                gravity_exponent: 1.2,
            },
            minimum_fragment_radius_m: 0.01,
            fragment_size_exponent: 3.5,
            fragment_size_bin_count: 12,
        }
    }

    #[test]
    fn zero_collision_step_is_an_exact_population_no_op() {
        let result = evolve_small_body_population(&input(0.0)).unwrap();
        assert_eq!(result.expected_collision_count, 0.0);
        assert_eq!(result.collision_products.len(), 0);
        assert_eq!(result.surviving_population_mass_kg, result.initial_population_mass_kg);
        assert_eq!(result.mass_conservation_error_kg, 0.0);
    }

    #[test]
    fn collision_step_consumes_bodies_and_returns_mass_conserving_products() {
        let result = evolve_small_body_population(&input(1.0e-20)).unwrap();
        assert!(result.expected_collision_count > 0.0);
        assert!(result.surviving_population_bins[0].expected_object_count < 1.0e6);
        assert!(result.surviving_population_bins[1].expected_object_count < 1.0e3);
        assert_eq!(result.collision_products.len(), 1);
        assert!(!result.collision_products[0].fragments.is_empty());
        assert!(result.mass_conservation_error_kg.abs() < result.initial_population_mass_kg * 1.0e-9);
    }

    #[test]
    fn within_bin_collision_consumes_two_expected_participants_per_event() {
        let mut request = input(1.0e-20);
        request.collision_input.pair_kernels = vec![CollisionPairKernel {
            bin_a_id: "small".into(), bin_b_id: "small".into(),
            intrinsic_collision_probability_per_m2_second: 1.0e-20,
            relative_speed_m_per_second: 1000.0,
        }];
        let result = evolve_small_body_population(&request).unwrap();
        let consumed = 1.0e6 - result.surviving_population_bins[0].expected_object_count;
        assert!((consumed - 2.0 * result.expected_collision_count).abs() < 1.0e-6);
        assert!(result.mass_conservation_error_kg.abs() < result.initial_population_mass_kg * 1.0e-9);
    }

    #[test]
    fn competing_kernels_share_the_population_budget() {
        let mut request = input(1.0e-20);
        request.collision_input.pair_kernels.push(CollisionPairKernel {
            bin_a_id: "small".into(), bin_b_id: "small".into(),
            intrinsic_collision_probability_per_m2_second: 1.0e-20,
            relative_speed_m_per_second: 1000.0,
        });
        let result = evolve_small_body_population(&request).unwrap();
        assert!(result.surviving_population_bins[0].expected_object_count >= 0.0);
        assert!(result.mass_conservation_error_kg.abs() < result.initial_population_mass_kg * 1.0e-9);
    }

    #[test]
    fn rejects_invalid_fragment_configuration() {
        let mut request = input(0.0);
        request.fragment_size_bin_count = 1;
        assert!(evolve_small_body_population(&request).is_err());
    }
}
