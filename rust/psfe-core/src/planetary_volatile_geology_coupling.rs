//! Conservative volatile exchange across mantle, crust, surface and atmosphere.
//!
//! The geological structure supplies body identity and the existence/mass scale of
//! the crust and mantle. Explicit per-step transfer fractions control the reduced-order
//! mantle-to-crust and crust-to-surface reservoirs; the final surface/atmosphere step
//! uses the species-aware kinetic exchange model. No reservoir is silently discarded.

use serde::{Deserialize, Serialize};

use crate::planetary_structure::PlanetaryStructureAssemblySnapshot;
use crate::planetary_surface_materials::SurfaceMaterialKind;
use crate::planetary_thermal_coupling::{
    evolve_planetary_thermal_coupling, PlanetaryThermalCouplingInput,
    PlanetaryThermalCouplingSnapshot, ThermalLayerDomain,
};
use crate::planetary_volatile_cycle::{
    exchange_planetary_volatile, exchange_planetary_volatile_batch,
    PlanetaryVolatileBatchInput, PlanetaryVolatileBatchSnapshot,
    PlanetaryVolatileSpeciesInventory, PlanetaryVolatileExchangeSnapshot,
    PlanetaryVolatileSpecies, PlanetaryVolatileExchangeInput,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileGeologyCouplingInput {
    pub structure: PlanetaryStructureAssemblySnapshot,
    pub species: PlanetaryVolatileSpecies,
    pub mantle_volatile_mass_kg: f64,
    pub crust_volatile_mass_kg: f64,
    pub surface_volatile_mass_kg: f64,
    pub atmospheric_mass_kg: f64,
    pub atmospheric_species_mass_kg: f64,
    pub surface_material: SurfaceMaterialKind,
    pub surface_area_m2: f64,
    pub surface_gravity_m_per_s2: f64,
    pub surface_temperature_k: f64,
    pub timestep_seconds: f64,
    /// Fraction of the remaining mantle volatile reservoir transferred into crust.
    pub mantle_to_crust_fraction_per_step: f64,
    /// Fraction of the post-degassing crust reservoir transferred to surface deposits.
    pub crust_to_surface_fraction_per_step: f64,
    pub accommodation_coefficient: Option<f64>,
    /// Optional geological thermal column. When supplied, volatile latent heat is
    /// applied once alongside the caller's existing radiative/geothermal fluxes.
    pub thermal_column: Option<PlanetaryThermalCouplingInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileGeologyCouplingSnapshot {
    pub body_id: String,
    pub species: PlanetaryVolatileSpecies,
    pub mantle_volatile_mass_after_kg: f64,
    pub crust_volatile_mass_after_kg: f64,
    pub surface_volatile_mass_after_kg: f64,
    pub atmospheric_species_mass_after_kg: f64,
    pub atmospheric_mass_after_kg: f64,
    pub mantle_to_crust_transfer_kg: f64,
    pub crust_to_surface_transfer_kg: f64,
    pub surface_atmosphere_exchange: PlanetaryVolatileExchangeSnapshot,
    pub total_volatile_mass_before_kg: f64,
    pub total_volatile_mass_after_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub latent_surface_heat_flux_w_m2: Option<f64>,
    pub thermal_column: Option<PlanetaryThermalCouplingSnapshot>,
    pub caveats: Vec<String>,
}

fn nonnegative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        Err(format!("{name} must be finite and non-negative."))
    } else {
        Ok(())
    }
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        Err(format!("{name} must be finite and positive."))
    } else {
        Ok(())
    }
}

fn fraction(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        Err(format!("{name} must be in [0, 1]."))
    } else {
        Ok(())
    }
}

