use psfe_core::small_body_collision_rates::{
    CollisionalPopulationBin, CollisionPairKernel, SmallBodyCollisionRateInput,
};
use psfe_core::small_body_population_evolution::{
    evolve_small_body_population, SmallBodyPopulationEvolutionInput,
};
use psfe_core::small_bodies::DisruptionStrengthLaw;

fn request() -> SmallBodyPopulationEvolutionInput {
    SmallBodyPopulationEvolutionInput {
        collision_input: SmallBodyCollisionRateInput {
            time_step_seconds: 1.0e3,
            population_bins: vec![
                CollisionalPopulationBin {
                    id: "dusty-small".into(),
                    expected_object_count: 1.0e6,
                    total_mass_kg: 1.0e18,
                    bulk_density_kg_m3: 2500.0,
                },
                CollisionalPopulationBin {
                    id: "large-planetesimals".into(),
                    expected_object_count: 1.0e3,
                    total_mass_kg: 1.0e18,
                    bulk_density_kg_m3: 3000.0,
                },
            ],
            pair_kernels: vec![CollisionPairKernel {
                bin_a_id: "dusty-small".into(),
                bin_b_id: "large-planetesimals".into(),
                intrinsic_collision_probability_per_m2_second: 1.0e-20,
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
fn complete_collision_population_step_conserves_mass_and_returns_products() {
    let result = evolve_small_body_population(&request())
        .expect("the complete statistical collision step should succeed");

    assert!(result.expected_collision_count > 0.0);
    assert_eq!(result.surviving_population_bins.len(), 2);
    assert_eq!(result.collision_products.len(), 1);
    assert!(result.collision_products[0].largest_remnant_mass_kg > 0.0);
    assert!(result.collision_products[0].fragment_mass_kg > 0.0);
    assert!(result.final_population_mass_kg > 0.0);
    assert!(
        result.mass_conservation_error_kg.abs()
            <= result.initial_population_mass_kg * 1.0e-9
    );
}

#[test]
fn zero_rate_is_a_conservative_no_op_across_the_complete_step() {
    let mut input = request();
    input.collision_input.pair_kernels[0]
        .intrinsic_collision_probability_per_m2_second = 0.0;

    let result = evolve_small_body_population(&input)
        .expect("a zero-rate population step should succeed");

    assert_eq!(result.expected_collision_count, 0.0);
    assert!(result.collision_products.is_empty());
    assert_eq!(result.final_population_mass_kg, result.initial_population_mass_kg);
    assert_eq!(result.mass_conservation_error_kg, 0.0);
}
