//! Conservative one-dimensional thermal coupling of surface, crust and upper mantle.
//!
//! The model advances a representative vertical column per square metre. It uses
//! explicit finite-volume conduction and externally supplied surface/basal heat fluxes.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ThermalLayerDomain {
    Surface,
    Crust,
    Lithosphere,
    UpperMantle,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryThermalLayerInput {
    pub id: String,
    pub domain: ThermalLayerDomain,
    pub thickness_m: f64,
    pub density_kg_m3: f64,
    pub specific_heat_j_kg_k: f64,
    pub thermal_conductivity_w_mk: f64,
    pub temperature_k: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryThermalCouplingInput {
    pub body_id: String,
    pub timestep_seconds: f64,
    /// Net external energy flux entering the top surface, W/m².
    pub surface_net_heat_flux_w_m2: f64,
    /// Internal/geothermal heat entering through the base of the deepest modelled layer, W/m².
    pub basal_internal_heat_flux_w_m2: f64,
    /// Layers must be ordered from the surface downward into the upper mantle.
    pub layers: Vec<PlanetaryThermalLayerInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryThermalLayerSnapshot {
    pub id: String,
    pub domain: ThermalLayerDomain,
    pub areal_heat_capacity_j_m2_k: f64,
    pub temperature_before_k: f64,
    pub temperature_after_k: f64,
    pub conductive_energy_change_j_m2: f64,
    pub external_energy_change_j_m2: f64,
    pub net_energy_change_j_m2: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryThermalCouplingSnapshot {
    pub body_id: String,
    pub timestep_seconds: f64,
    pub layers: Vec<PlanetaryThermalLayerSnapshot>,
    pub surface_energy_input_j_m2: f64,
    pub basal_internal_energy_input_j_m2: f64,
    pub total_external_energy_input_j_m2: f64,
    pub initial_column_energy_j_m2: f64,
    pub final_column_energy_j_m2: f64,
    pub energy_closure_error_j_m2: f64,
    pub energy_closure_relative_error: f64,
    pub maximum_stability_ratio: f64,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value > 0.0 { Ok(()) }
    else { Err(format!("{name} must be finite and positive.")) }
}

fn finite(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() { Ok(()) }
    else { Err(format!("{name} must be finite.")) }
}

/// Advance a coupled surface-crust-upper-mantle column using conservative conduction.
pub fn evolve_planetary_thermal_coupling(
    input: &PlanetaryThermalCouplingInput,
) -> Result<PlanetaryThermalCouplingSnapshot, String> {
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    positive(input.timestep_seconds, "timestepSeconds")?;
    finite(input.surface_net_heat_flux_w_m2, "surfaceNetHeatFluxWM2")?;
    finite(input.basal_internal_heat_flux_w_m2, "basalInternalHeatFluxWM2")?;
    if input.layers.is_empty() {
        return Err("At least one thermal layer is required.".into());
    }
    if input.layers[0].domain != ThermalLayerDomain::Surface {
        return Err("The first thermal layer must represent the surface.".into());
    }
    // Enforce surface -> crust -> optional lithosphere -> upper mantle.
    let mut stage = 0_u8;
    let mut crust_count = 0_usize;
    let mut mantle_count = 0_usize;
    for (index, layer) in input.layers.iter().enumerate() {
        let next_stage = match layer.domain {
            ThermalLayerDomain::Surface if index == 0 && stage == 0 => 0,
            ThermalLayerDomain::Crust if stage <= 1 => { crust_count += 1; 1 },
            ThermalLayerDomain::Lithosphere if stage >= 1 && stage <= 2 => 2,
            ThermalLayerDomain::UpperMantle if stage >= 1 => { mantle_count += 1; 3 },
            _ => return Err("Thermal layers must be ordered as one surface layer, one or more crust layers, optional lithosphere layers, then one or more upper-mantle layers.".into()),
        };
        if index > 0 && layer.domain == ThermalLayerDomain::Surface {
            return Err("Only the first thermal layer may represent the surface.".into());
        }
        stage = next_stage;
    }
    if crust_count == 0 || mantle_count == 0 || stage != 3 {
        return Err("At least one crust layer followed by one or more upper-mantle layers is required; lithosphere layers are optional.".into());
    }

    let mut ids = BTreeSet::new();
    let mut capacities = Vec::with_capacity(input.layers.len());
    let mut conductances = Vec::with_capacity(input.layers.len().saturating_sub(1));
    let mut initial_energy = 0.0;
    let mut maximum_stability_ratio: f64 = 0.0;

    for layer in &input.layers {
        if layer.id.trim().is_empty() || !ids.insert(layer.id.clone()) {
            return Err("Thermal layer IDs must be non-empty and unique.".into());
        }
        positive(layer.thickness_m, "layerThicknessM")?;
        positive(layer.density_kg_m3, "layerDensityKgM3")?;
        positive(layer.specific_heat_j_kg_k, "specificHeatJkgK")?;
        positive(layer.thermal_conductivity_w_mk, "thermalConductivityWMK")?;
        positive(layer.temperature_k, "layerTemperatureK")?;
        let areal_capacity = layer.thickness_m * layer.density_kg_m3 * layer.specific_heat_j_kg_k;
        if !areal_capacity.is_finite() || areal_capacity <= 0.0 {
            return Err(format!("Thermal capacity for layer '{}' is invalid.", layer.id));
        }
        capacities.push(areal_capacity);
        initial_energy += areal_capacity * layer.temperature_k;
    }

    for pair in input.layers.windows(2) {
        let upper = &pair[0];
        let lower = &pair[1];
        let resistance = 0.5 * upper.thickness_m / upper.thermal_conductivity_w_mk
            + 0.5 * lower.thickness_m / lower.thermal_conductivity_w_mk;
        let conductance = 1.0 / resistance;
        if !conductance.is_finite() || conductance <= 0.0 {
            return Err("A thermal interface has invalid conductive resistance.".into());
        }
        conductances.push(conductance);
    }

    // Conservative explicit-step stability bound for every finite-volume node.
    for index in 0..input.layers.len() {
        let mut sum_conductance = 0.0;
        if index > 0 { sum_conductance += conductances[index - 1]; }
        if index < conductances.len() { sum_conductance += conductances[index]; }
        let ratio = input.timestep_seconds * sum_conductance / capacities[index];
        maximum_stability_ratio = maximum_stability_ratio.max(ratio);
    }
    if maximum_stability_ratio > 0.5 {
        return Err(format!(
            "Thermal timestep is unstable: maximum stability ratio {maximum_stability_ratio:.6} exceeds 0.5; reduce timestepSeconds."
        ));
    }

    let mut energy_changes = vec![0.0; input.layers.len()];
    let mut external_changes = vec![0.0; input.layers.len()];
    let surface_energy_input = input.surface_net_heat_flux_w_m2 * input.timestep_seconds;
    let basal_energy_input = input.basal_internal_heat_flux_w_m2 * input.timestep_seconds;
    external_changes[0] += surface_energy_input;
    let last = input.layers.len() - 1;
    external_changes[last] += basal_energy_input;

    for (index, conductance) in conductances.iter().enumerate() {
        let flux_down = conductance
            * (input.layers[index].temperature_k - input.layers[index + 1].temperature_k);
        let transferred_energy = flux_down * input.timestep_seconds;
        energy_changes[index] -= transferred_energy;
        energy_changes[index + 1] += transferred_energy;
    }

    let mut snapshots = Vec::with_capacity(input.layers.len());
    let mut final_energy = 0.0;
    for (index, layer) in input.layers.iter().enumerate() {
        let net_change = energy_changes[index] + external_changes[index];
        let after = layer.temperature_k + net_change / capacities[index];
        if !after.is_finite() || after <= 0.0 {
            return Err(format!("Thermal update produced a non-physical temperature in layer '{}'.", layer.id));
        }
        final_energy += capacities[index] * after;
        snapshots.push(PlanetaryThermalLayerSnapshot {
            id: layer.id.clone(),
            domain: layer.domain,
            areal_heat_capacity_j_m2_k: capacities[index],
            temperature_before_k: layer.temperature_k,
            temperature_after_k: after,
            conductive_energy_change_j_m2: energy_changes[index],
            external_energy_change_j_m2: external_changes[index],
            net_energy_change_j_m2: net_change,
        });
    }

    let total_external = surface_energy_input + basal_energy_input;
    let closure = final_energy - initial_energy - total_external;
    let closure_scale = initial_energy.abs().max(final_energy.abs()).max(total_external.abs()).max(1.0);
    let relative_error = closure.abs() / closure_scale;

    Ok(PlanetaryThermalCouplingSnapshot {
        body_id: input.body_id.clone(),
        timestep_seconds: input.timestep_seconds,
        layers: snapshots,
        surface_energy_input_j_m2: surface_energy_input,
        basal_internal_energy_input_j_m2: basal_energy_input,
        total_external_energy_input_j_m2: total_external,
        initial_column_energy_j_m2: initial_energy,
        final_column_energy_j_m2: final_energy,
        energy_closure_error_j_m2: closure,
        energy_closure_relative_error: relative_error,
        maximum_stability_ratio,
        caveats: vec![
            "This is a one-dimensional representative column per square metre; lateral and regional heat transport are not modelled.".into(),
            "Layer heat capacities and conductivities are effective bulk inputs; phase changes, latent heat, melting and temperature-dependent properties are omitted.".into(),
            "Surface net heat flux and basal internal heat flux are external boundary conditions; callers must avoid double-counting atmospheric radiation or volcanic heating.".into(),
            "Explicit finite-volume conduction requires the reported stability ratio to remain at or below 0.5.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PlanetaryThermalCouplingInput {
        PlanetaryThermalCouplingInput {
            body_id: "thermal-world".into(),
            timestep_seconds: 60.0,
            surface_net_heat_flux_w_m2: 0.0,
            basal_internal_heat_flux_w_m2: 0.0,
            layers: vec![
                PlanetaryThermalLayerInput {
                    id: "surface".into(), domain: ThermalLayerDomain::Surface,
                    thickness_m: 0.1, density_kg_m3: 1500.0,
                    specific_heat_j_kg_k: 800.0, thermal_conductivity_w_mk: 0.5,
                    temperature_k: 300.0,
                },
                PlanetaryThermalLayerInput {
                    id: "crust".into(), domain: ThermalLayerDomain::Crust,
                    thickness_m: 1000.0, density_kg_m3: 2800.0,
                    specific_heat_j_kg_k: 900.0, thermal_conductivity_w_mk: 2.5,
                    temperature_k: 500.0,
                },
                PlanetaryThermalLayerInput {
                    id: "upper-mantle".into(), domain: ThermalLayerDomain::UpperMantle,
                    thickness_m: 10000.0, density_kg_m3: 3300.0,
                    specific_heat_j_kg_k: 1200.0, thermal_conductivity_w_mk: 4.0,
                    temperature_k: 1200.0,
                },
            ],
        }
    }

    #[test]
    fn uniform_column_without_sources_remains_unchanged() {
        let mut input = sample();
        for layer in &mut input.layers { layer.temperature_k = 400.0; }
        let result = evolve_planetary_thermal_coupling(&input).unwrap();
        assert!(result.layers.iter().all(|layer| (layer.temperature_after_k - 400.0).abs() < 1e-10));
        assert!(result.energy_closure_error_j_m2.abs() < 1e-5);
    }

    #[test]
    fn conduction_moves_heat_from_hot_mantle_toward_cool_surface_and_conserves_energy() {
        let result = evolve_planetary_thermal_coupling(&sample()).unwrap();
        assert!(result.layers[0].conductive_energy_change_j_m2 > 0.0);
        assert!(result.layers[1].conductive_energy_change_j_m2 < 0.0);
        assert!(result.layers[2].conductive_energy_change_j_m2 < 0.0);
        assert!(result.energy_closure_relative_error < 1e-12);
    }

    #[test]
    fn boundary_heat_fluxes_change_total_energy_by_the_expected_amount() {
        let mut input = sample();
        input.surface_net_heat_flux_w_m2 = 120.0;
        input.basal_internal_heat_flux_w_m2 = 0.08;
        let result = evolve_planetary_thermal_coupling(&input).unwrap();
        let expected = (120.0 + 0.08) * input.timestep_seconds;
        assert!((result.total_external_energy_input_j_m2 - expected).abs() < 1e-9);
        assert!(result.energy_closure_relative_error < 1e-12);
    }

    #[test]
    fn rejects_explicit_timestep_that_violates_stability_bound() {
        let mut input = sample();
        input.timestep_seconds = 1.0e9;
        assert!(evolve_planetary_thermal_coupling(&input).is_err());
    }

    #[test]
    fn rejects_missing_domains_and_duplicate_ids() {
        let mut input = sample();
        input.layers[1].domain = ThermalLayerDomain::UpperMantle;
        assert!(evolve_planetary_thermal_coupling(&input).is_err());

        let mut input = sample();
        input.layers.push(PlanetaryThermalLayerInput {
            id: "late-crust".into(), domain: ThermalLayerDomain::Crust,
            thickness_m: 10.0, density_kg_m3: 2800.0,
            specific_heat_j_kg_k: 900.0, thermal_conductivity_w_mk: 2.5,
            temperature_k: 600.0,
        });
        assert!(evolve_planetary_thermal_coupling(&input).is_err());

        let mut input = sample();
        input.layers[1].id = "surface".into();
        assert!(evolve_planetary_thermal_coupling(&input).is_err());
    }
}
