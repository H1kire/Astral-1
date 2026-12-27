use crate::planetary_cloud_microphysics::{
    evolve_cloud_microphysics, CloudMicrophysicsInput, CloudMicrophysicsSnapshot, CloudSpecies,
};
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericColumnLayerInput {
    pub id: String,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub dry_gas_mass_kg: f64,
    pub dry_gas_mean_molecular_mass_kg_per_mol: f64,
    pub vapour_mass_kg: f64,
    pub suspended_condensate_mass_kg: f64,
    pub particle_number: f64,
    pub particle_material_density_kg_m3: f64,
    pub gas_dynamic_viscosity_pa_s: f64,
    pub layer_thickness_m: f64,
    pub gravity_m_s2: f64,
    pub heat_capacity_j_per_k: f64,
    pub phase_relaxation_time_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericColumnInput {
    pub body_id: String,
    pub species: CloudSpecies,
    pub timestep_seconds: f64,
    /// Layers must be ordered from top to bottom; pressure must not decrease.
    pub layers: Vec<AtmosphericColumnLayerInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericColumnLayerSnapshot {
    pub id: String,
    pub incoming_precipitation_mass_kg: f64,
    pub temperature_before_k: f64,
    pub temperature_after_k: f64,
    pub latent_temperature_change_k: f64,
    pub heat_capacity_j_per_k: f64,
    pub microphysics: CloudMicrophysicsSnapshot,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericColumnSnapshot {
    pub body_id: String,
    pub species: CloudSpecies,
    pub timestep_seconds: f64,
    pub layers: Vec<AtmosphericColumnLayerSnapshot>,
    pub surface_precipitation_mass_kg: f64,
    pub initial_volatile_mass_kg: f64,
    pub final_atmospheric_volatile_mass_kg: f64,
    pub total_latent_energy_change_j: f64,
    pub total_mass_conservation_error_kg: f64,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

fn nonnegative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{name} must be finite and non-negative."));
    }
    Ok(())
}

/// Evolve one condensable species through an ordered vertical atmospheric column.
///
/// Precipitation from each layer is transferred to the next lower layer as
/// suspended condensate. The bottom-layer precipitation is reported as surface
/// fallout. Latent heating/cooling is applied to each layer using its bulk heat
/// capacity after that layer's phase adjustment.
pub fn evolve_atmospheric_column(
    input: &AtmosphericColumnInput,
) -> Result<AtmosphericColumnSnapshot, String> {
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    positive(input.timestep_seconds, "timestepSeconds")?;
    if input.layers.is_empty() {
        return Err("At least one atmospheric column layer is required.".into());
    }

    let mut ids = BTreeSet::new();
    let mut previous_pressure = 0.0;
    let mut incoming_precipitation = 0.0;
    let mut initial_mass = 0.0;
    let mut final_atmospheric_mass = 0.0;
    let mut total_latent_energy = 0.0;
    let mut output_layers = Vec::with_capacity(input.layers.len());

    for (index, layer) in input.layers.iter().enumerate() {
        if layer.id.trim().is_empty() || !ids.insert(layer.id.clone()) {
            return Err("Atmospheric column layer IDs must be non-empty and unique.".into());
        }
        positive(layer.pressure_pa, "pressurePa")?;
        if index > 0 && layer.pressure_pa + 1.0e-9 < previous_pressure {
            return Err("Atmospheric column layers must be ordered top-to-bottom with non-decreasing pressure.".into());
        }
        previous_pressure = layer.pressure_pa;
        positive(layer.temperature_k, "temperatureK")?;
        positive(layer.dry_gas_mass_kg, "dryGasMassKg")?;
        positive(
            layer.dry_gas_mean_molecular_mass_kg_per_mol,
            "dryGasMeanMolecularMassKgPerMol",
        )?;
        positive(layer.particle_number, "particleNumber")?;
        positive(
            layer.particle_material_density_kg_m3,
            "particleMaterialDensityKgM3",
        )?;
        positive(layer.gas_dynamic_viscosity_pa_s, "gasDynamicViscosityPaS")?;
        positive(layer.layer_thickness_m, "layerThicknessM")?;
        positive(layer.gravity_m_s2, "gravityMS2")?;
        positive(layer.heat_capacity_j_per_k, "heatCapacityJPerK")?;
        positive(
            layer.phase_relaxation_time_seconds,
            "phaseRelaxationTimeSeconds",
        )?;
        nonnegative(layer.vapour_mass_kg, "vapourMassKg")?;
        nonnegative(
            layer.suspended_condensate_mass_kg,
            "suspendedCondensateMassKg",
        )?;

        initial_mass += layer.vapour_mass_kg + layer.suspended_condensate_mass_kg;
        let temperature_before = layer.temperature_k;
        let total_cloud_for_step =
            layer.suspended_condensate_mass_kg + incoming_precipitation;

        let microphysics = evolve_cloud_microphysics(&CloudMicrophysicsInput {
            body_id: input.body_id.clone(),
            layer_id: layer.id.clone(),
            species: input.species,
            pressure_pa: layer.pressure_pa,
            temperature_k: temperature_before,
            dry_gas_mass_kg: layer.dry_gas_mass_kg,
            dry_gas_mean_molecular_mass_kg_per_mol: layer
                .dry_gas_mean_molecular_mass_kg_per_mol,
            vapour_mass_kg: layer.vapour_mass_kg,
            suspended_condensate_mass_kg: total_cloud_for_step,
            particle_number: layer.particle_number,
            particle_material_density_kg_m3: layer.particle_material_density_kg_m3,
            gas_dynamic_viscosity_pa_s: layer.gas_dynamic_viscosity_pa_s,
            layer_thickness_m: layer.layer_thickness_m,
            gravity_m_s2: layer.gravity_m_s2,
            timestep_seconds: input.timestep_seconds,
            phase_relaxation_time_seconds: layer.phase_relaxation_time_seconds,
        })?;

        let delta_temperature =
            microphysics.latent_energy_change_j / layer.heat_capacity_j_per_k;
        let temperature_after = temperature_before + delta_temperature;
        if !temperature_after.is_finite() || temperature_after <= 0.0 {
            return Err(format!(
                "Latent heat feedback produced a non-physical temperature in layer '{}'.",
                layer.id
            ));
        }

        final_atmospheric_mass += microphysics.final_vapour_mass_kg
            + microphysics.final_suspended_condensate_mass_kg;
        total_latent_energy += microphysics.latent_energy_change_j;
        let precipitation_out = microphysics.precipitated_mass_kg;

        output_layers.push(AtmosphericColumnLayerSnapshot {
            id: layer.id.clone(),
            incoming_precipitation_mass_kg: incoming_precipitation,
            temperature_before_k: temperature_before,
            temperature_after_k: temperature_after,
            latent_temperature_change_k: delta_temperature,
            heat_capacity_j_per_k: layer.heat_capacity_j_per_k,
            microphysics,
        });
        incoming_precipitation = precipitation_out;
    }

    let surface_precipitation = incoming_precipitation;
    let total_mass_error =
        initial_mass - (final_atmospheric_mass + surface_precipitation);

    Ok(AtmosphericColumnSnapshot {
        body_id: input.body_id.clone(),
        species: input.species,
        timestep_seconds: input.timestep_seconds,
        layers: output_layers,
        surface_precipitation_mass_kg: surface_precipitation,
        initial_volatile_mass_kg: initial_mass,
        final_atmospheric_volatile_mass_kg: final_atmospheric_mass,
        total_latent_energy_change_j: total_latent_energy,
        total_mass_conservation_error_kg: total_mass_error,
        caveats: vec![
            "This is a one-dimensional, single-species column closure. Run it separately for each condensable species; cross-species chemistry and competition for gas partial pressure are not coupled.".into(),
            "Layers are advanced top-to-bottom once per timestep. Precipitation is transferred to the next layer as condensate; re-evaporation is approximated only by that lower layer's saturation adjustment.".into(),
            "Latent heat changes each layer temperature using a prescribed bulk heat capacity, but radiative transfer, convective mixing, advection and inter-layer heat conduction are not solved.".into(),
            "Cloud particle number is prescribed per layer; nucleation, coalescence, size distributions, turbulent transport and non-Stokes drag remain unresolved.".into(),
            "The timestep is explicit and should be kept small enough for the intended atmospheric evolution timescale.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn layer(id: &str, pressure: f64, temperature: f64) -> AtmosphericColumnLayerInput {
        AtmosphericColumnLayerInput {
            id: id.into(),
            pressure_pa: pressure,
            temperature_k: temperature,
            dry_gas_mass_kg: 1.0e6,
            dry_gas_mean_molecular_mass_kg_per_mol: 0.029,
            vapour_mass_kg: 1.0e5,
            suspended_condensate_mass_kg: 2.0e4,
            particle_number: 1.0e12,
            particle_material_density_kg_m3: 1000.0,
            gas_dynamic_viscosity_pa_s: 1.8e-5,
            layer_thickness_m: 2000.0,
            gravity_m_s2: 9.81,
            heat_capacity_j_per_k: 1.0e9,
            phase_relaxation_time_seconds: 1200.0,
        }
    }

    fn sample() -> AtmosphericColumnInput {
        AtmosphericColumnInput {
            body_id: "column-world".into(),
            species: CloudSpecies::Water,
            timestep_seconds: 600.0,
            layers: vec![
                layer("upper", 20_000.0, 250.0),
                layer("middle", 50_000.0, 265.0),
                layer("lower", 100_000.0, 280.0),
            ],
        }
    }

    #[test]
    fn conserves_mass_across_the_complete_column() {
        let result = evolve_atmospheric_column(&sample()).unwrap();
        assert!(result.total_mass_conservation_error_kg.abs() < 1.0e-7);
        assert!((result.initial_volatile_mass_kg
            - result.final_atmospheric_volatile_mass_kg
            - result.surface_precipitation_mass_kg)
            .abs()
            < 1.0e-7);
    }

    #[test]
    fn upper_layer_precipitation_is_transferred_to_the_next_layer() {
        let mut input = sample();
        for layer in &mut input.layers {
            layer.particle_number = 1.0;
            layer.layer_thickness_m = 1.0;
        }
        let result = evolve_atmospheric_column(&input).unwrap();
        assert!(result.layers[0].microphysics.precipitated_mass_kg > 0.0);
        assert_eq!(
            result.layers[1].incoming_precipitation_mass_kg,
            result.layers[0].microphysics.precipitated_mass_kg
        );
        assert_eq!(
            result.layers[2].incoming_precipitation_mass_kg,
            result.layers[1].microphysics.precipitated_mass_kg
        );
    }

    #[test]
    fn condensation_latent_heat_warms_the_layer() {
        let result = evolve_atmospheric_column(&sample()).unwrap();
        assert!(result.layers[0].microphysics.latent_energy_change_j > 0.0);
        assert!(result.layers[0].temperature_after_k > result.layers[0].temperature_before_k);
    }

    #[test]
    fn evaporation_latent_heat_cools_the_layer() {
        let mut input = sample();
        input.layers[0].temperature_k = 300.0;
        input.layers[0].vapour_mass_kg = 0.01;
        let result = evolve_atmospheric_column(&input).unwrap();
        assert!(result.layers[0].microphysics.latent_energy_change_j < 0.0);
        assert!(result.layers[0].temperature_after_k < result.layers[0].temperature_before_k);
    }

    #[test]
    fn rejects_non_monotonic_pressure_order() {
        let mut input = sample();
        input.layers.swap(0, 1);
        assert!(evolve_atmospheric_column(&input).is_err());
    }

    #[test]
    fn rejects_duplicate_layer_ids() {
        let mut input = sample();
        input.layers[1].id = input.layers[0].id.clone();
        assert!(evolve_atmospheric_column(&input).is_err());
    }
}