/// Transfer one volatile species through the geological reservoirs into the atmosphere.
pub fn evolve_planetary_volatile_geology_coupling(
    input: &PlanetaryVolatileGeologyCouplingInput,
) -> Result<PlanetaryVolatileGeologyCouplingSnapshot, String> {
    let structure = &input.structure;
    if structure.body_id.trim().is_empty() {
        return Err("Geological structure bodyId must not be empty.".into());
    }
    if structure.crust.is_none() || structure.interior.is_none() {
        return Err("Volatile geology coupling requires explicit crust and mantle/interior models.".into());
    }
    if structure.crust_mass_kg <= 0.0 || structure.mantle_mass_kg <= 0.0 {
        return Err("Volatile geology coupling requires positive crust and mantle masses.".into());
    }
    if structure.crust.as_ref().map(|x| x.body_id.as_str()) != Some(structure.body_id.as_str())
        || structure.interior.as_ref().map(|x| x.body_id.as_str()) != Some(structure.body_id.as_str()) {
        return Err("Crust and mantle body IDs must match the unified structure.".into());
    }

    for (value, name) in [
        (input.mantle_volatile_mass_kg, "mantleVolatileMassKg"),
        (input.crust_volatile_mass_kg, "crustVolatileMassKg"),
        (input.surface_volatile_mass_kg, "surfaceVolatileMassKg"),
        (input.atmospheric_mass_kg, "atmosphericMassKg"),
        (input.atmospheric_species_mass_kg, "atmosphericSpeciesMassKg"),
    ] {
        nonnegative(value, name)?;
    }
    positive(input.surface_area_m2, "surfaceAreaM2")?;
    positive(input.surface_gravity_m_per_s2, "surfaceGravityMPerS2")?;
    positive(input.surface_temperature_k, "surfaceTemperatureK")?;
    positive(input.timestep_seconds, "timestepSeconds")?;
    fraction(input.mantle_to_crust_fraction_per_step, "mantleToCrustFractionPerStep")?;
    fraction(input.crust_to_surface_fraction_per_step, "crustToSurfaceFractionPerStep")?;
    if input.atmospheric_species_mass_kg > input.atmospheric_mass_kg {
        return Err("Atmospheric volatile mass cannot exceed total atmospheric mass.".into());
    }
    if input.mantle_volatile_mass_kg > structure.mantle_mass_kg
        || input.crust_volatile_mass_kg > structure.crust_mass_kg
    {
        return Err("Mantle or crust volatile reservoir mass exceeds its represented host mass.".into());
    }

    let total_before = input.mantle_volatile_mass_kg
        + input.crust_volatile_mass_kg
        + input.surface_volatile_mass_kg
        + input.atmospheric_species_mass_kg;

    let mantle_to_crust = input.mantle_volatile_mass_kg
        * input.mantle_to_crust_fraction_per_step;
    let mantle_after = input.mantle_volatile_mass_kg - mantle_to_crust;
    let crust_before_surface = input.crust_volatile_mass_kg + mantle_to_crust;
    if crust_before_surface > structure.crust_mass_kg {
        return Err("Mantle degassing would overfill the represented crust volatile reservoir.".into());
    }
    let crust_to_surface = crust_before_surface * input.crust_to_surface_fraction_per_step;
    let crust_after = crust_before_surface - crust_to_surface;
    let surface_before_exchange = input.surface_volatile_mass_kg + crust_to_surface;

    let exchange_input = PlanetaryVolatileExchangeInput {
        body_id: structure.body_id.clone(),
        species: input.species,
        surface_material: input.surface_material,
        surface_area_m2: input.surface_area_m2,
        surface_gravity_m_per_s2: input.surface_gravity_m_per_s2,
        surface_temperature_k: input.surface_temperature_k,
        atmospheric_mass_kg: input.atmospheric_mass_kg,
        atmospheric_species_mass_kg: input.atmospheric_species_mass_kg,
        surface_reservoir_mass_kg: surface_before_exchange,
        time_step_seconds: input.timestep_seconds,
        accommodation_coefficient: input.accommodation_coefficient,
        latent_heat_sublimation_j_kg: None,
    };
    let exchange = exchange_planetary_volatile(&exchange_input)?;
    let (latent_surface_heat_flux, thermal_snapshot) = if let Some(mut thermal) = input.thermal_column.clone() {
        if thermal.body_id != structure.body_id {
            return Err("Volatile and thermal-column body IDs must match.".into());
        }
        let timestep_scale = thermal.timestep_seconds.abs().max(input.timestep_seconds.abs()).max(1.0);
        if (thermal.timestep_seconds - input.timestep_seconds).abs() > 1.0e-8 * timestep_scale {
            return Err("Volatile and thermal-column timesteps must match.".into());
        }
        let surface = thermal.layers.first()
            .ok_or_else(|| "A thermal surface layer is required when latent heat is coupled.".to_string())?;
        if surface.domain != ThermalLayerDomain::Surface {
            return Err("The first thermal layer must represent the planetary surface.".into());
        }
        let temperature_scale = surface.temperature_k.abs().max(input.surface_temperature_k.abs()).max(1.0);
        if (surface.temperature_k - input.surface_temperature_k).abs() > 1.0e-6 * temperature_scale {
            return Err("Volatile exchange and thermal-column surface temperatures must match.".into());
        }
        let latent_flux = exchange.surface_energy_change_j
            / (input.surface_area_m2 * input.timestep_seconds);
        if !latent_flux.is_finite() {
            return Err("Volatile latent-heat flux is non-finite.".into());
        }
        thermal.surface_net_heat_flux_w_m2 += latent_flux;
        let result = evolve_planetary_thermal_coupling(&thermal)?;
        (Some(latent_flux), Some(result))
    } else {
        (None, None)
    };
    let surface_after = exchange.surface_reservoir_mass_after_kg;
    let atmosphere_species_after = exchange.atmospheric_species_mass_after_kg;
    let atmosphere_after = exchange.atmospheric_mass_after_kg;
    let total_after = mantle_after + crust_after + surface_after + atmosphere_species_after;
    let mass_error = total_before - total_after;
    let scale = total_before.abs().max(total_after.abs()).max(1.0);
    if !mass_error.is_finite() || mass_error.abs() > 1.0e-10 * scale {
        return Err("Combined mantle-crust-surface-atmosphere volatile mass ledger did not close.".into());
    }

    Ok(PlanetaryVolatileGeologyCouplingSnapshot {
        body_id: structure.body_id.clone(),
        species: input.species,
        mantle_volatile_mass_after_kg: mantle_after,
        crust_volatile_mass_after_kg: crust_after,
        surface_volatile_mass_after_kg: surface_after,
        atmospheric_species_mass_after_kg: atmosphere_species_after,
        atmospheric_mass_after_kg: atmosphere_after,
        mantle_to_crust_transfer_kg: mantle_to_crust,
        crust_to_surface_transfer_kg: crust_to_surface,
        surface_atmosphere_exchange: exchange,
        total_volatile_mass_before_kg: total_before,
        total_volatile_mass_after_kg: total_after,
        mass_conservation_error_kg: mass_error,
        latent_surface_heat_flux_w_m2: latent_surface_heat_flux,
        thermal_column: thermal_snapshot,
        caveats: vec![
            "Mantle-to-crust and crust-to-surface transfers use caller-supplied per-step fractions; magma transport, tectonics, fracture networks and eruption physics are not explicitly solved.".into(),
            "The host structure constrains body identity and available crust/mantle mass, but volatile concentrations and mineral-specific solubilities are not yet derived from mineral chemistry.".into(),
            "Surface-to-atmosphere exchange uses a species-specific reduced-order kinetic flux. Atmospheric chemistry, photolysis, escape and atmospheric redox reactions are outside this coupling.".into(),
            "When a thermal column is supplied, latent heat is applied once to its surface boundary flux together with any caller-supplied radiative flux; atmospheric temperature and enthalpy are not advanced by this adapter.".into(),
            "The module is a generation-time reservoir model. It does not add runtime geology or atmospheric evolution to Astral-1.".into(),
        ],
    })
}


