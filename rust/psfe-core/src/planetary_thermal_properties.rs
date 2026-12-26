//! Derive effective thermal properties and build a solid-body heat-flow column.
//!
//! Mineral values are representative game-scale reference values, not a high-pressure
//! thermodynamic database. The adapter intentionally reports its mixing assumptions
//! and current lithosphere limitation instead of silently filling missing properties.

use serde::{Deserialize, Serialize};

use crate::planetary_materials::{rock_catalog, Mineral, RockType};
use crate::planetary_structure::PlanetaryStructureAssemblySnapshot;
use crate::planetary_surface_materials::SurfaceMaterialKind;
use crate::planetary_surface_phase_change::{
    surface_phase_specific_enthalpy_j_kg, surface_phase_state_from_enthalpy,
    SurfacePhaseChangeParameters,
};
use crate::planetary_thermal_coupling::{
    PlanetaryThermalCouplingInput, PlanetaryThermalCouplingSnapshot,
    PlanetaryThermalLayerInput, PlanetaryThermalLayerSnapshot, ThermalLayerDomain,
};

/// Material law assigned to a crust or lithosphere layer for repeated thermal steps.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TemperatureDependentRockLayer {
    pub layer_id: String,
    pub rock: RockType,
    pub porosity: f64,
}

/// Material law assigned to a surface deposit for repeated thermal steps.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TemperatureDependentSurfaceLayer {
    pub layer_id: String,
    pub material: SurfaceMaterialKind,
    pub bulk_density_kg_m3: f64,
    pub porosity: f64,
}

/// Optional explicit phase model for a surface deposit. The liquid fraction is carried
/// between calls so latent heat is not lost when the simulation advances in steps.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TemperatureDependentSurfacePhaseLayer {
    pub parameters: SurfacePhaseChangeParameters,
    pub liquid_mass_fraction: f64,
}

/// Result of one conservative thermal step plus the updated state for the next step.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TemperatureDependentThermalStep {
    pub coupling: PlanetaryThermalCouplingSnapshot,
    pub next_input: PlanetaryThermalCouplingInput,
    /// Updated phase state; pass this list to the next phase-aware step.
    pub next_surface_phase_layers: Vec<TemperatureDependentSurfacePhaseLayer>,
}

/// Complete request for a phase-aware thermal step, suitable for the WASM boundary.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryThermalPhaseStepInput {
    pub thermal_input: PlanetaryThermalCouplingInput,
    pub rock_layers: Vec<TemperatureDependentRockLayer>,
    pub surface_layers: Vec<TemperatureDependentSurfaceLayer>,
    pub phase_layers: Vec<TemperatureDependentSurfacePhaseLayer>,
}

/// Integrate the bounded game-scale heat-capacity law from 300 K to obtain
/// specific enthalpy (J/kg). The upper clamp is integrated as a constant-cp tail.
fn rock_specific_enthalpy_j_kg(reference_cp_j_kg_k: f64, temperature_k: f64) -> Result<f64, String> {
    if !reference_cp_j_kg_k.is_finite() || reference_cp_j_kg_k <= 0.0
        || !temperature_k.is_finite() || temperature_k <= 0.0 {
        return Err("Rock enthalpy requires finite positive reference heat capacity and temperature.".into());
    }
    let delta = temperature_k - 300.0;
    let enthalpy = if delta <= 5_000.0 {
        reference_cp_j_kg_k * (delta + 0.5e-4 * delta * delta)
    } else {
        let at_clamp = reference_cp_j_kg_k * (5_000.0 + 0.5e-4 * 5_000.0_f64.powi(2));
        at_clamp + reference_cp_j_kg_k * 1.5 * (delta - 5_000.0)
    };
    if enthalpy.is_finite() { Ok(enthalpy) } else { Err("Rock enthalpy calculation overflowed.".into()) }
}

fn rock_temperature_from_enthalpy(reference_cp_j_kg_k: f64, target_enthalpy_j_kg: f64) -> Result<f64, String> {
    if !target_enthalpy_j_kg.is_finite() { return Err("Target rock enthalpy must be finite.".into()); }
    let mut low = 1.0e-9_f64;
    let mut high = 600.0_f64;
    while rock_specific_enthalpy_j_kg(reference_cp_j_kg_k, high)? < target_enthalpy_j_kg {
        high *= 2.0;
        if !high.is_finite() || high > 1.0e9 {
            return Err("Could not bracket the temperature for the requested rock enthalpy.".into());
        }
    }
    for _ in 0..96 {
        let middle = 0.5 * (low + high);
        if rock_specific_enthalpy_j_kg(reference_cp_j_kg_k, middle)? < target_enthalpy_j_kg {
            low = middle;
        } else { high = middle; }
    }
    let temperature = 0.5 * (low + high);
    if temperature.is_finite() && temperature > 0.0 { Ok(temperature) }
    else { Err("Enthalpy inversion produced a non-physical rock temperature.".into()) }
}

/// Preserve the original rock-only entry point for existing callers.
pub fn evolve_planetary_thermal_coupling_with_rock_temperature(
    input: &PlanetaryThermalCouplingInput,
    rock_layers: &[TemperatureDependentRockLayer],
) -> Result<TemperatureDependentThermalStep, String> {
    evolve_planetary_thermal_coupling_with_material_temperature(input, rock_layers, &[])
}

/// Advance a conservative thermal step with temperature-dependent rock and surface
/// material laws. Both classes use enthalpy-conservative temperature inversion.
pub fn evolve_planetary_thermal_coupling_with_material_temperature(
    input: &PlanetaryThermalCouplingInput,
    rock_layers: &[TemperatureDependentRockLayer],
    surface_layers: &[TemperatureDependentSurfaceLayer],
) -> Result<TemperatureDependentThermalStep, String> {
    evolve_planetary_thermal_coupling_with_surface_phase_change(input, rock_layers, surface_layers, &[])
}

