//! Derive effective thermal properties and build a solid-body heat-flow column.
//!
//! Mineral values are representative game-scale reference values, not a high-pressure
//! thermodynamic database. The adapter intentionally reports its mixing assumptions
//! and current lithosphere limitation instead of silently filling missing properties.

use serde::{Deserialize, Serialize};

use crate::planetary_materials::{rock_catalog, Mineral, RockType};
use crate::planetary_structure::PlanetaryStructureAssemblySnapshot;
use crate::planetary_surface_materials::SurfaceMaterialKind;
use crate::planetary_thermal_coupling::{
    evolve_planetary_thermal_coupling, PlanetaryThermalCouplingInput,
    PlanetaryThermalCouplingSnapshot, PlanetaryThermalLayerInput, ThermalLayerDomain,
};

/// Material law assigned to a crust or lithosphere layer for repeated thermal steps.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TemperatureDependentRockLayer {
    pub layer_id: String,
    pub rock: RockType,
    pub porosity: f64,
}

/// Result of one conservative thermal step plus the updated state for the next step.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct TemperatureDependentThermalStep {
    pub coupling: PlanetaryThermalCouplingSnapshot,
    pub next_input: PlanetaryThermalCouplingInput,
}

/// Advance one thermal step using conductivity evaluated at each rock layer's
/// current temperature. The returned input carries the new temperatures and
/// refreshed conductivities for the next call. Heat capacity is held fixed
/// during and between these steps so the underlying finite-volume energy
/// accounting remains conservative with a consistent areal-capacity basis.
pub fn evolve_planetary_thermal_coupling_with_rock_temperature(
    input: &PlanetaryThermalCouplingInput,
    rock_layers: &[TemperatureDependentRockLayer],
) -> Result<TemperatureDependentThermalStep, String> {
    let mut step_input = input.clone();
    let mut seen = std::collections::BTreeSet::new();
    for model in rock_layers {
        if model.layer_id.trim().is_empty() || !seen.insert(model.layer_id.clone()) {
            return Err("Temperature-dependent rock layer IDs must be non-empty and unique.".into());
        }
        let layer = step_input.layers.iter_mut()
            .find(|layer| layer.id == model.layer_id)
            .ok_or_else(|| format!("Temperature-dependent rock layer '{}' was not found.", model.layer_id))?;
        if !matches!(layer.domain, ThermalLayerDomain::Crust | ThermalLayerDomain::Lithosphere) {
            return Err(format!("Temperature-dependent rock model '{}' must target a crust or lithosphere layer.", model.layer_id));
        }
        let properties = derive_rock_thermal_properties_at_temperature(
            model.rock, model.porosity, layer.temperature_k,
        )?;
        layer.thermal_conductivity_w_mk = properties.thermal_conductivity_w_mk;
    }

    let coupling = evolve_planetary_thermal_coupling(&step_input)?;
    let mut next_input = step_input;
    for (layer, snapshot) in next_input.layers.iter_mut().zip(&coupling.layers) {
        layer.temperature_k = snapshot.temperature_after_k;
    }
    for model in rock_layers {
        let layer = next_input.layers.iter_mut()
            .find(|layer| layer.id == model.layer_id)
            .expect("rock layer IDs were validated before evolving");
        let properties = derive_rock_thermal_properties_at_temperature(
            model.rock, model.porosity, layer.temperature_k,
        )?;
        layer.thermal_conductivity_w_mk = properties.thermal_conductivity_w_mk;
    }
    Ok(TemperatureDependentThermalStep { coupling, next_input })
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
    for deposit in &surface.layers {
        let properties = derive_surface_thermal_properties(
            deposit.material, deposit.bulk_density_kg_m3, deposit.porosity,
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
        assert_eq!(result.next_input.layers[1].specific_heat_j_kg_k,
            input.layers[1].specific_heat_j_kg_k);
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
}