/// Per-species volatile reservoirs entering one simultaneous geological transfer step.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileGeologyInventory {
    pub species: PlanetaryVolatileSpecies,
    pub surface_material: SurfaceMaterialKind,
    pub mantle_volatile_mass_kg: f64,
    pub crust_volatile_mass_kg: f64,
    pub surface_reservoir_mass_kg: f64,
    pub atmospheric_species_mass_kg: f64,
    pub accommodation_coefficient: Option<f64>,
}

/// Shared geometry, transfer rates and thermal boundary for a multi-species step.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileGeologyBatchInput {
    pub structure: PlanetaryStructureAssemblySnapshot,
    pub surface_area_m2: f64,
    pub surface_gravity_m_per_s2: f64,
    pub surface_temperature_k: f64,
    pub atmospheric_mass_kg: f64,
    pub timestep_seconds: f64,
    pub mantle_to_crust_fraction_per_step: f64,
    pub crust_to_surface_fraction_per_step: f64,
    pub inventories: Vec<PlanetaryVolatileGeologyInventory>,
    pub thermal_column: Option<PlanetaryThermalCouplingInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileGeologySpeciesSnapshot {
    pub species: PlanetaryVolatileSpecies,
    pub mantle_mass_before_kg: f64,
    pub mantle_mass_after_kg: f64,
    pub crust_mass_before_kg: f64,
    pub crust_mass_after_kg: f64,
    pub surface_mass_before_kg: f64,
    pub surface_mass_after_kg: f64,
    pub atmospheric_species_mass_before_kg: f64,
    pub atmospheric_species_mass_after_kg: f64,
    pub mantle_to_crust_transfer_kg: f64,
    pub crust_to_surface_transfer_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileGeologyBatchSnapshot {
    pub body_id: String,
    pub species: Vec<PlanetaryVolatileGeologySpeciesSnapshot>,
    pub surface_atmosphere_exchange: PlanetaryVolatileBatchSnapshot,
    pub mantle_to_crust_total_kg: f64,
    pub crust_to_surface_total_kg: f64,
    pub total_volatile_mass_before_kg: f64,
    pub total_volatile_mass_after_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub latent_surface_heat_flux_w_m2: Option<f64>,
    pub thermal_column: Option<PlanetaryThermalCouplingSnapshot>,
    pub caveats: Vec<String>,
}

/// Move all tracked species through mantle, crust, surface and atmosphere together.
/// Every species sees the same initial atmospheric column; host capacities are checked
/// against aggregate post-transfer inventories rather than one species at a time.
pub fn evolve_planetary_volatile_geology_batch(
    input: &PlanetaryVolatileGeologyBatchInput,
) -> Result<PlanetaryVolatileGeologyBatchSnapshot, String> {
    let structure = &input.structure;
    if structure.body_id.trim().is_empty()
        || structure.crust.is_none()
        || structure.interior.is_none()
        || structure.crust.as_ref().map(|x| x.body_id.as_str()) != Some(structure.body_id.as_str())
        || structure.interior.as_ref().map(|x| x.body_id.as_str()) != Some(structure.body_id.as_str())
    {
        return Err("A unified geological structure with matching crust and mantle body IDs is required.".into());
    }
    positive(structure.crust_mass_kg, "structure.crustMassKg")?;
    positive(structure.mantle_mass_kg, "structure.mantleMassKg")?;
    positive(input.surface_area_m2, "surfaceAreaM2")?;
    positive(input.surface_gravity_m_per_s2, "surfaceGravityMPerS2")?;
    positive(input.surface_temperature_k, "surfaceTemperatureK")?;
    positive(input.timestep_seconds, "timestepSeconds")?;
    nonnegative(input.atmospheric_mass_kg, "atmosphericMassKg")?;
    fraction(input.mantle_to_crust_fraction_per_step, "mantleToCrustFractionPerStep")?;
    fraction(input.crust_to_surface_fraction_per_step, "crustToSurfaceFractionPerStep")?;
    if input.inventories.is_empty() {
        return Err("At least one geological volatile inventory is required.".into());
    }

    let mut seen = std::collections::HashSet::new();
    let mut mantle_total_before = 0.0;
    let mut crust_total_before = 0.0;
    let mut surface_total_before = 0.0;
    let mut atmosphere_species_total = 0.0;
    let mut mantle_total_after = 0.0;
    let mut crust_total_after = 0.0;
    let mut mantle_to_crust_total = 0.0;
    let mut crust_to_surface_total = 0.0;
    let mut species_state = Vec::with_capacity(input.inventories.len());
    let mut batch_inventories = Vec::with_capacity(input.inventories.len());

    for inventory in &input.inventories {
        if !seen.insert(inventory.species) {
            return Err("A volatile species may appear only once in a geological batch.".into());
        }
        for (value, name) in [
            (inventory.mantle_volatile_mass_kg, "mantleVolatileMassKg"),
            (inventory.crust_volatile_mass_kg, "crustVolatileMassKg"),
            (inventory.surface_reservoir_mass_kg, "surfaceReservoirMassKg"),
            (inventory.atmospheric_species_mass_kg, "atmosphericSpeciesMassKg"),
        ] {
            nonnegative(value, name)?;
        }
        if let Some(coefficient) = inventory.accommodation_coefficient {
            if !coefficient.is_finite() || !(0.0..=1.0).contains(&coefficient) {
                return Err("Accommodation coefficients must be finite and in [0, 1].".into());
            }
        }
        let mantle_transfer = inventory.mantle_volatile_mass_kg
            * input.mantle_to_crust_fraction_per_step;
        let mantle_after = inventory.mantle_volatile_mass_kg - mantle_transfer;
        let crust_before_surface = inventory.crust_volatile_mass_kg + mantle_transfer;
        let crust_transfer = crust_before_surface * input.crust_to_surface_fraction_per_step;
        let crust_after = crust_before_surface - crust_transfer;
        let surface_before_exchange = inventory.surface_reservoir_mass_kg + crust_transfer;

        mantle_total_before += inventory.mantle_volatile_mass_kg;
        crust_total_before += inventory.crust_volatile_mass_kg;
        surface_total_before += inventory.surface_reservoir_mass_kg;
        atmosphere_species_total += inventory.atmospheric_species_mass_kg;
        mantle_total_after += mantle_after;
        crust_total_after += crust_after;
        mantle_to_crust_total += mantle_transfer;
        crust_to_surface_total += crust_transfer;

        species_state.push(PlanetaryVolatileGeologySpeciesSnapshot {
            species: inventory.species,
            mantle_mass_before_kg: inventory.mantle_volatile_mass_kg,
            mantle_mass_after_kg: mantle_after,
            crust_mass_before_kg: inventory.crust_volatile_mass_kg,
            crust_mass_after_kg: crust_after,
            surface_mass_before_kg: inventory.surface_reservoir_mass_kg,
            surface_mass_after_kg: 0.0,
            atmospheric_species_mass_before_kg: inventory.atmospheric_species_mass_kg,
            atmospheric_species_mass_after_kg: 0.0,
            mantle_to_crust_transfer_kg: mantle_transfer,
            crust_to_surface_transfer_kg: crust_transfer,
        });
        batch_inventories.push(PlanetaryVolatileSpeciesInventory {
            species: inventory.species,
            surface_material: inventory.surface_material,
            atmospheric_species_mass_kg: inventory.atmospheric_species_mass_kg,
            surface_reservoir_mass_kg: surface_before_exchange,
            accommodation_coefficient: inventory.accommodation_coefficient,
            latent_heat_sublimation_j_kg: None,
        });
    }

    if mantle_total_before > structure.mantle_mass_kg
        || mantle_total_after > structure.mantle_mass_kg
    {
        return Err("Aggregate mantle volatile inventory exceeds represented mantle mass.".into());
    }
    if crust_total_before + mantle_to_crust_total > structure.crust_mass_kg {
        return Err("Aggregate mantle degassing would overfill the represented crust.".into());
    }
    if atmosphere_species_total > input.atmospheric_mass_kg
        && atmosphere_species_total - input.atmospheric_mass_kg
            > 1.0e-12 * input.atmospheric_mass_kg.max(1.0)
    {
        return Err("Aggregate tracked atmospheric species exceed total atmospheric mass.".into());
    }

    let exchange = exchange_planetary_volatile_batch(&PlanetaryVolatileBatchInput {
        body_id: structure.body_id.clone(),
        surface_area_m2: input.surface_area_m2,
        surface_gravity_m_per_s2: input.surface_gravity_m_per_s2,
        surface_temperature_k: input.surface_temperature_k,
        atmospheric_mass_kg: input.atmospheric_mass_kg,
        time_step_seconds: input.timestep_seconds,
        inventories: batch_inventories,
    })?;
    for state in &mut species_state {
        let result = exchange.species_exchanges.iter()
            .find(|x| x.species == state.species)
            .ok_or_else(|| "Batch exchange omitted a tracked volatile species.".to_string())?;
        state.surface_mass_after_kg = result.surface_reservoir_mass_after_kg;
        state.atmospheric_species_mass_after_kg = result.atmospheric_species_mass_after_kg;
    }

    let total_before = mantle_total_before + crust_total_before
        + surface_total_before + atmosphere_species_total;
    let total_after = mantle_total_after + crust_total_after
        + species_state.iter().map(|x| x.surface_mass_after_kg + x.atmospheric_species_mass_after_kg).sum::<f64>();
    let mass_error = total_before - total_after;
    let mass_scale = total_before.abs().max(total_after.abs()).max(1.0);
    if !mass_error.is_finite() || mass_error.abs() > 1.0e-10 * mass_scale {
        return Err("Combined multi-species mantle-crust-surface-atmosphere mass ledger did not close.".into());
    }

    let (latent_flux, thermal_snapshot) = if let Some(mut thermal) = input.thermal_column.clone() {
        if thermal.body_id != structure.body_id {
            return Err("Volatile and thermal-column body IDs must match.".into());
        }
        let time_scale = thermal.timestep_seconds.abs().max(input.timestep_seconds.abs()).max(1.0);
        if (thermal.timestep_seconds - input.timestep_seconds).abs() > 1.0e-8 * time_scale {
            return Err("Volatile and thermal-column timesteps must match.".into());
        }
        let surface = thermal.layers.first()
            .ok_or_else(|| "A thermal surface layer is required when latent heat is coupled.".to_string())?;
        if surface.domain != ThermalLayerDomain::Surface {
            return Err("The first thermal layer must represent the planetary surface.".into());
        }
        let temperature_scale = surface.temperature_k.abs().max(input.surface_temperature_k.abs()).max(1.0);
        if (surface.temperature_k - input.surface_temperature_k).abs() > 1.0e-6 * temperature_scale {
            return Err("Volatile exchange and thermal-column surface temperatures must match.".into());
        }
        let latent_energy_j: f64 = exchange.species_exchanges.iter()
            .map(|x| x.surface_energy_change_j).sum();
        let flux = latent_energy_j / (input.surface_area_m2 * input.timestep_seconds);
        if !flux.is_finite() {
            return Err("Combined volatile latent-heat flux is non-finite.".into());
        }
        thermal.surface_net_heat_flux_w_m2 += flux;
        (Some(flux), Some(evolve_planetary_thermal_coupling(&thermal)?))
    } else {
        (None, None)
    };

    Ok(PlanetaryVolatileGeologyBatchSnapshot {
        body_id: structure.body_id.clone(),
        species: species_state,
        surface_atmosphere_exchange: exchange,
        mantle_to_crust_total_kg: mantle_to_crust_total,
        crust_to_surface_total_kg: crust_to_surface_total,
        total_volatile_mass_before_kg: total_before,
        total_volatile_mass_after_kg: total_after,
        mass_conservation_error_kg: mass_error,
        latent_surface_heat_flux_w_m2: latent_flux,
        thermal_column: thermal_snapshot,
        caveats: vec![
            "Mantle-to-crust and crust-to-surface transfer fractions are reduced-order generation inputs, not a resolved magma transport or tectonic eruption solver.".into(),
            "Host capacity checks use aggregate tracked volatile mass; mineral-specific solubility and volatile partition coefficients are not yet derived from mineral chemistry.".into(),
            "All atmospheric exchanges are evaluated simultaneously from the same initial atmospheric column.".into(),
            "Latent heat from all species is summed with its physical sign and applied once to the surface thermal boundary.".into(),
            "This is a generation-time calculation. Astral-1 receives the final static state and does not evolve these reservoirs during gameplay.".into(),
        ],
    })
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_crust::{CrustLayerInput, CrustRegionInput, PlanetaryCrustInput};
    use crate::planetary_interior::{LithosphereLayerInput, MantleShellInput, PlanetaryInteriorInput};
    use crate::planetary_materials::RockType;
    use crate::planetary_structure::{
        assemble_planetary_structure, PlanetaryBodyArchetype, PlanetaryStructureAssemblyInput,
    };

    pub(super) fn structure() -> PlanetaryStructureAssemblySnapshot {
        let body_id = "volatile-geology-world".to_string();
        let body_mass = 5.0e24;
        let radius = 6.0e6;
        let crust = PlanetaryCrustInput {
            body_id: body_id.clone(),
            body_mass_kg: body_mass,
            body_radius_m: radius,
            regions: vec![CrustRegionInput {
                id: "temperate".into(),
                surface_coverage_fraction: 1.0,
                layers: vec![CrustLayerInput {
                    id: "upper-crust".into(), rock: RockType::Basalt,
                    thickness_m: 20_000.0, porosity: 0.08,
                    top_temperature_k: 280.0, bottom_temperature_k: 700.0,
                }],
            }],
        };
        let interior = PlanetaryInteriorInput {
            body_id: body_id.clone(),
            body_mass_kg: body_mass,
            body_radius_m: radius,
            crust_thickness_m: 20_000.0,
            lithosphere: vec![LithosphereLayerInput {
                id: "lithosphere".into(), rock: RockType::Basalt, porosity: 0.05,
                thickness_m: 40_000.0, temperature_top_k: 500.0, temperature_bottom_k: 1400.0,
                young_modulus_pa: 7.0e10, yield_strength_pa: 2.0e8,
                thermal_conductivity_w_mk: 2.5,
            }],
            mantle: vec![MantleShellInput {
                id: "upper-mantle".into(), rock: RockType::Peridotite,
                thickness_m: 1_000_000.0, reference_density_kg_m3: 3300.0,
                reference_temperature_k: 1500.0, mean_temperature_k: 1600.0,
                bulk_modulus_pa: 1.3e11, thermal_expansivity_per_k: 3.0e-5,
                dynamic_viscosity_pa_s: 1.0e21, heat_capacity_j_kgk: 1200.0,
                thermal_conductivity_w_mk: 4.0,
            }],
        };
        assemble_planetary_structure(&PlanetaryStructureAssemblyInput {
            body_id, archetype: PlanetaryBodyArchetype::Terrestrial,
            body_mass_kg: body_mass, body_radius_m: radius,
            crust: Some(crust), interior: Some(interior), core: None,
            surface_regions: vec![],
        }).unwrap()
    }

    fn sample() -> PlanetaryVolatileGeologyCouplingInput {
        let structure = structure();
        PlanetaryVolatileGeologyCouplingInput {
            structure,
            species: PlanetaryVolatileSpecies::CO2,
            mantle_volatile_mass_kg: 1.0e18,
            crust_volatile_mass_kg: 1.0e16,
            surface_volatile_mass_kg: 1.0e15,
            atmospheric_mass_kg: 5.0e18,
            atmospheric_species_mass_kg: 1.0e15,
            surface_material: SurfaceMaterialKind::SnowOrFrost,
            surface_area_m2: 5.1e14,
            surface_gravity_m_per_s2: 9.8,
            surface_temperature_k: 180.0,
            timestep_seconds: 3600.0,
            mantle_to_crust_fraction_per_step: 1.0e-4,
            crust_to_surface_fraction_per_step: 1.0e-3,
            accommodation_coefficient: Some(0.5),
            thermal_column: None,
        }
    }

    #[test]
    fn volatile_moves_through_all_four_reservoirs_and_closes_mass() {
        let result = evolve_planetary_volatile_geology_coupling(&sample()).unwrap();
        assert!(result.mantle_to_crust_transfer_kg > 0.0);
        assert!(result.crust_to_surface_transfer_kg > 0.0);
        assert!(result.surface_volatile_mass_after_kg >= 0.0);
        assert!(result.atmospheric_species_mass_after_kg >= 0.0);
        assert!(result.mass_conservation_error_kg.abs() < 1.0e7);
    }

    #[test]
    fn accepts_all_supported_volatile_species_with_explicit_frost_identity() {
        for (species, temperature) in [
            (PlanetaryVolatileSpecies::CO2, 180.0),
            (PlanetaryVolatileSpecies::CH4, 80.0),
            (PlanetaryVolatileSpecies::NH3, 170.0),
            (PlanetaryVolatileSpecies::SO2, 180.0),
            (PlanetaryVolatileSpecies::H2S, 170.0),
        ] {
            let mut input = sample();
            input.species = species;
            input.surface_temperature_k = temperature;
            let result = evolve_planetary_volatile_geology_coupling(&input).unwrap();
            assert!(result.mass_conservation_error_kg.abs() < 1.0e7);
        }
    }

    #[test]
    fn rejects_missing_crust_or_mantle_and_reservoir_overdraw() {
        let mut input = sample();
        input.structure.interior = None;
        assert!(evolve_planetary_volatile_geology_coupling(&input).is_err());
        let mut input = sample();
        input.mantle_volatile_mass_kg = input.structure.mantle_mass_kg * 1.01;
        assert!(evolve_planetary_volatile_geology_coupling(&input).is_err());
    }

    #[test]
    fn latent_heat_is_applied_once_to_the_surface_crust_mantle_column() {
        use crate::planetary_thermal_coupling::PlanetaryThermalLayerInput;
        let mut input = sample();
        input.thermal_column = Some(PlanetaryThermalCouplingInput {
            body_id: input.structure.body_id.clone(),
            timestep_seconds: input.timestep_seconds,
            surface_net_heat_flux_w_m2: 25.0,
            basal_internal_heat_flux_w_m2: 0.02,
            layers: vec![
                PlanetaryThermalLayerInput {
                    id: "surface".into(), domain: ThermalLayerDomain::Surface,
                    thickness_m: 1.0, density_kg_m3: 1000.0,
                    specific_heat_j_kg_k: 1000.0, thermal_conductivity_w_mk: 1.0,
                    temperature_k: input.surface_temperature_k,
                },
                PlanetaryThermalLayerInput {
                    id: "crust".into(), domain: ThermalLayerDomain::Crust,
                    thickness_m: 100.0, density_kg_m3: 2800.0,
                    specific_heat_j_kg_k: 900.0, thermal_conductivity_w_mk: 2.5,
                    temperature_k: 500.0,
                },
                PlanetaryThermalLayerInput {
                    id: "upper-mantle".into(), domain: ThermalLayerDomain::UpperMantle,
                    thickness_m: 1000.0, density_kg_m3: 3300.0,
                    specific_heat_j_kg_k: 1200.0, thermal_conductivity_w_mk: 4.0,
                    temperature_k: 1200.0,
                },
            ],
        });
        let area = input.surface_area_m2;
        let dt = input.timestep_seconds;
        let result = evolve_planetary_volatile_geology_coupling(&input).unwrap();
        let latent_flux = result.latent_surface_heat_flux_w_m2.unwrap();
        let thermal = result.thermal_column.as_ref().unwrap();
        assert!((thermal.surface_energy_input_j_m2 - (25.0 + latent_flux) * dt).abs() < 1.0e-5);
        assert!((latent_flux - result.surface_atmosphere_exchange.surface_energy_change_j / (area * dt)).abs() < 1.0e-12);
        assert!(thermal.energy_closure_relative_error < 1.0e-12);
    }

    #[test]
    fn rejects_thermal_column_for_another_body_or_timestep() {
        let mut input = sample();
        input.thermal_column = Some(PlanetaryThermalCouplingInput {
            body_id: "other-world".into(),
            timestep_seconds: input.timestep_seconds,
            surface_net_heat_flux_w_m2: 0.0,
            basal_internal_heat_flux_w_m2: 0.0,
            layers: vec![],
        });
        assert!(evolve_planetary_volatile_geology_coupling(&input).is_err());
    }

    #[test]
    fn rejects_wrong_body_or_invalid_transfer_fractions() {
        let mut input = sample();
        input.structure.body_id = "other".into();
        assert!(evolve_planetary_volatile_geology_coupling(&input).is_err());
        let mut input = sample();
        input.crust_to_surface_fraction_per_step = 1.1;
        assert!(evolve_planetary_volatile_geology_coupling(&input).is_err());
    }
}


#[cfg(test)]
mod batch_tests {
    use super::*;

    fn inventory(species: PlanetaryVolatileSpecies, mantle: f64, crust: f64) -> PlanetaryVolatileGeologyInventory {
        PlanetaryVolatileGeologyInventory {
            species,
            surface_material: if species == PlanetaryVolatileSpecies::H2O {
                SurfaceMaterialKind::WaterIceDeposit
            } else {
                SurfaceMaterialKind::SnowOrFrost
            },
            mantle_volatile_mass_kg: mantle,
            crust_volatile_mass_kg: crust,
            surface_reservoir_mass_kg: 1.0e15,
            atmospheric_species_mass_kg: 1.0e15,
            accommodation_coefficient: Some(0.5),
        }
    }

    fn batch(inventories: Vec<PlanetaryVolatileGeologyInventory>) -> PlanetaryVolatileGeologyBatchInput {
        PlanetaryVolatileGeologyBatchInput {
            structure: super::tests::structure(),
            surface_area_m2: 5.1e14,
            surface_gravity_m_per_s2: 9.8,
            surface_temperature_k: 180.0,
            atmospheric_mass_kg: 5.0e18,
            timestep_seconds: 3600.0,
            mantle_to_crust_fraction_per_step: 1.0e-4,
            crust_to_surface_fraction_per_step: 1.0e-3,
            inventories,
            thermal_column: None,
        }
    }

    #[test]
    fn multi_species_geology_batch_closes_mass_across_all_four_reservoirs() {
        let result = evolve_planetary_volatile_geology_batch(&batch(vec![
            inventory(PlanetaryVolatileSpecies::CO2, 1.0e18, 1.0e16),
            inventory(PlanetaryVolatileSpecies::SO2, 2.0e17, 2.0e15),
            inventory(PlanetaryVolatileSpecies::H2S, 1.0e17, 1.0e15),
        ])).unwrap();
        assert_eq!(result.species.len(), 3);
        assert!(result.mass_conservation_error_kg.abs()
            <= 1.0e-10 * result.total_volatile_mass_before_kg.max(1.0));
        assert!(result.mantle_to_crust_total_kg > 0.0);
        assert!(result.crust_to_surface_total_kg > 0.0);
    }

    #[test]
    fn geology_batch_is_independent_of_inventory_order() {
        let co2 = inventory(PlanetaryVolatileSpecies::CO2, 1.0e18, 1.0e16);
        let so2 = inventory(PlanetaryVolatileSpecies::SO2, 2.0e17, 2.0e15);
        let a = evolve_planetary_volatile_geology_batch(&batch(vec![co2.clone(), so2.clone()])).unwrap();
        let b = evolve_planetary_volatile_geology_batch(&batch(vec![so2, co2])).unwrap();
        assert_eq!(a.surface_atmosphere_exchange.atmospheric_mass_after_kg,
            b.surface_atmosphere_exchange.atmospheric_mass_after_kg);
        for species in [PlanetaryVolatileSpecies::CO2, PlanetaryVolatileSpecies::SO2] {
            let left = a.species.iter().find(|x| x.species == species).unwrap();
            let right = b.species.iter().find(|x| x.species == species).unwrap();
            assert_eq!(left.mantle_mass_after_kg, right.mantle_mass_after_kg);
            assert_eq!(left.surface_mass_after_kg, right.surface_mass_after_kg);
        }
    }

    #[test]
    fn geology_batch_checks_aggregate_host_capacity_and_duplicate_species() {
        let mantle_host_mass = super::tests::structure().mantle_mass_kg;
        let too_much = batch(vec![
            inventory(PlanetaryVolatileSpecies::CO2, 0.6 * mantle_host_mass, 0.0),
            inventory(PlanetaryVolatileSpecies::SO2, 0.6 * mantle_host_mass, 0.0),
        ]);
        assert!(evolve_planetary_volatile_geology_batch(&too_much).is_err());

        let duplicate = inventory(PlanetaryVolatileSpecies::CO2, 1.0e18, 1.0e16);
        assert!(evolve_planetary_volatile_geology_batch(&batch(vec![duplicate.clone(), duplicate])).is_err());
    }

    #[test]
    fn geology_batch_can_be_packaged_as_static_planet_generation_export() {
        let result = evolve_planetary_volatile_geology_batch(&batch(vec![
            inventory(PlanetaryVolatileSpecies::CO2, 1.0e18, 1.0e16),
            inventory(PlanetaryVolatileSpecies::SO2, 2.0e17, 2.0e15),
        ])).unwrap();
        let structure = super::tests::structure();
        let atmosphere = crate::planetary_atmosphere::AtmosphericVerticalProfileSnapshot {
            body_id: structure.body_id.clone(),
            atmosphere_regime: "temperate".into(),
            surface_pressure_pa: 1.0e5,
            atmospheric_mass_kg: result.surface_atmosphere_exchange.atmospheric_mass_after_kg,
            surface_gravity_m_per_s2: 9.8,
            mean_molecular_mass_kg_per_mol: 0.029,
            total_profile_thickness_m: 1.0e5,
            layers: vec![],
            caveats: vec![],
        };
        let export = crate::planetary_generation_export::build_planetary_generation_export(
            &crate::planetary_generation_export::PlanetaryGenerationExportInput {
                body_id: structure.body_id.clone(),
                body_mass_kg: structure.body_mass_kg,
                body_radius_m: structure.body_radius_m,
                structure: Some(structure),
                giant_structure: None,
                atmosphere_profile: Some(atmosphere),
                cloud_condensation: None,
                thermal_column: None,
                volatile_inventory: None,
                volatile_geology: Some(result),
            },
        ).unwrap();
        assert!(export.volatile_geology.is_some());
        assert_eq!(export.schema_version, 1);
    }
}