/// Phase-aware variant. Phase models are opt-in and only explicitly identified H2O ice
/// or snow/frost layers are currently supported.
pub fn evolve_planetary_thermal_coupling_with_surface_phase_change(
    input: &PlanetaryThermalCouplingInput,
    rock_layers: &[TemperatureDependentRockLayer],
    surface_layers: &[TemperatureDependentSurfaceLayer],
    phase_layers: &[TemperatureDependentSurfacePhaseLayer],
) -> Result<TemperatureDependentThermalStep, String> {
    use std::collections::{BTreeMap, BTreeSet};
    if input.body_id.trim().is_empty() || !input.timestep_seconds.is_finite()
        || input.timestep_seconds <= 0.0 || !input.surface_net_heat_flux_w_m2.is_finite()
        || !input.basal_internal_heat_flux_w_m2.is_finite() || input.layers.is_empty() {
        return Err("Thermal input has invalid timestep, boundary flux, body ID, or empty layers.".into());
    }
    if input.layers[0].domain != ThermalLayerDomain::Surface {
        return Err("The first thermal layer must represent the surface.".into());
    }
    let mut stage = 0_u8;
    let mut surface_count = 0_usize;
    let mut crust_count = 0_usize;
    let mut mantle_count = 0_usize;
    for layer in &input.layers {
        let next_stage = match layer.domain {
            ThermalLayerDomain::Surface if stage == 0 => { surface_count += 1; 0 },
            ThermalLayerDomain::Crust if stage <= 1 => { crust_count += 1; 1 },
            ThermalLayerDomain::Lithosphere if stage >= 1 && stage <= 2 => 2,
            ThermalLayerDomain::UpperMantle if stage >= 1 => { mantle_count += 1; 3 },
            _ => return Err("Thermal layers must be ordered as a contiguous surface stack, crust, optional lithosphere, then upper mantle.".into()),
        };
        stage = next_stage;
    }
    if surface_count == 0 {
        return Err("At least one surface layer is required before the crust.".into());
    }
    if crust_count == 0 || mantle_count == 0 || stage != 3 {
        return Err("At least one crust and one upper-mantle layer are required.".into());
    }

    let mut models = BTreeMap::new();
    for model in rock_layers {
        if model.layer_id.trim().is_empty() || models.insert(model.layer_id.clone(), model).is_some() {
            return Err("Temperature-dependent rock layer IDs must be non-empty and unique.".into());
        }
    }
    let mut surface_models = BTreeMap::new();
    for model in surface_layers {
        if model.layer_id.trim().is_empty()
            || surface_models.insert(model.layer_id.clone(), model).is_some() {
            return Err("Temperature-dependent surface layer IDs must be non-empty and unique.".into());
        }
        if !model.bulk_density_kg_m3.is_finite() || model.bulk_density_kg_m3 <= 0.0
            || !model.porosity.is_finite() || !(0.0..=0.95).contains(&model.porosity) {
            return Err(format!("Surface material model '{}' has invalid density or porosity.", model.layer_id));
        }
    }
    let mut phase_models = BTreeMap::new();
    for (index, model) in phase_layers.iter().enumerate() {
        model.parameters.validate()?;
        if !model.liquid_mass_fraction.is_finite() || !(0.0..=1.0).contains(&model.liquid_mass_fraction)
            || phase_models.insert(model.parameters.layer_id.clone(), (index, model)).is_some() {
            return Err("Surface phase models require unique layer IDs and liquid fractions in [0, 1].".into());
        }
        let surface_model = surface_models.get(&model.parameters.layer_id)
            .ok_or_else(|| format!("Phase model '{}' requires a matching surface material model.", model.parameters.layer_id))?;
        if surface_model.material != model.parameters.material {
            return Err(format!("Phase model '{}' material must match its surface material model.", model.parameters.layer_id));
        }
    }
    let mut ids = BTreeSet::new();
    let mut reference_cps = Vec::with_capacity(input.layers.len());
    let mut surface_kinds = Vec::with_capacity(input.layers.len());
    let mut conductivities = Vec::with_capacity(input.layers.len());
    let mut areal_masses = Vec::with_capacity(input.layers.len());
    let mut capacities = Vec::with_capacity(input.layers.len());
    let mut initial_energy = 0.0;

    for layer in &input.layers {
        if layer.id.trim().is_empty() || !ids.insert(layer.id.clone()) {
            return Err("Thermal layer IDs must be non-empty and unique.".into());
        }
        for (value, name) in [
            (layer.thickness_m, "layerThicknessM"),
            (layer.density_kg_m3, "layerDensityKgM3"),
            (layer.specific_heat_j_kg_k, "specificHeatJkgK"),
            (layer.thermal_conductivity_w_mk, "thermalConductivityWMK"),
            (layer.temperature_k, "layerTemperatureK"),
        ] {
            if !value.is_finite() || value <= 0.0 { return Err(format!("{name} must be finite and positive.")); }
        }
        let mass = layer.thickness_m * layer.density_kg_m3;
        if !mass.is_finite() || mass <= 0.0 { return Err(format!("Areal mass for '{}' is invalid.", layer.id)); }
        areal_masses.push(mass);
        if let Some(model) = surface_models.get(&layer.id) {
            if layer.domain != ThermalLayerDomain::Surface {
                return Err(format!("Surface material model '{}' must target the surface layer.", layer.id));
            }
            if (layer.density_kg_m3 - model.bulk_density_kg_m3).abs()
                > 1.0e-6 * layer.density_kg_m3.max(model.bulk_density_kg_m3) {
                return Err(format!("Surface material model '{}' density must match its thermal layer.", layer.id));
            }
            let reference = derive_surface_thermal_properties_at_temperature(
                model.material, model.bulk_density_kg_m3, model.porosity, 300.0,
            )?;
            let adjusted = derive_surface_thermal_properties_at_temperature(
                model.material, model.bulk_density_kg_m3, model.porosity, layer.temperature_k,
            )?;
            reference_cps.push(Some(reference.specific_heat_j_kg_k));
            surface_kinds.push(Some(model.material));
            conductivities.push(adjusted.thermal_conductivity_w_mk);
            let surface_enthalpy = if let Some((_, phase)) = phase_models.get(&layer.id) {
                surface_phase_specific_enthalpy_j_kg(
                    &phase.parameters, layer.temperature_k, phase.liquid_mass_fraction,
                )?
            } else {
                surface_material_specific_enthalpy_j_kg(model.material, layer.temperature_k)?
            };
            initial_energy += mass * surface_enthalpy;
            capacities.push(mass * adjusted.specific_heat_j_kg_k);
        } else if let Some(model) = models.get(&layer.id) {
            if !matches!(layer.domain, ThermalLayerDomain::Crust | ThermalLayerDomain::Lithosphere) {
                return Err(format!("Rock model '{}' must target crust or lithosphere.", layer.id));
            }
            let reference = derive_rock_thermal_properties(model.rock, model.porosity)?;
            let adjusted = derive_rock_thermal_properties_at_temperature(model.rock, model.porosity, layer.temperature_k)?;
            reference_cps.push(Some(reference.specific_heat_j_kg_k));
            surface_kinds.push(None);
            conductivities.push(adjusted.thermal_conductivity_w_mk);
            initial_energy += mass * rock_specific_enthalpy_j_kg(reference.specific_heat_j_kg_k, layer.temperature_k)?;
            capacities.push(mass * adjusted.specific_heat_j_kg_k);
        } else {
            reference_cps.push(None);
            surface_kinds.push(None);
            conductivities.push(layer.thermal_conductivity_w_mk);
            initial_energy += mass * layer.specific_heat_j_kg_k * (layer.temperature_k - 300.0);
            capacities.push(mass * layer.specific_heat_j_kg_k);
        }
    }
    if models.keys().any(|id| !ids.contains(id)) {
        return Err("A temperature-dependent rock model references a missing thermal layer.".into());
    }
    if surface_models.keys().any(|id| !ids.contains(id)) {
        return Err("A temperature-dependent surface model references a missing thermal layer.".into());
    }
    if phase_models.keys().any(|id| !ids.contains(id)) {
        return Err("A surface phase model references a missing thermal layer.".into());
    }

    let mut conductances = Vec::with_capacity(input.layers.len().saturating_sub(1));
    for i in 0..input.layers.len().saturating_sub(1) {
        let resistance = 0.5 * input.layers[i].thickness_m / conductivities[i]
            + 0.5 * input.layers[i + 1].thickness_m / conductivities[i + 1];
        let conductance = 1.0 / resistance;
        if !conductance.is_finite() || conductance <= 0.0 { return Err("A thermal interface has invalid resistance.".into()); }
        conductances.push(conductance);
    }
    let mut maximum_stability_ratio: f64 = 0.0;
    for i in 0..input.layers.len() {
        let mut sum = 0.0;
        if i > 0 { sum += conductances[i - 1]; }
        if i < conductances.len() { sum += conductances[i]; }
        maximum_stability_ratio = maximum_stability_ratio.max(input.timestep_seconds * sum / capacities[i]);
    }
    if maximum_stability_ratio > 0.5 {
        return Err(format!("Thermal timestep is unstable: maximum stability ratio {maximum_stability_ratio:.6} exceeds 0.5; reduce timestepSeconds."));
    }

    let mut conductive = vec![0.0; input.layers.len()];
    let mut external = vec![0.0; input.layers.len()];
    let surface_energy = input.surface_net_heat_flux_w_m2 * input.timestep_seconds;
    let basal_energy = input.basal_internal_heat_flux_w_m2 * input.timestep_seconds;
    external[0] += surface_energy;
    let last = input.layers.len() - 1;
    external[last] += basal_energy;
    for (i, conductance) in conductances.iter().enumerate() {
        let transfer = conductance * (input.layers[i].temperature_k - input.layers[i + 1].temperature_k)
            * input.timestep_seconds;
        conductive[i] -= transfer;
        conductive[i + 1] += transfer;
    }

    let mut snapshots = Vec::with_capacity(input.layers.len());
    let mut next_input = input.clone();
    let mut next_surface_phase_layers = phase_layers.to_vec();
    let mut final_energy = 0.0;
    for (i, layer) in input.layers.iter().enumerate() {
        let net = conductive[i] + external[i];
        let after = if let Some((_, phase)) = phase_models.get(&layer.id) {
            let before_h = surface_phase_specific_enthalpy_j_kg(
                &phase.parameters, layer.temperature_k, phase.liquid_mass_fraction,
            )?;
            surface_phase_state_from_enthalpy(&phase.parameters, before_h + net / areal_masses[i])?.temperature_k
        } else if let Some(kind) = surface_kinds[i] {
            let before_h = surface_material_specific_enthalpy_j_kg(kind, layer.temperature_k)?;
            surface_material_temperature_from_enthalpy(kind, before_h + net / areal_masses[i])?
        } else if let Some(cp_ref) = reference_cps[i] {
            let before_h = rock_specific_enthalpy_j_kg(cp_ref, layer.temperature_k)?;
            rock_temperature_from_enthalpy(cp_ref, before_h + net / areal_masses[i])?
        } else {
            layer.temperature_k + net / capacities[i]
        };
        if !after.is_finite() || after <= 0.0 {
            return Err(format!("Thermal update produced a non-physical temperature in '{}'.", layer.id));
        }
        let h_after = if let Some((_, phase)) = phase_models.get(&layer.id) {
            let before_h = surface_phase_specific_enthalpy_j_kg(
                &phase.parameters, layer.temperature_k, phase.liquid_mass_fraction,
            )?;
            let phase_state = surface_phase_state_from_enthalpy(
                &phase.parameters, before_h + net / areal_masses[i],
            )?;
            if let Some((phase_index, _)) = phase_models.get(&layer.id) {
                next_surface_phase_layers[*phase_index].liquid_mass_fraction = phase_state.liquid_mass_fraction;
            }
            phase_state.specific_enthalpy_j_kg
        } else if let Some(kind) = surface_kinds[i] {
            surface_material_specific_enthalpy_j_kg(kind, after)?
        } else if let Some(cp_ref) = reference_cps[i] {
            rock_specific_enthalpy_j_kg(cp_ref, after)?
        } else { layer.specific_heat_j_kg_k * (after - 300.0) };
        final_energy += areal_masses[i] * h_after;
        next_input.layers[i].temperature_k = after;
        if let Some(model) = surface_models.get(&layer.id) {
            let props = derive_surface_thermal_properties_at_temperature(
                model.material, model.bulk_density_kg_m3, model.porosity, after,
            )?;
            next_input.layers[i].specific_heat_j_kg_k = props.specific_heat_j_kg_k;
            next_input.layers[i].thermal_conductivity_w_mk = props.thermal_conductivity_w_mk;
        } else if let Some(model) = models.get(&layer.id) {
            let props = derive_rock_thermal_properties_at_temperature(model.rock, model.porosity, after)?;
            next_input.layers[i].specific_heat_j_kg_k = props.specific_heat_j_kg_k;
            next_input.layers[i].thermal_conductivity_w_mk = props.thermal_conductivity_w_mk;
        }
        snapshots.push(PlanetaryThermalLayerSnapshot {
            id: layer.id.clone(), domain: layer.domain,
            areal_heat_capacity_j_m2_k: capacities[i],
            temperature_before_k: layer.temperature_k, temperature_after_k: after,
            conductive_energy_change_j_m2: conductive[i],
            external_energy_change_j_m2: external[i], net_energy_change_j_m2: net,
        });
    }
    let total_external = surface_energy + basal_energy;
    let closure = final_energy - initial_energy - total_external;
    let scale = initial_energy.abs().max(final_energy.abs()).max(total_external.abs()).max(1.0);
    let coupling = PlanetaryThermalCouplingSnapshot {
        body_id: input.body_id.clone(), timestep_seconds: input.timestep_seconds,
        layers: snapshots, surface_energy_input_j_m2: surface_energy,
        basal_internal_energy_input_j_m2: basal_energy,
        total_external_energy_input_j_m2: total_external,
        initial_column_energy_j_m2: initial_energy, final_column_energy_j_m2: final_energy,
        energy_closure_error_j_m2: closure, energy_closure_relative_error: closure.abs() / scale,
        maximum_stability_ratio,
        caveats: vec![
            "Rock heat capacity is integrated into specific enthalpy relative to 300 K and inverted after each conservative energy update.".into(),
            "The bounded cp(T) and conductivity(T) laws are game-scale approximations, not mineral-specific laboratory fits.".into(),
            "Unmodelled layers retain constant heat capacity; surface and rock material laws are bounded game-scale approximations without phase changes, latent heat, pressure dependence, anisotropy or lateral transport.".into(),
        ],
    };
    Ok(TemperatureDependentThermalStep { coupling, next_input, next_surface_phase_layers })
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EffectiveThermalProperties {
    pub specific_heat_j_kg_k: f64,
    pub thermal_conductivity_w_mk: f64,
    pub solid_matrix_density_kg_m3: f64,
    pub bulk_density_kg_m3: f64,
}

#[derive(Debug, Clone, Copy)]
struct MineralThermalReference {
    mineral: Mineral,
    density_kg_m3: f64,
    specific_heat_j_kg_k: f64,
    conductivity_w_mk: f64,
}

/// Approximate low-pressure mineral references near ordinary geological temperatures.
/// Conductivity is an effective isotropic scalar; anisotropy and pressure/temperature
/// dependence are deliberately not represented.
fn mineral_reference(mineral: Mineral) -> MineralThermalReference {
    use Mineral::*;
    let (density, cp, conductivity) = match mineral {
        Forsterite => (3270.0, 920.0, 5.0),
        Fayalite => (4390.0, 650.0, 3.0),
        Enstatite => (3200.0, 900.0, 4.0),
        Ferrosilite => (3950.0, 750.0, 3.0),
        Diopside => (3280.0, 850.0, 4.0),
        Anorthite => (2760.0, 820.0, 2.5),
        Albite => (2620.0, 790.0, 2.5),
        Orthoclase => (2560.0, 760.0, 2.3),
        Quartz => (2650.0, 730.0, 6.5),
        Magnetite => (5170.0, 670.0, 5.0),
        Hematite => (5260.0, 650.0, 11.0),
        Troilite => (4610.0, 600.0, 4.0),
        Graphite => (2260.0, 710.0, 20.0),
        WaterIce => (917.0, 2000.0, 2.2),
        Serpentine => (2550.0, 1000.0, 2.5),
        Spinel => (4600.0, 850.0, 10.0),
        Muscovite => (2830.0, 800.0, 0.7),
        Biotite => (3000.0, 850.0, 2.0),
        Tremolite => (2980.0, 800.0, 2.5),
        Calcite => (2710.0, 820.0, 3.5),
        Dolomite => (2850.0, 900.0, 5.0),
        Gypsum => (2320.0, 1000.0, 1.3),
        Kaolinite => (2600.0, 900.0, 1.5),
    };
    MineralThermalReference {
        mineral,
        density_kg_m3: density,
        specific_heat_j_kg_k: cp,
        conductivity_w_mk: conductivity,
    }
}

/// Derive a rock's effective thermal properties from its normalized mineral recipe.
///
/// Heat capacity is mass-weighted. Matrix conductivity uses a geometric mean weighted
/// by mineral volume fractions. Porosity is treated as an insulating pore phase using
/// k_bulk = k_matrix * (1 - porosity)^1.5; pore-fluid conduction is not included.
pub fn derive_rock_thermal_properties(
    rock: RockType,
    porosity: f64,
) -> Result<EffectiveThermalProperties, String> {
    if !porosity.is_finite() || !(0.0..=0.8).contains(&porosity) {
        return Err("Rock porosity must be finite and in [0, 0.8].".into());
    }
    let recipe = rock_catalog().into_iter().find(|entry| entry.rock == rock)
        .ok_or_else(|| format!("Rock {:?} is missing from the material catalogue.", rock))?;
    let mut specific_heat = 0.0;
    let mut specific_volume = 0.0;
    for part in &recipe.mineral_fractions {
        let reference = mineral_reference(part.mineral);
        specific_heat += part.mass_fraction * reference.specific_heat_j_kg_k;
        specific_volume += part.mass_fraction / reference.density_kg_m3;
    }
    if !specific_volume.is_finite() || specific_volume <= 0.0 {
        return Err("Rock mineral recipe produced an invalid specific volume.".into());
    }
    let matrix_density = 1.0 / specific_volume;
    let mut log_conductivity = 0.0;
    for part in &recipe.mineral_fractions {
        let reference = mineral_reference(part.mineral);
        let volume_fraction = (part.mass_fraction / reference.density_kg_m3) / specific_volume;
        log_conductivity += volume_fraction * reference.conductivity_w_mk.ln();
    }
    let matrix_conductivity = log_conductivity.exp();
    let bulk_density = matrix_density * (1.0 - porosity);
    let bulk_conductivity = matrix_conductivity * (1.0 - porosity).powf(1.5);
    if !specific_heat.is_finite() || specific_heat <= 0.0
        || !bulk_conductivity.is_finite() || bulk_conductivity <= 0.0
        || !bulk_density.is_finite() || bulk_density <= 0.0 {
        return Err("Derived rock thermal properties are non-physical.".into());
    }
    Ok(EffectiveThermalProperties {
        specific_heat_j_kg_k: specific_heat,
        thermal_conductivity_w_mk: bulk_conductivity,
        solid_matrix_density_kg_m3: matrix_density,
        bulk_density_kg_m3: bulk_density,
    })
}

/// Re-evaluate effective rock heat capacity and conductivity at a layer temperature.
///
/// The correction is a deliberately bounded game-scale approximation around 300 K:
/// cp grows weakly with temperature while conductivity decreases. It is not a
/// mineral-specific laboratory fit and does not model phase transitions or pressure.
pub fn derive_rock_thermal_properties_at_temperature(
    rock: RockType,
    porosity: f64,
    temperature_k: f64,
) -> Result<EffectiveThermalProperties, String> {
    if !temperature_k.is_finite() || temperature_k <= 0.0 {
        return Err("Rock temperature must be finite and positive.".into());
    }
    let mut properties = derive_rock_thermal_properties(rock, porosity)?;
    let delta_temperature = temperature_k - 300.0;
    let heat_capacity_factor = (1.0 + 1.0e-4 * delta_temperature).clamp(0.75, 1.5);
    let conductivity_factor =
        (1.0 / (1.0 + 1.5e-3 * delta_temperature)).clamp(0.35, 2.0);
    properties.specific_heat_j_kg_k *= heat_capacity_factor;
    properties.thermal_conductivity_w_mk *= conductivity_factor;
    if !properties.specific_heat_j_kg_k.is_finite()
        || properties.specific_heat_j_kg_k <= 0.0
        || !properties.thermal_conductivity_w_mk.is_finite()
        || properties.thermal_conductivity_w_mk <= 0.0
    {
        return Err("Temperature-adjusted rock thermal properties are non-physical.".into());
    }
    Ok(properties)
}

#[derive(Debug, Clone, Copy)]
struct SurfaceThermalReference {
    specific_heat_j_kg_k: f64,
    conductivity_w_mk: f64,
}

/// Effective dry/solid surface-material references. These are broad game-scale
/// classes; volatile species, pore fluid, grain contacts and sintering are unresolved.
fn surface_reference(kind: SurfaceMaterialKind) -> SurfaceThermalReference {
    use SurfaceMaterialKind::*;
    let (cp, conductivity) = match kind {
        Regolith => (800.0, 0.30),
        UnconsolidatedSediment => (900.0, 1.00),
        MineralDust => (800.0, 0.15),
        VolcanicAsh => (850.0, 0.20),
        WaterIceDeposit => (2000.0, 2.20),
        SnowOrFrost => (2100.0, 0.30),
        EvaporiteDeposit => (900.0, 1.50),
        OrganicRichDeposit => (1500.0, 0.20),
    };
    SurfaceThermalReference { specific_heat_j_kg_k: cp, conductivity_w_mk: conductivity }
}

fn derive_surface_thermal_properties(
    kind: SurfaceMaterialKind,
    bulk_density_kg_m3: f64,
    porosity: f64,
) -> Result<EffectiveThermalProperties, String> {
    if !bulk_density_kg_m3.is_finite() || bulk_density_kg_m3 <= 0.0
        || !porosity.is_finite() || !(0.0..1.0).contains(&porosity) {
        return Err("Surface thermal-property density and porosity must be physical.".into());
    }
    let reference = surface_reference(kind);
    Ok(EffectiveThermalProperties {
        specific_heat_j_kg_k: reference.specific_heat_j_kg_k,
        thermal_conductivity_w_mk: reference.conductivity_w_mk * (1.0 - porosity).powf(1.5),
        solid_matrix_density_kg_m3: bulk_density_kg_m3 / (1.0 - porosity),
        bulk_density_kg_m3,
    })
}

/// Re-evaluate effective surface-deposit properties at the current temperature.
/// The bounded law is a bulk game-scale approximation; it does not represent
/// sublimation, melting, sintering or species-specific phase transitions.
pub fn derive_surface_thermal_properties_at_temperature(
    kind: SurfaceMaterialKind,
    bulk_density_kg_m3: f64,
    porosity: f64,
    temperature_k: f64,
) -> Result<EffectiveThermalProperties, String> {
    if !temperature_k.is_finite() || temperature_k <= 0.0 {
        return Err("Surface-material temperature must be finite and positive.".into());
    }
    let mut properties = derive_surface_thermal_properties(kind, bulk_density_kg_m3, porosity)?;
    let delta = temperature_k - 300.0;
    let cp_factor = (1.0 + 1.5e-4 * delta).clamp(0.70, 1.8);
    let conductivity_factor = (1.0 / (1.0 + 1.2e-3 * delta)).clamp(0.30, 2.5);
    properties.specific_heat_j_kg_k *= cp_factor;
    properties.thermal_conductivity_w_mk *= conductivity_factor;
    if !properties.specific_heat_j_kg_k.is_finite()
        || properties.specific_heat_j_kg_k <= 0.0
        || !properties.thermal_conductivity_w_mk.is_finite()
        || properties.thermal_conductivity_w_mk <= 0.0 {
        return Err("Temperature-adjusted surface thermal properties are non-physical.".into());
    }
    Ok(properties)
}

/// Specific enthalpy of a bulk surface deposit relative to 300 K.
/// The linear cp(T) law is integrated exactly within its bounded interval.
pub fn surface_material_specific_enthalpy_j_kg(
    kind: SurfaceMaterialKind,
    temperature_k: f64,
) -> Result<f64, String> {
    if !temperature_k.is_finite() || temperature_k <= 0.0 {
        return Err("Surface enthalpy requires a finite positive temperature.".into());
    }
    let cp = surface_reference(kind).specific_heat_j_kg_k;
    let delta = temperature_k - 300.0;
    let enthalpy = if delta <= 5_000.0 {
        cp * (delta + 0.5 * 1.5e-4 * delta * delta)
    } else {
        cp * (5_000.0 + 0.5 * 1.5e-4 * 5_000.0_f64.powi(2))
            + cp * 1.75 * (delta - 5_000.0)
    };
    if enthalpy.is_finite() { Ok(enthalpy) }
    else { Err("Surface-material enthalpy calculation overflowed.".into()) }
}

/// Recover temperature from specific enthalpy using a bounded bisection solve.
pub fn surface_material_temperature_from_enthalpy(
    kind: SurfaceMaterialKind,
    target_enthalpy_j_kg: f64,
) -> Result<f64, String> {
    if !target_enthalpy_j_kg.is_finite() {
        return Err("Target surface enthalpy must be finite.".into());
    }
    let mut low = 1.0e-9_f64;
    let mut high = 600.0_f64;
    while surface_material_specific_enthalpy_j_kg(kind, high)? < target_enthalpy_j_kg {
        high *= 2.0;
        if !high.is_finite() || high > 1.0e9 {
            return Err("Could not bracket surface temperature for requested enthalpy.".into());
        }
    }
    for _ in 0..96 {
        let middle = 0.5 * (low + high);
        if surface_material_specific_enthalpy_j_kg(kind, middle)? < target_enthalpy_j_kg {
            low = middle;
        } else { high = middle; }
    }
    Ok(0.5 * (low + high))
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryThermalColumnBuildInput {
    pub structure: PlanetaryStructureAssemblySnapshot,
    pub region_id: String,
    /// Uniform initial temperature assigned to the explicit surface-deposit stack.
    pub surface_temperature_k: f64,
    pub timestep_seconds: f64,
    pub basal_internal_heat_flux_w_m2: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryThermalColumnBuildSnapshot {
    pub body_id: String,
    pub region_id: String,
    pub thermal_input: PlanetaryThermalCouplingInput,
    pub surface_layer_count: usize,
    pub surface_material_models: Vec<TemperatureDependentSurfaceLayer>,
    pub crust_layer_count: usize,
    pub upper_mantle_layer_id: String,
    pub caveats: Vec<String>,
}

/// Build a thermal coupling input directly from a selected region of the assembled
/// surface/crust/interior snapshot. The atmosphere later supplies the surface flux.
pub fn build_planetary_thermal_column_from_structure(
    input: &PlanetaryThermalColumnBuildInput,
) -> Result<PlanetaryThermalColumnBuildSnapshot, String> {
    let structure = &input.structure;
    if structure.body_id.trim().is_empty() || input.region_id.trim().is_empty() {
        return Err("Body and region IDs must not be empty.".into());
    }
    if !input.surface_temperature_k.is_finite() || input.surface_temperature_k <= 0.0 {
        return Err("Surface temperature must be finite and positive.".into());
    }
    if !input.timestep_seconds.is_finite() || input.timestep_seconds <= 0.0 {
        return Err("Thermal timestep must be finite and positive.".into());
    }
    if !input.basal_internal_heat_flux_w_m2.is_finite() {
        return Err("Basal internal heat flux must be finite.".into());
    }

    let surface = structure.surface_regions.iter().find(|region| region.id == input.region_id)
        .ok_or_else(|| format!("Surface region '{}' is missing from the structure snapshot.", input.region_id))?;
    let crust = structure.crust.as_ref()
        .ok_or_else(|| "A crust snapshot is required to build a surface-crust-mantle thermal column.".to_string())?;
    let crust_region = crust.regions.iter().find(|region| region.id == input.region_id)
        .ok_or_else(|| format!("Crust region '{}' is missing from the structure snapshot.", input.region_id))?;
    if (surface.surface_coverage_fraction - crust_region.surface_coverage_fraction).abs() > 1.0e-8 {
        return Err("Selected surface and crust region coverage must match.".into());
    }
    let interior = structure.interior.as_ref()
        .ok_or_else(|| "An interior snapshot is required to build the thermal column.".to_string())?;
    let mantle = interior.mantle.first()
        .ok_or_else(|| "At least one mantle shell is required for the thermal column.".to_string())?;

    let mut layers = Vec::new();
    // Keep the source recipe beside each layer so the geothermal profile can
    // iterate conductivity at the temperature it is estimating.
    let mut rock_models: Vec<Option<(RockType, f64)>> = Vec::new();
    let mut surface_material_models = Vec::with_capacity(surface.layers.len());
    for deposit in &surface.layers {
        let properties = derive_surface_thermal_properties_at_temperature(
            deposit.material, deposit.bulk_density_kg_m3, deposit.porosity,
            input.surface_temperature_k,
        )?;
        layers.push(PlanetaryThermalLayerInput {
            id: format!("surface:{}:{}", surface.id, deposit.id),
            domain: ThermalLayerDomain::Surface,
            thickness_m: deposit.thickness_m,
            density_kg_m3: properties.bulk_density_kg_m3,
            specific_heat_j_kg_k: properties.specific_heat_j_kg_k,
            thermal_conductivity_w_mk: properties.thermal_conductivity_w_mk,
            temperature_k: input.surface_temperature_k,
        });
        rock_models.push(None);
        surface_material_models.push(TemperatureDependentSurfaceLayer {
            layer_id: format!("surface:{}:{}", surface.id, deposit.id),
            material: deposit.material,
            bulk_density_kg_m3: properties.bulk_density_kg_m3,
            porosity: deposit.porosity,
        });
    }
    if layers.is_empty() {
        return Err("The selected surface region must contain at least one deposit layer.".into());
    }

    for crust_layer in &crust_region.layers {
        let properties = derive_rock_thermal_properties_at_temperature(
            crust_layer.rock, crust_layer.porosity, crust_layer.mean_temperature_k,
        )?;
        layers.push(PlanetaryThermalLayerInput {
            id: format!("crust:{}:{}", crust_region.id, crust_layer.id),
            domain: ThermalLayerDomain::Crust,
            thickness_m: crust_layer.thickness_m,
            density_kg_m3: crust_layer.bulk_density_kg_m3,
            specific_heat_j_kg_k: properties.specific_heat_j_kg_k,
            thermal_conductivity_w_mk: properties.thermal_conductivity_w_mk,
            temperature_k: crust_layer.mean_temperature_k,
        });
        rock_models.push(Some((crust_layer.rock, crust_layer.porosity)));
    }
    for lithosphere_layer in &interior.lithosphere {
        let properties = derive_rock_thermal_properties_at_temperature(
            lithosphere_layer.rock, lithosphere_layer.porosity,
            lithosphere_layer.mean_temperature_k,
        )?;
        layers.push(PlanetaryThermalLayerInput {
            id: format!("lithosphere:{}", lithosphere_layer.id),
            domain: ThermalLayerDomain::Lithosphere,
            thickness_m: lithosphere_layer.thickness_m,
            density_kg_m3: properties.bulk_density_kg_m3,
            specific_heat_j_kg_k: properties.specific_heat_j_kg_k,
            // The thermal column uses its temperature-adjusted effective conductivity;
            // the interior mechanics snapshot remains unchanged and retains its own value.
            thermal_conductivity_w_mk: properties.thermal_conductivity_w_mk,
            temperature_k: lithosphere_layer.mean_temperature_k,
        });
        rock_models.push(Some((lithosphere_layer.rock, lithosphere_layer.porosity)));
    }

    layers.push(PlanetaryThermalLayerInput {
        id: format!("upper-mantle:{}", mantle.id),
        domain: ThermalLayerDomain::UpperMantle,
        thickness_m: mantle.thickness_m,
        density_kg_m3: mantle.effective_density_kg_m3,
        specific_heat_j_kg_k: mantle.specific_heat_j_kg_k,
        thermal_conductivity_w_mk: mantle.thermal_conductivity_w_mk,
        temperature_k: mantle.mean_temperature_k,
    });
    rock_models.push(None);

    // When a non-zero basal geothermal flux is supplied, initialize a
    // quasi-steady conductive gradient from the surface downward. A zero flux
    // preserves the temperatures already produced by the geology/interior models.
    if input.basal_internal_heat_flux_w_m2.abs() > 1.0e-12 {
        let upward_heat_flux = input.basal_internal_heat_flux_w_m2;
        // Fixed-point iteration: estimate the temperature profile, refresh rock
        // conductivity at each layer temperature, and repeat until the profile settles.
        let mut previous_temperatures: Vec<f64> =
            layers.iter().map(|layer| layer.temperature_k).collect();
        for _ in 0..32 {
            let mut resistance_to_layer_top = 0.0;
            let mut next_temperatures = Vec::with_capacity(layers.len());
            for (index, layer) in layers.iter().enumerate() {
                let conductivity = if let Some((rock, porosity)) = rock_models[index] {
                    derive_rock_thermal_properties_at_temperature(
                        rock, porosity, previous_temperatures[index],
                    )?.thermal_conductivity_w_mk
                } else if let Some(model) = surface_material_models.iter().find(|model| model.layer_id == layer.id) {
                    derive_surface_thermal_properties_at_temperature(
                        model.material, model.bulk_density_kg_m3, model.porosity,
                        previous_temperatures[index],
                    )?.thermal_conductivity_w_mk
                } else {
                    layer.thermal_conductivity_w_mk
                };
                let half_layer_resistance = 0.5 * layer.thickness_m / conductivity;
                let center_resistance = resistance_to_layer_top + half_layer_resistance;
                let temperature = input.surface_temperature_k
                    + upward_heat_flux * center_resistance;
                if !temperature.is_finite() || temperature <= 0.0 {
                    return Err(format!(
                        "Geothermal initial profile produced a non-physical temperature in layer '{}'.",
                        layer.id
                    ));
                }
                next_temperatures.push(temperature);
                resistance_to_layer_top += layer.thickness_m / conductivity;
            }
            let max_delta = next_temperatures.iter().zip(&previous_temperatures)
                .map(|(next, previous)| (next - previous).abs())
                .fold(0.0_f64, f64::max);
            previous_temperatures = next_temperatures;
            if max_delta < 1.0e-6 { break; }
        }
        for (index, layer) in layers.iter_mut().enumerate() {
            layer.temperature_k = previous_temperatures[index];
            if let Some((rock, porosity)) = rock_models[index] {
                let properties = derive_rock_thermal_properties_at_temperature(
                    rock, porosity, layer.temperature_k,
                )?;
                layer.specific_heat_j_kg_k = properties.specific_heat_j_kg_k;
                layer.thermal_conductivity_w_mk = properties.thermal_conductivity_w_mk;
            } else if let Some(model) = surface_material_models.iter().find(|model| model.layer_id == layer.id) {
                let properties = derive_surface_thermal_properties_at_temperature(
                    model.material, model.bulk_density_kg_m3, model.porosity,
                    layer.temperature_k,
                )?;
                layer.specific_heat_j_kg_k = properties.specific_heat_j_kg_k;
                layer.thermal_conductivity_w_mk = properties.thermal_conductivity_w_mk;
            }
        }
    } else {
        // Even without a geothermal initialization, snapshot temperatures are the
        // current state and therefore determine the effective rock properties.
        for (index, layer) in layers.iter_mut().enumerate() {
            if let Some((rock, porosity)) = rock_models[index] {
                let properties = derive_rock_thermal_properties_at_temperature(
                    rock, porosity, layer.temperature_k,
                )?;
                layer.specific_heat_j_kg_k = properties.specific_heat_j_kg_k;
                layer.thermal_conductivity_w_mk = properties.thermal_conductivity_w_mk;
            } else if let Some(model) = surface_material_models.iter().find(|model| model.layer_id == layer.id) {
                let properties = derive_surface_thermal_properties_at_temperature(
                    model.material, model.bulk_density_kg_m3, model.porosity,
                    layer.temperature_k,
                )?;
                layer.specific_heat_j_kg_k = properties.specific_heat_j_kg_k;
                layer.thermal_conductivity_w_mk = properties.thermal_conductivity_w_mk;
            }
        }
    }

    Ok(PlanetaryThermalColumnBuildSnapshot {
        body_id: structure.body_id.clone(),
        region_id: input.region_id.clone(),
        thermal_input: PlanetaryThermalCouplingInput {
            body_id: structure.body_id.clone(),
            timestep_seconds: input.timestep_seconds,
            surface_net_heat_flux_w_m2: 0.0,
            basal_internal_heat_flux_w_m2: input.basal_internal_heat_flux_w_m2,
            layers,
        },
        surface_layer_count: surface.layers.len(),
        surface_material_models,
        crust_layer_count: crust_region.layers.len(),
        upper_mantle_layer_id: mantle.id.clone(),
        caveats: vec![
            "Mineral heat capacities are mass-weighted; matrix conductivity is a geometric mean weighted by mineral volume fractions.".into(),
            "Porosity is treated as an insulating pore phase with k_bulk = k_matrix * (1 - porosity)^1.5; pore-fluid conduction is omitted.".into(),
            "Rock heat capacity and conductivity use bounded game-scale temperature corrections at each layer's current temperature; pressure dependence, anisotropy and phase changes remain omitted.".into(),
            "With non-zero basal heat flux, initial layer-centre temperatures and rock conductivities are iterated together as a steady 1D conductive profile; zero flux preserves geology/interior temperatures and evaluates rock properties at those temperatures.".into(),
            "The geothermal profile assumes the basal flux crosses every layer unchanged; it is an initialization approximation, not a planetary cooling-history or convective-mantle solver.".into(),
            "The thermal column derives lithosphere heat capacity and conductivity from its dominant rock recipe, porosity and current temperature; the separate interior mechanics snapshot is not modified.".into(),
            "The returned surface heat flux is zero by design; the atmosphere-geology coupling supplies radiative flux exactly once.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_crust::{CrustLayerSnapshot, CrustRegionSnapshot, PlanetaryCrustSnapshot};
    use crate::planetary_interior::{MantleShellSnapshot, PlanetaryInteriorSnapshot};
    use crate::planetary_materials::{resolve_rock_recipe, ElementalMassFraction};
    use crate::planetary_structure::{
        PlanetaryBodyArchetype, PlanetaryStructureAssemblySnapshot, SurfaceDepositLayerSnapshot,
        SurfaceDepositRegionSnapshot,
    };
    use crate::planetary_surface_materials::SurfaceMaterialKind;
    use crate::planetary_materials::RockType;

    fn sample_structure() -> PlanetaryStructureAssemblySnapshot {
        let rock = RockType::Basalt;
        let (_, mixture) = resolve_rock_recipe(rock).unwrap();
        let empty_elements: Vec<ElementalMassFraction> = mixture.elemental_mass_fractions.clone();
        let mantle_mix = resolve_rock_recipe(RockType::Peridotite).unwrap().1;
        let crust_layer = CrustLayerSnapshot {
            id: "upper-crust".into(), rock, thickness_m: 10_000.0,
            outer_radius_m: 6.37e6, inner_radius_m: 6.36e6, porosity: 0.05,
            grain_mixture: mixture.clone(), elemental_mass_fractions: empty_elements,
            solid_grain_density_kg_m3: 2900.0, bulk_density_kg_m3: 2755.0,
            mass_kg: 1.0e21, pressure_at_top_pa: 0.0, pressure_at_bottom_pa: 1.0e8,
            top_temperature_k: 300.0, bottom_temperature_k: 700.0, mean_temperature_k: 500.0,
            reference_rock: resolve_rock_recipe(rock).unwrap().0,
        };
        let mantle = MantleShellSnapshot {
            id: "upper-mantle".into(), rock: RockType::Peridotite, thickness_m: 100_000.0,
            top_radius_m: 6.2e6, bottom_radius_m: 6.1e6,
            reference_density_kg_m3: 3300.0, effective_density_kg_m3: 3350.0,
            mean_temperature_k: 1400.0, pressure_at_top_pa: 1.0e9, pressure_at_bottom_pa: 2.0e9,
            mass_kg: 1.0e23, mineral_mixture: mantle_mix.clone(),
            elemental_mass_fractions: mantle_mix.elemental_mass_fractions.clone(),
            dominant_phase: crate::planetary_interior_phases::InteriorPhaseKind::OlivinePyroxeneAssemblage,
            phase_density_multiplier: 1.0,
            phase_transition_margin_pa: 1.0e9,
            specific_heat_j_kg_k: 1200.0, thermal_conductivity_w_mk: 4.0,
            estimated_thermal_diffusivity_m2_s: 1.0e-6, rayleigh_number: 1.0e6,
            convective_tendency: "convection-favoured".into(),
        };
        PlanetaryStructureAssemblySnapshot {
            body_id: "thermal-test".into(), archetype: PlanetaryBodyArchetype::Terrestrial,
            body_mass_kg: 5.97e24, body_radius_m: 6.37e6,
            crust: Some(PlanetaryCrustSnapshot {
                body_id: "thermal-test".into(), body_mass_kg: 5.97e24, body_radius_m: 6.37e6,
                surface_gravity_m_s2: 9.8, crust_mass_kg: 1.0e22,
                crust_mass_fraction_of_body: 1.0e22 / 5.97e24, regional_coverage_error: 0.0,
                regions: vec![CrustRegionSnapshot {
                    id: "equatorial".into(), surface_coverage_fraction: 1.0,
                    total_thickness_m: 10_000.0, layers: vec![crust_layer],
                    regional_mass_kg: 1.0e22, basal_pressure_pa: 1.0e8,
                }], caveats: vec![],
            }),
            interior: Some(PlanetaryInteriorSnapshot {
                body_id: "thermal-test".into(), surface_gravity_m_s2: 9.8,
                crust_thickness_m: 10_000.0, lithosphere_thickness_m: 50_000.0,
                mantle_thickness_m: 100_000.0, lithosphere: vec![
                    crate::planetary_interior::LithosphereLayerSnapshot {
                        id: "crustal-lithosphere".into(), rock: RockType::Basalt, porosity: 0.08,
                        thickness_m: 30_000.0, top_depth_below_surface_m: 12_000.0,
                        bottom_depth_below_surface_m: 42_000.0, top_temperature_k: 500.0,
                        bottom_temperature_k: 900.0, mean_temperature_k: 700.0,
                        young_modulus_pa: 7.0e10, yield_strength_pa: 1.0e8,
                        thermal_conductivity_w_mk: 2.5, conductive_heat_flux_w_m2: 0.03,
                        elastic_stiffness_per_area_n_m3: 2.3e6, approximate_yield_strain: 1.4e-3,
                    },
                    crate::planetary_interior::LithosphereLayerSnapshot {
                        id: "mantle-lithosphere".into(), rock: RockType::Peridotite, porosity: 0.01,
                        thickness_m: 20_000.0, top_depth_below_surface_m: 42_000.0,
                        bottom_depth_below_surface_m: 62_000.0, top_temperature_k: 900.0,
                        bottom_temperature_k: 1200.0, mean_temperature_k: 1050.0,
                        young_modulus_pa: 1.5e11, yield_strength_pa: 2.0e8,
                        thermal_conductivity_w_mk: 3.0, conductive_heat_flux_w_m2: 0.045,
                        elastic_stiffness_per_area_n_m3: 7.5e6, approximate_yield_strain: 1.3e-3,
                    },
                ], mantle: vec![mantle],
                mantle_mass_kg: 1.0e23, mantle_mass_fraction_of_body: 1.0e23 / 5.97e24,
                basal_mantle_pressure_pa: 2.0e9, caveats: vec![],
            }),
            core: None, core_mass_kg: 0.0,
            surface_regions: vec![SurfaceDepositRegionSnapshot {
                id: "equatorial".into(), surface_coverage_fraction: 1.0,
                total_thickness_m: 2.0, mass_kg: 1.0e15,
                layers: vec![SurfaceDepositLayerSnapshot {
                    id: "regolith".into(), material: SurfaceMaterialKind::Regolith,
                    thickness_m: 2.0, outer_radius_m: 6.37e6, inner_radius_m: 6.369998e6,
                    bulk_density_kg_m3: 1450.0, porosity: 0.4, characteristic_grain_size_m: 1.0e-3,
                    mass_kg: 1.0e15, reference_volatile_mass_fraction: 0.02,
                    composition_basis: "local fragments".into(),
                }],
            }],
            surface_deposit_mass_kg: 1.0e15, crust_mass_kg: 1.0e22,
            mantle_mass_kg: 1.0e23, accounted_solid_mass_kg: 1.11e23,
            unassigned_mass_kg: 5.97e24 - 1.11e23, caveats: vec![],
        }
    }

    #[test]
    fn surface_material_enthalpy_is_used_by_repeated_thermal_steps() {
        let mut input = PlanetaryThermalCouplingInput {
            body_id: "surface-test".into(), timestep_seconds: 10.0,
            surface_net_heat_flux_w_m2: 50.0, basal_internal_heat_flux_w_m2: 0.0,
            layers: vec![
                PlanetaryThermalLayerInput { id:"surface".into(), domain:ThermalLayerDomain::Surface,
                    thickness_m:2.0, density_kg_m3:1450.0, specific_heat_j_kg_k:800.0,
                    thermal_conductivity_w_mk:0.3, temperature_k:280.0 },
                PlanetaryThermalLayerInput { id:"crust".into(), domain:ThermalLayerDomain::Crust,
                    thickness_m:1000.0, density_kg_m3:2800.0, specific_heat_j_kg_k:900.0,
                    thermal_conductivity_w_mk:2.5, temperature_k:500.0 },
                PlanetaryThermalLayerInput { id:"mantle".into(), domain:ThermalLayerDomain::UpperMantle,
                    thickness_m:10000.0, density_kg_m3:3300.0, specific_heat_j_kg_k:1000.0,
                    thermal_conductivity_w_mk:4.0, temperature_k:900.0 },
            ],
        };
        let surface_model = TemperatureDependentSurfaceLayer {
            layer_id:"surface".into(), material:SurfaceMaterialKind::Regolith,
            bulk_density_kg_m3:1450.0, porosity:0.4,
        };
        let first = evolve_planetary_thermal_coupling_with_material_temperature(
            &input, &[], &[surface_model.clone()],
        ).unwrap();
        assert!(first.coupling.energy_closure_relative_error < 1.0e-12);
        assert!(first.next_input.layers[0].temperature_k > input.layers[0].temperature_k);
        assert_ne!(first.next_input.layers[0].specific_heat_j_kg_k, input.layers[0].specific_heat_j_kg_k);
        input = first.next_input;
        let second = evolve_planetary_thermal_coupling_with_material_temperature(
            &input, &[], &[surface_model],
        ).unwrap();
        assert!(second.coupling.energy_closure_relative_error < 1.0e-12);
        assert!(second.next_input.layers[0].temperature_k > input.layers[0].temperature_k);
    }

    #[test]
    fn surface_deposit_thermal_properties_and_enthalpy_respond_to_temperature() {
        for kind in [
            SurfaceMaterialKind::Regolith,
            SurfaceMaterialKind::WaterIceDeposit,
            SurfaceMaterialKind::SnowOrFrost,
            SurfaceMaterialKind::OrganicRichDeposit,
        ] {
            let reference = derive_surface_thermal_properties_at_temperature(kind, 1200.0, 0.4, 300.0).unwrap();
            let hot = derive_surface_thermal_properties_at_temperature(kind, 1200.0, 0.4, 900.0).unwrap();
            assert!(hot.specific_heat_j_kg_k > reference.specific_heat_j_kg_k);
            assert!(hot.thermal_conductivity_w_mk < reference.thermal_conductivity_w_mk);
            assert_eq!(hot.bulk_density_kg_m3, reference.bulk_density_kg_m3);
            for temperature in [50.0, 300.0, 900.0, 5300.0, 9000.0] {
                let h = surface_material_specific_enthalpy_j_kg(kind, temperature).unwrap();
                let recovered = surface_material_temperature_from_enthalpy(kind, h).unwrap();
                assert!((recovered - temperature).abs() < 1.0e-8 * temperature.max(1.0));
            }
        }
        assert!(surface_material_specific_enthalpy_j_kg(SurfaceMaterialKind::Regolith, f64::NAN).is_err());
    }

    #[test]
    fn rock_mixture_thermal_properties_are_positive_and_porosity_reduces_conductivity() {
        let compact = derive_rock_thermal_properties(RockType::Basalt, 0.0).unwrap();
        let porous = derive_rock_thermal_properties(RockType::Basalt, 0.5).unwrap();
        assert!(compact.specific_heat_j_kg_k > 0.0);
        assert!(compact.thermal_conductivity_w_mk > porous.thermal_conductivity_w_mk);
        assert!(compact.bulk_density_kg_m3 > porous.bulk_density_kg_m3);
    }

    #[test]
    fn rock_thermal_properties_respond_to_temperature_with_bounded_values() {
        let reference = derive_rock_thermal_properties_at_temperature(
            RockType::Basalt, 0.1, 300.0,
        ).unwrap();
        let hot = derive_rock_thermal_properties_at_temperature(
            RockType::Basalt, 0.1, 1200.0,
        ).unwrap();
        assert_eq!(reference, derive_rock_thermal_properties(RockType::Basalt, 0.1).unwrap());
        assert!(hot.specific_heat_j_kg_k > reference.specific_heat_j_kg_k);
        assert!(hot.thermal_conductivity_w_mk < reference.thermal_conductivity_w_mk);
        assert!(hot.bulk_density_kg_m3 == reference.bulk_density_kg_m3);
        assert!(derive_rock_thermal_properties_at_temperature(
            RockType::Basalt, 0.1, f64::NAN,
        ).is_err());
    }

    #[test]
    fn temperature_dependent_step_refreshes_conductivity_for_next_timestep() {
        let mut input = crate::planetary_thermal_coupling::PlanetaryThermalCouplingInput {
            body_id: "dynamic-rock-world".into(),
            timestep_seconds: 1.0,
            surface_net_heat_flux_w_m2: 0.0,
            basal_internal_heat_flux_w_m2: 0.0,
            layers: vec![
                PlanetaryThermalLayerInput {
                    id: "surface".into(), domain: ThermalLayerDomain::Surface,
                    thickness_m: 1.0, density_kg_m3: 1500.0,
                    specific_heat_j_kg_k: 800.0, thermal_conductivity_w_mk: 0.5,
                    temperature_k: 300.0,
                },
                PlanetaryThermalLayerInput {
                    id: "crust-rock".into(), domain: ThermalLayerDomain::Crust,
                    thickness_m: 1000.0, density_kg_m3: 2800.0,
                    specific_heat_j_kg_k: 900.0, thermal_conductivity_w_mk: 2.5,
                    temperature_k: 500.0,
                },
                PlanetaryThermalLayerInput {
                    id: "mantle".into(), domain: ThermalLayerDomain::UpperMantle,
                    thickness_m: 10000.0, density_kg_m3: 3300.0,
                    specific_heat_j_kg_k: 1200.0, thermal_conductivity_w_mk: 4.0,
                    temperature_k: 1200.0,
                },
            ],
        };
        let models = vec![TemperatureDependentRockLayer {
            layer_id: "crust-rock".into(), rock: RockType::Basalt, porosity: 0.1,
        }];
        let result = evolve_planetary_thermal_coupling_with_rock_temperature(
            &input, &models,
        ).unwrap();
        assert!(result.coupling.energy_closure_relative_error < 1.0e-12);
        assert_eq!(result.next_input.layers[1].temperature_k,
            result.coupling.layers[1].temperature_after_k);
        let expected = derive_rock_thermal_properties_at_temperature(
            RockType::Basalt, 0.1, result.next_input.layers[1].temperature_k,
        ).unwrap();
        assert!((result.next_input.layers[1].thermal_conductivity_w_mk
            - expected.thermal_conductivity_w_mk).abs() < 1.0e-12);
        assert!((result.next_input.layers[1].specific_heat_j_kg_k
            - expected.specific_heat_j_kg_k).abs() < 1.0e-12);
    }


    #[test]
    fn temperature_dependent_enthalpy_closes_energy_over_repeated_steps() {
        let mut input = crate::planetary_thermal_coupling::PlanetaryThermalCouplingInput {
            body_id: "enthalpy-world".into(), timestep_seconds: 10.0,
            surface_net_heat_flux_w_m2: 25.0, basal_internal_heat_flux_w_m2: 0.0,
            layers: vec![
                PlanetaryThermalLayerInput {
                    id: "surface".into(), domain: ThermalLayerDomain::Surface,
                    thickness_m: 1.0, density_kg_m3: 1500.0,
                    specific_heat_j_kg_k: 800.0, thermal_conductivity_w_mk: 0.5, temperature_k: 300.0,
                },
                PlanetaryThermalLayerInput {
                    id: "rock-crust".into(), domain: ThermalLayerDomain::Crust,
                    thickness_m: 1000.0, density_kg_m3: 2800.0,
                    specific_heat_j_kg_k: 900.0, thermal_conductivity_w_mk: 2.5, temperature_k: 500.0,
                },
                PlanetaryThermalLayerInput {
                    id: "mantle".into(), domain: ThermalLayerDomain::UpperMantle,
                    thickness_m: 10000.0, density_kg_m3: 3300.0,
                    specific_heat_j_kg_k: 1200.0, thermal_conductivity_w_mk: 4.0, temperature_k: 1200.0,
                },
            ],
        };
        let models = vec![TemperatureDependentRockLayer {
            layer_id: "rock-crust".into(), rock: RockType::Basalt, porosity: 0.1,
        }];
        for _ in 0..8 {
            let result = evolve_planetary_thermal_coupling_with_rock_temperature(&input, &models).unwrap();
            assert!(result.coupling.energy_closure_relative_error < 1.0e-12);
            input = result.next_input;
        }
        assert!(input.layers[1].temperature_k.is_finite() && input.layers[1].temperature_k > 0.0);
        let props = derive_rock_thermal_properties_at_temperature(
            RockType::Basalt, 0.1, input.layers[1].temperature_k,
        ).unwrap();
        assert!((input.layers[1].specific_heat_j_kg_k - props.specific_heat_j_kg_k).abs() < 1.0e-10);
    }

    #[test]
    fn rock_enthalpy_round_trips_across_temperature_range_and_cp_upper_clamp() {
        let cp = derive_rock_thermal_properties(RockType::Basalt, 0.1).unwrap().specific_heat_j_kg_k;
        for temperature in [50.0, 300.0, 1200.0, 5300.0, 9000.0] {
            let h = rock_specific_enthalpy_j_kg(cp, temperature).unwrap();
            let recovered = rock_temperature_from_enthalpy(cp, h).unwrap();
            assert!((recovered - temperature).abs() < 1.0e-8 * temperature.max(1.0));
        }
    }

    #[test]
    fn temperature_dependent_step_rejects_duplicate_and_non_rock_targets() {
        let input = crate::planetary_thermal_coupling::PlanetaryThermalCouplingInput {
            body_id: "dynamic-rock-world".into(),
            timestep_seconds: 1.0,
            surface_net_heat_flux_w_m2: 0.0,
            basal_internal_heat_flux_w_m2: 0.0,
            layers: vec![
                PlanetaryThermalLayerInput {
                    id: "surface".into(), domain: ThermalLayerDomain::Surface,
                    thickness_m: 1.0, density_kg_m3: 1500.0,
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
                    id: "mantle".into(), domain: ThermalLayerDomain::UpperMantle,
                    thickness_m: 10000.0, density_kg_m3: 3300.0,
                    specific_heat_j_kg_k: 1200.0, thermal_conductivity_w_mk: 4.0,
                    temperature_k: 1200.0,
                },
            ],
        };
        let duplicate = vec![
            TemperatureDependentRockLayer { layer_id: "crust".into(), rock: RockType::Basalt, porosity: 0.1 },
            TemperatureDependentRockLayer { layer_id: "crust".into(), rock: RockType::Basalt, porosity: 0.1 },
        ];
        assert!(evolve_planetary_thermal_coupling_with_rock_temperature(&input, &duplicate).is_err());
        let surface = vec![TemperatureDependentRockLayer {
            layer_id: "surface".into(), rock: RockType::Basalt, porosity: 0.1,
        }];
        assert!(evolve_planetary_thermal_coupling_with_rock_temperature(&input, &surface).is_err());
    }

    #[test]
    fn derived_column_uses_surface_crust_lithosphere_and_upper_mantle_properties() {
        let result = build_planetary_thermal_column_from_structure(&PlanetaryThermalColumnBuildInput {
            structure: sample_structure(), region_id: "equatorial".into(),
            surface_temperature_k: 290.0, timestep_seconds: 1.0,
            basal_internal_heat_flux_w_m2: 0.03,
        }).unwrap();
        assert_eq!(result.surface_layer_count, 1);
        assert_eq!(result.crust_layer_count, 1);
        assert_eq!(result.thermal_input.layers.len(), 5);
        assert_eq!(result.thermal_input.layers[0].domain, ThermalLayerDomain::Surface);
        assert_eq!(result.thermal_input.layers[1].domain, ThermalLayerDomain::Crust);
        assert_eq!(result.thermal_input.layers[2].domain, ThermalLayerDomain::Lithosphere);
        assert_eq!(result.thermal_input.layers[3].domain, ThermalLayerDomain::Lithosphere);
        assert_eq!(result.thermal_input.layers[4].domain, ThermalLayerDomain::UpperMantle);
        assert!(result.thermal_input.layers[2].density_kg_m3 > 0.0);
        assert!(result.thermal_input.layers[2].specific_heat_j_kg_k > 0.0);
        let expected_lithosphere = derive_rock_thermal_properties_at_temperature(
            RockType::Basalt, 0.08, result.thermal_input.layers[2].temperature_k,
        ).unwrap();
        assert!((result.thermal_input.layers[2].thermal_conductivity_w_mk
            - expected_lithosphere.thermal_conductivity_w_mk).abs() < 1.0e-10);
        assert_eq!(result.thermal_input.surface_net_heat_flux_w_m2, 0.0);
        assert!(result.thermal_input.layers[0].temperature_k > 290.0);
        assert!(result.thermal_input.layers.windows(2).all(|pair| pair[1].temperature_k > pair[0].temperature_k));
        let expected_lithosphere_cp = expected_lithosphere.specific_heat_j_kg_k;
        assert!((result.thermal_input.layers[2].specific_heat_j_kg_k - expected_lithosphere_cp).abs() < 1.0e-10);
        assert!(result.thermal_input.layers.iter().all(|layer| layer.thermal_conductivity_w_mk > 0.0));
    }

    #[test]
    fn every_surface_deposit_gets_its_own_temperature_dependent_material_model() {
        let mut structure = sample_structure();
        let region = &mut structure.surface_regions[0];
        region.layers[0].thickness_m = 1.0;
        region.layers[0].outer_radius_m = structure.body_radius_m;
        region.layers[0].inner_radius_m = structure.body_radius_m - 1.0;
        region.layers.push(SurfaceDepositLayerSnapshot {
            id: "buried-ice".into(),
            material: SurfaceMaterialKind::WaterIceDeposit,
            thickness_m: 1.0,
            outer_radius_m: structure.body_radius_m - 1.0,
            inner_radius_m: structure.body_radius_m - 2.0,
            bulk_density_kg_m3: 917.0,
            porosity: 0.1,
            characteristic_grain_size_m: 1.0e-3,
            mass_kg: 1.0e12,
            reference_volatile_mass_fraction: 1.0,
            composition_basis: "water ice".into(),
        });
        region.total_thickness_m = 2.0;

        let built = build_planetary_thermal_column_from_structure(
            &PlanetaryThermalColumnBuildInput {
                structure,
                region_id: "equatorial".into(),
                surface_temperature_k: 180.0,
                timestep_seconds: 1.0,
                basal_internal_heat_flux_w_m2: 0.0,
            },
        ).unwrap();

        assert_eq!(built.surface_layer_count, 2);
        assert_eq!(built.surface_material_models.len(), 2);
        assert_eq!(built.surface_material_models[0].material, SurfaceMaterialKind::Regolith);
        assert_eq!(built.surface_material_models[1].material, SurfaceMaterialKind::WaterIceDeposit);
        assert_eq!(built.thermal_input.layers[0].domain, ThermalLayerDomain::Surface);
        assert_eq!(built.thermal_input.layers[1].domain, ThermalLayerDomain::Surface);

        let evolved = evolve_planetary_thermal_coupling_with_material_temperature(
            &built.thermal_input, &[], &built.surface_material_models,
        ).unwrap();
        assert!(evolved.coupling.energy_closure_relative_error < 1.0e-12);
        assert_eq!(evolved.coupling.layers.len(), built.thermal_input.layers.len());
        assert!(evolved.next_input.layers.iter().all(|layer| layer.temperature_k.is_finite()));
    }

    #[test]
    fn zero_geothermal_flux_preserves_snapshot_temperatures() {
        let result = build_planetary_thermal_column_from_structure(&PlanetaryThermalColumnBuildInput {
            structure: sample_structure(), region_id: "equatorial".into(),
            surface_temperature_k: 290.0, timestep_seconds: 1.0,
            basal_internal_heat_flux_w_m2: 0.0,
        }).unwrap();
        assert_eq!(result.thermal_input.layers[0].temperature_k, 290.0);
        assert_eq!(result.thermal_input.layers[1].temperature_k, 500.0);
        assert_eq!(result.thermal_input.layers[2].temperature_k, 700.0);
        assert_eq!(result.thermal_input.layers[3].temperature_k, 1050.0);
        assert_eq!(result.thermal_input.layers[4].temperature_k, 1400.0);
    }

    #[test]
    fn geothermal_profile_preserves_the_supplied_flux_across_every_interface() {
        let basal_flux = 0.03;
        let result = build_planetary_thermal_column_from_structure(&PlanetaryThermalColumnBuildInput {
            structure: sample_structure(), region_id: "equatorial".into(),
            surface_temperature_k: 290.0, timestep_seconds: 1.0,
            basal_internal_heat_flux_w_m2: basal_flux,
        }).unwrap();

        for pair in result.thermal_input.layers.windows(2) {
            let upper = &pair[0];
            let lower = &pair[1];
            let interface_resistance =
                0.5 * upper.thickness_m / upper.thermal_conductivity_w_mk
                + 0.5 * lower.thickness_m / lower.thermal_conductivity_w_mk;
            let upward_flux =
                (lower.temperature_k - upper.temperature_k) / interface_resistance;
            assert!((upward_flux - basal_flux).abs() < 1.0e-10);
        }
    }

    #[test]
    fn rejects_missing_region_or_missing_solid_layers() {
        let mut request = PlanetaryThermalColumnBuildInput {
            structure: sample_structure(), region_id: "missing".into(),
            surface_temperature_k: 290.0, timestep_seconds: 1.0,
            basal_internal_heat_flux_w_m2: 0.0,
        };
        assert!(build_planetary_thermal_column_from_structure(&request).is_err());
        request.region_id = "equatorial".into();
        request.structure.interior = None;
        assert!(build_planetary_thermal_column_from_structure(&request).is_err());
    }
    #[test]
    fn phase_aware_thermal_step_preserves_melting_fraction_across_calls_and_freezes_back() {
        let input = PlanetaryThermalCouplingInput {
            body_id: "ice-world".into(),
            timestep_seconds: 10.0,
            surface_net_heat_flux_w_m2: 10_000.0,
            basal_internal_heat_flux_w_m2: 0.0,
            layers: vec![
                PlanetaryThermalLayerInput {
                    id: "ice".into(), domain: ThermalLayerDomain::Surface,
                    thickness_m: 0.001, density_kg_m3: 900.0,
                    specific_heat_j_kg_k: 2_100.0, thermal_conductivity_w_mk: 0.5,
                    temperature_k: 273.15,
                },
                PlanetaryThermalLayerInput {
                    id: "crust".into(), domain: ThermalLayerDomain::Crust,
                    thickness_m: 100.0, density_kg_m3: 3_000.0,
                    specific_heat_j_kg_k: 1_000.0, thermal_conductivity_w_mk: 2.5,
                    temperature_k: 300.0,
                },
                PlanetaryThermalLayerInput {
                    id: "mantle".into(), domain: ThermalLayerDomain::UpperMantle,
                    thickness_m: 1_000.0, density_kg_m3: 3_300.0,
                    specific_heat_j_kg_k: 1_200.0, thermal_conductivity_w_mk: 4.0,
                    temperature_k: 500.0,
                },
            ],
        };
        let surface_models = vec![TemperatureDependentSurfaceLayer {
            layer_id: "ice".into(), material: SurfaceMaterialKind::WaterIceDeposit,
            bulk_density_kg_m3: 900.0, porosity: 0.0,
        }];
        let phase_models = vec![TemperatureDependentSurfacePhaseLayer {
            parameters: SurfacePhaseChangeParameters::water_ice(
                "ice", SurfaceMaterialKind::WaterIceDeposit,
            ).unwrap(),
            liquid_mass_fraction: 0.0,
        }];

        let first = evolve_planetary_thermal_coupling_with_surface_phase_change(
            &input, &[], &surface_models, &phase_models,
        ).unwrap();
        assert!((first.next_input.layers[0].temperature_k - 273.15).abs() < 1.0e-10);
        let ice_areal_mass = input.layers[0].thickness_m * input.layers[0].density_kg_m3;
        let expected_first_fraction = first.coupling.layers[0].net_energy_change_j_m2
            / (ice_areal_mass * phase_models[0].parameters.latent_heat_fusion_j_kg);
        assert!((first.next_surface_phase_layers[0].liquid_mass_fraction - expected_first_fraction).abs() < 1.0e-8,
            "first liquid fraction {}, expected {}, net energy {} J/m2",
            first.next_surface_phase_layers[0].liquid_mass_fraction, expected_first_fraction,
            first.coupling.layers[0].net_energy_change_j_m2);
        assert!(first.coupling.energy_closure_relative_error < 1.0e-12);

        let second = evolve_planetary_thermal_coupling_with_surface_phase_change(
            &first.next_input, &[], &surface_models, &first.next_surface_phase_layers,
        ).unwrap();
        assert!((second.next_input.layers[0].temperature_k - 273.15).abs() < 1.0e-10);
        let expected_second_fraction = first.next_surface_phase_layers[0].liquid_mass_fraction
            + second.coupling.layers[0].net_energy_change_j_m2
                / (ice_areal_mass * phase_models[0].parameters.latent_heat_fusion_j_kg);
        assert!((second.next_surface_phase_layers[0].liquid_mass_fraction - expected_second_fraction).abs() < 1.0e-8,
            "second liquid fraction {}, expected {}",
            second.next_surface_phase_layers[0].liquid_mass_fraction, expected_second_fraction);
        assert!(second.coupling.energy_closure_relative_error < 1.0e-12);

        let mut freezing_input = second.next_input.clone();
        freezing_input.surface_net_heat_flux_w_m2 = -10_000.0;
        let frozen = evolve_planetary_thermal_coupling_with_surface_phase_change(
            &freezing_input, &[], &surface_models, &second.next_surface_phase_layers,
        ).unwrap();
        assert!((frozen.next_input.layers[0].temperature_k - 273.15).abs() < 1.0e-10);
        let expected_frozen_fraction = second.next_surface_phase_layers[0].liquid_mass_fraction
            + frozen.coupling.layers[0].net_energy_change_j_m2
                / (ice_areal_mass * phase_models[0].parameters.latent_heat_fusion_j_kg);
        assert!((frozen.next_surface_phase_layers[0].liquid_mass_fraction - expected_frozen_fraction).abs() < 1.0e-8,
            "frozen liquid fraction {}, expected {}",
            frozen.next_surface_phase_layers[0].liquid_mass_fraction, expected_frozen_fraction);
        assert!(frozen.coupling.energy_closure_relative_error < 1.0e-12);
    }


}
