//! Regional planetary crust columns built from conserved mineral and rock recipes.
//!
//! This is a game-scale layered crust model. It resolves vertical columns and
//! regional coverage, but does not simulate tectonic plate motion or 3-D geology.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::f64::consts::PI;

use crate::planetary_materials::{
    resolve_rock_recipe, ElementalMassFraction, MineralMixtureSnapshot, RockRecipe, RockType,
};

const G: f64 = 6.67430e-11;
const FOUR_PI_OVER_THREE: f64 = 4.0 * PI / 3.0;

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        Err(format!("{name} must be finite and positive."))
    } else {
        Ok(())
    }
}
fn non_negative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        Err(format!("{name} must be finite and non-negative."))
    } else {
        Ok(())
    }
}
fn fraction(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        Err(format!("{name} must be between 0 and 1."))
    } else {
        Ok(())
    }
}

/// Map a detailed rock recipe onto the available condensed-material EOS families.
/// Water ice and graphite retain dedicated families; the remaining mineral assemblage
/// is represented by the silicate-rock family until mineral-specific EOS tables exist.
fn rock_eos_materials(rock: RockType) -> Result<Vec<crate::planetary_equation_of_state::EosMaterialFraction>, String> {
    use crate::planetary_equation_of_state::{CondensedEosMaterial as Material, EosMaterialFraction};
    use crate::planetary_materials::Mineral;
    let (recipe, _) = resolve_rock_recipe(rock)?;
    let mut silicate = 0.0;
    let mut water = 0.0;
    let mut carbonaceous = 0.0;
    for part in recipe.mineral_fractions {
        match part.mineral {
            Mineral::WaterIce => water += part.mass_fraction,
            Mineral::Graphite => carbonaceous += part.mass_fraction,
            _ => silicate += part.mass_fraction,
        }
    }
    let materials = [
        (Material::SilicateRock, silicate),
        (Material::WaterIce, water),
        (Material::CarbonaceousRock, carbonaceous),
    ];
    let result: Vec<_> = materials.into_iter()
        .filter(|(_, fraction)| *fraction > 0.0)
        .map(|(material, mass_fraction)| EosMaterialFraction { material, mass_fraction })
        .collect();
    let sum: f64 = result.iter().map(|item| item.mass_fraction).sum();
    if !sum.is_finite() || (sum - 1.0).abs() > 1.0e-8 {
        return Err("Rock recipe could not be mapped to a closed condensed-EOS mixture.".into());
    }
    Ok(result)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CrustLayerInput {
    pub id: String,
    pub rock: RockType,
    pub thickness_m: f64,
    /// Connected and isolated pore volume as a fraction of bulk layer volume.
    pub porosity: f64,
    pub top_temperature_k: f64,
    pub bottom_temperature_k: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CrustRegionInput {
    pub id: String,
    /// Fraction of the planet's surface represented by this regional column.
    pub surface_coverage_fraction: f64,
    pub layers: Vec<CrustLayerInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryCrustInput {
    pub body_id: String,
    pub body_mass_kg: f64,
    pub body_radius_m: f64,
    pub regions: Vec<CrustRegionInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CrustLayerSnapshot {
    pub id: String,
    pub rock: RockType,
    pub thickness_m: f64,
    pub outer_radius_m: f64,
    pub inner_radius_m: f64,
    pub porosity: f64,
    pub grain_mixture: MineralMixtureSnapshot,
    pub elemental_mass_fractions: Vec<ElementalMassFraction>,
    pub solid_grain_density_kg_m3: f64,
    pub bulk_density_kg_m3: f64,
    pub mass_kg: f64,
    pub pressure_at_top_pa: f64,
    pub pressure_at_bottom_pa: f64,
    pub top_temperature_k: f64,
    pub bottom_temperature_k: f64,
    pub mean_temperature_k: f64,
    pub reference_rock: RockRecipe,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CrustRegionSnapshot {
    pub id: String,
    pub surface_coverage_fraction: f64,
    pub total_thickness_m: f64,
    pub layers: Vec<CrustLayerSnapshot>,
    pub regional_mass_kg: f64,
    pub basal_pressure_pa: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryCrustSnapshot {
    pub body_id: String,
    pub body_mass_kg: f64,
    pub body_radius_m: f64,
    pub surface_gravity_m_s2: f64,
    pub crust_mass_kg: f64,
    pub crust_mass_fraction_of_body: f64,
    pub regional_coverage_error: f64,
    pub regions: Vec<CrustRegionSnapshot>,
    pub caveats: Vec<String>,
}

/// Build regional crust columns, conserving their mineral-derived mass.
pub fn build_planetary_crust(input: &PlanetaryCrustInput) -> Result<PlanetaryCrustSnapshot, String> {
    let offsets = vec![0.0; input.regions.len()];
    build_planetary_crust_with_surface_offsets(input, &offsets)
}

/// Build crust columns below regional surface deposits, preserving the legacy zero-offset API.
pub fn build_planetary_crust_with_surface_offsets(
    input: &PlanetaryCrustInput,
    surface_offsets_m: &[f64],
) -> Result<PlanetaryCrustSnapshot, String> {
    if surface_offsets_m.len() != input.regions.len() {
        return Err("Surface offset count must match crust region count.".into());
    }
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    positive(input.body_mass_kg, "bodyMassKg")?;
    positive(input.body_radius_m, "bodyRadiusM")?;
    if input.regions.is_empty() {
        return Err("At least one crust region is required.".into());
    }

    let surface_gravity = G * input.body_mass_kg / input.body_radius_m.powi(2);
    let mut region_ids = BTreeSet::new();
    let mut coverage_sum = 0.0;
    let mut regions = Vec::with_capacity(input.regions.len());
    let mut crust_mass = 0.0;

    for (region_index, region) in input.regions.iter().enumerate() {
        if region.id.trim().is_empty() || !region_ids.insert(region.id.clone()) {
            return Err("Crust region IDs must be non-empty and unique.".into());
        }
        fraction(region.surface_coverage_fraction, "surfaceCoverageFraction")?;
        if region.surface_coverage_fraction <= 0.0 {
            return Err("Every represented crust region must have positive surface coverage.".into());
        }
        if region.layers.is_empty() {
            return Err(format!("Crust region {} must contain at least one layer.", region.id));
        }
        coverage_sum += region.surface_coverage_fraction;

        let mut layer_ids = BTreeSet::new();
        let mut total_thickness = 0.0;
        for layer in &region.layers {
            if layer.id.trim().is_empty() || !layer_ids.insert(layer.id.clone()) {
                return Err(format!("Layer IDs in region {} must be non-empty and unique.", region.id));
            }
            positive(layer.thickness_m, "layerThicknessM")?;
            fraction(layer.porosity, "porosity")?;
            if layer.porosity > 0.8 {
                return Err("Crust-layer porosity above 0.8 is outside the supported model.".into());
            }
            non_negative(layer.top_temperature_k, "topTemperatureK")?;
            non_negative(layer.bottom_temperature_k, "bottomTemperatureK")?;
            total_thickness += layer.thickness_m;
        }
        let surface_offset = surface_offsets_m[region_index];
        if !surface_offset.is_finite() || surface_offset < 0.0 || surface_offset >= input.body_radius_m {
            return Err(format!("Surface offset for crust region {} is invalid.", region.id));
        }
        let available_radius = input.body_radius_m - surface_offset;
        if !total_thickness.is_finite() || total_thickness >= available_radius {
            return Err(format!("Crust region {} is thicker than the body's radius.", region.id));
        }

        let mut outer_radius = available_radius;
        let mut pressure = 0.0;
        let mut layer_snapshots = Vec::with_capacity(region.layers.len());
        let mut regional_mass = 0.0;

        for layer in &region.layers {
            let inner_radius = outer_radius - layer.thickness_m;
            let (rock_recipe, mixture) = resolve_rock_recipe(layer.rock)?;
            let eos_materials = rock_eos_materials(layer.rock)?;
            let midpoint_radius = (outer_radius + inner_radius) * 0.5;
            let local_gravity = G * input.body_mass_kg / midpoint_radius.powi(2);
            let mean_temperature = (layer.top_temperature_k + layer.bottom_temperature_k) * 0.5;
            let mut bulk_density = crate::planetary_equation_of_state::evaluate_condensed_mixture_eos(
                &eos_materials, pressure, mean_temperature.max(1.0),
            )?.density_kg_m3 * (1.0 - layer.porosity);
            // Density controls lithostatic pressure, while pressure and temperature
            // control density. Close this local hydrostatic/EOS feedback iteratively.
            for _ in 0..24 {
                let midpoint_pressure = pressure
                    + 0.5 * bulk_density * local_gravity * layer.thickness_m;
                let solid_state = crate::planetary_equation_of_state::evaluate_condensed_mixture_eos(
                    &eos_materials, midpoint_pressure, mean_temperature.max(1.0),
                )?;
                let next_density = solid_state.density_kg_m3 * (1.0 - layer.porosity);
                let relative_change = (next_density - bulk_density).abs()
                    / bulk_density.max(1.0e-12);
                bulk_density = 0.5 * bulk_density + 0.5 * next_density;
                if relative_change < 1.0e-10 {
                    bulk_density = next_density;
                    break;
                }
            }
            let solid_density = bulk_density / (1.0 - layer.porosity);
            let shell_volume = FOUR_PI_OVER_THREE * (outer_radius.powi(3) - inner_radius.powi(3));
            let layer_mass = shell_volume * bulk_density * region.surface_coverage_fraction;
            let bottom_pressure = pressure + bulk_density * local_gravity * layer.thickness_m;
            let elemental = mixture.elemental_mass_fractions.clone();

            layer_snapshots.push(CrustLayerSnapshot {
                id: layer.id.clone(),
                rock: layer.rock,
                thickness_m: layer.thickness_m,
                outer_radius_m: outer_radius,
                inner_radius_m: inner_radius,
                porosity: layer.porosity,
                grain_mixture: mixture,
                elemental_mass_fractions: elemental,
                solid_grain_density_kg_m3: solid_density,
                bulk_density_kg_m3: bulk_density,
                mass_kg: layer_mass,
                pressure_at_top_pa: pressure,
                pressure_at_bottom_pa: bottom_pressure,
                top_temperature_k: layer.top_temperature_k,
                bottom_temperature_k: layer.bottom_temperature_k,
                mean_temperature_k: (layer.top_temperature_k + layer.bottom_temperature_k) * 0.5,
                reference_rock: rock_recipe,
            });
            regional_mass += layer_mass;
            pressure = bottom_pressure;
            outer_radius = inner_radius;
        }

        crust_mass += regional_mass;
        regions.push(CrustRegionSnapshot {
            id: region.id.clone(),
            surface_coverage_fraction: region.surface_coverage_fraction,
            total_thickness_m: total_thickness,
            layers: layer_snapshots,
            regional_mass_kg: regional_mass,
            basal_pressure_pa: pressure,
        });
    }

    if (coverage_sum - 1.0).abs() > 1e-6 {
        return Err("Crust region surface coverage fractions must sum to 1.".into());
    }
    if crust_mass >= input.body_mass_kg {
        return Err("Generated crust mass must be smaller than the body's total mass.".into());
    }

    Ok(PlanetaryCrustSnapshot {
        body_id: input.body_id.clone(),
        body_mass_kg: input.body_mass_kg,
        body_radius_m: input.body_radius_m,
        surface_gravity_m_s2: surface_gravity,
        crust_mass_kg: crust_mass,
        crust_mass_fraction_of_body: crust_mass / input.body_mass_kg,
        regional_coverage_error: coverage_sum - 1.0,
        regions,
        caveats: vec![
            "Crust grain density uses a pressure- and temperature-dependent condensed-material EOS; detailed mineral-specific EOS and phase transitions remain represented by broad rock-family proxies.".into(),
            "Layer pressure uses a local constant-gravity hydrostatic approximation; lateral stress, tectonics, flexure and isostatic compensation are not resolved.".into(),
            "Regional coverage fractions weight spherical-shell masses; region boundaries and lateral material transport are not modeled.".into(),
            "Porosity reduces bulk density but pore-fluid composition and pressure-dependent pore collapse are not represented.".into(),
            "Layer temperatures are explicit boundary inputs to the EOS; heat transport and geothermal evolution are handled by separate generation-time thermal coupling.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PlanetaryCrustInput {
        PlanetaryCrustInput {
            body_id: "test-terrestrial".into(),
            body_mass_kg: 5.9722e24,
            body_radius_m: 6.371e6,
            regions: vec![
                CrustRegionInput {
                    id: "continental".into(),
                    surface_coverage_fraction: 0.3,
                    layers: vec![
                        CrustLayerInput { id: "soil-regolith".into(), rock: RockType::Granite, thickness_m: 2_000.0, porosity: 0.12, top_temperature_k: 288.0, bottom_temperature_k: 310.0 },
                        CrustLayerInput { id: "upper-crust".into(), rock: RockType::Granite, thickness_m: 18_000.0, porosity: 0.02, top_temperature_k: 310.0, bottom_temperature_k: 650.0 },
                        CrustLayerInput { id: "lower-crust".into(), rock: RockType::Gabbro, thickness_m: 15_000.0, porosity: 0.005, top_temperature_k: 650.0, bottom_temperature_k: 900.0 },
                    ],
                },
                CrustRegionInput {
                    id: "oceanic".into(),
                    surface_coverage_fraction: 0.7,
                    layers: vec![
                        CrustLayerInput { id: "sediment-basalt-cover".into(), rock: RockType::Basalt, thickness_m: 1_000.0, porosity: 0.08, top_temperature_k: 275.0, bottom_temperature_k: 400.0 },
                        CrustLayerInput { id: "oceanic-basalt".into(), rock: RockType::Basalt, thickness_m: 6_000.0, porosity: 0.01, top_temperature_k: 400.0, bottom_temperature_k: 900.0 },
                        CrustLayerInput { id: "gabbroic-crust".into(), rock: RockType::Gabbro, thickness_m: 1_000.0, porosity: 0.002, top_temperature_k: 900.0, bottom_temperature_k: 1_050.0 },
                    ],
                },
            ],
        }
    }

    #[test]
    fn regional_crust_mass_and_coverage_close() {
        let result = build_planetary_crust(&sample()).unwrap();
        assert!((result.regional_coverage_error).abs() < 1e-10);
        assert!(result.crust_mass_kg > 0.0);
        assert!(result.crust_mass_kg < result.body_mass_kg);
        assert!((result.crust_mass_fraction_of_body - result.crust_mass_kg / result.body_mass_kg).abs() < 1e-12);
    }

    #[test]
    fn pressure_increases_with_depth_and_layer_boundaries_join() {
        let result = build_planetary_crust(&sample()).unwrap();
        for region in result.regions {
            for pair in region.layers.windows(2) {
                assert!((pair[0].inner_radius_m - pair[1].outer_radius_m).abs() < 1e-8);
                assert!((pair[0].pressure_at_bottom_pa - pair[1].pressure_at_top_pa).abs() < 1e-6);
                assert!(pair[1].pressure_at_bottom_pa > pair[1].pressure_at_top_pa);
            }
        }
    }

    #[test]
    fn mineral_and_elemental_composition_is_available_per_layer() {
        let result = build_planetary_crust(&sample()).unwrap();
        let layer = &result.regions[0].layers[0];
        let sum: f64 = layer.elemental_mass_fractions.iter().map(|x| x.mass_fraction).sum();
        assert!((sum - 1.0).abs() < 1e-10);
        assert!(!layer.grain_mixture.mineral_fractions.is_empty());
    }

    #[test]
    fn surface_offset_moves_crust_below_deposits() {
        let input = sample();
        let offsets = vec![120.0, 35.0];
        let result = build_planetary_crust_with_surface_offsets(&input, &offsets).unwrap();
        assert!((result.regions[0].layers[0].outer_radius_m - (input.body_radius_m - 120.0)).abs() < 1e-8);
        assert!((result.regions[1].layers[0].outer_radius_m - (input.body_radius_m - 35.0)).abs() < 1e-8);
    }

    #[test]
    fn crust_eos_density_responds_to_pressure_and_temperature() {
        let baseline = build_planetary_crust(&sample()).unwrap();
        let baseline_layer = &baseline.regions[0].layers[2];

        let mut hotter_input = sample();
        hotter_input.regions[0].layers[2].top_temperature_k += 700.0;
        hotter_input.regions[0].layers[2].bottom_temperature_k += 700.0;
        let hotter = build_planetary_crust(&hotter_input).unwrap();
        assert!(hotter.regions[0].layers[2].solid_grain_density_kg_m3
            < baseline_layer.solid_grain_density_kg_m3);

        let mut higher_pressure_input = sample();
        higher_pressure_input.body_mass_kg *= 1.5;
        let higher_pressure = build_planetary_crust(&higher_pressure_input).unwrap();
        assert!(higher_pressure.regions[0].layers[2].solid_grain_density_kg_m3
            > baseline_layer.solid_grain_density_kg_m3);
    }

    #[test]
    fn rejects_incomplete_regional_coverage() {
        let mut input = sample();
        input.regions[0].surface_coverage_fraction = 0.2;
        assert!(build_planetary_crust(&input).is_err());
    }

    #[test]
    fn rejects_crust_thicker_than_the_body() {
        let mut input = sample();
        input.regions[0].layers[0].thickness_m = input.body_radius_m;
        assert!(build_planetary_crust(&input).is_err());
    }

    #[test]
    fn rejects_excessive_porosity() {
        let mut input = sample();
        input.regions[0].layers[0].porosity = 0.95;
        assert!(build_planetary_crust(&input).is_err());
    }
}
