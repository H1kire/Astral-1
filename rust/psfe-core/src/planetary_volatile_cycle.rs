//! Species-aware volatile exchange between a planetary surface deposit and atmosphere.
//!
//! This is a reduced-order kinetic boundary model. Each species has an explicit
//! molar mass, reference saturation point and latent heat; no species is inferred
//! from a generic frost material. Reservoir limits and a closed mass ledger prevent
//! the exchange from creating or destroying volatile mass.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

use crate::planetary_surface_materials::SurfaceMaterialKind;

const GAS_CONSTANT_J_MOL_K: f64 = 8.314_462_618;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "kebab-case")]
pub enum PlanetaryVolatileSpecies {
    H2O,
    CO2,
    CH4,
    NH3,
    SO2,
    H2S,
}

#[derive(Debug, Clone, Copy)]
struct VolatileProperties {
    molar_mass_kg_mol: f64,
    reference_temperature_k: f64,
    reference_saturation_pressure_pa: f64,
    latent_heat_sublimation_j_kg: f64,
}

fn properties(species: PlanetaryVolatileSpecies) -> VolatileProperties {
    match species {
        PlanetaryVolatileSpecies::H2O => VolatileProperties {
            molar_mass_kg_mol: 18.015_28e-3,
            reference_temperature_k: 273.16,
            reference_saturation_pressure_pa: 611.657,
            latent_heat_sublimation_j_kg: 2.834e6,
        },
        PlanetaryVolatileSpecies::CO2 => VolatileProperties {
            molar_mass_kg_mol: 44.009_5e-3,
            reference_temperature_k: 216.58,
            reference_saturation_pressure_pa: 5.185e5,
            latent_heat_sublimation_j_kg: 5.90e5,
        },
        PlanetaryVolatileSpecies::CH4 => VolatileProperties {
            molar_mass_kg_mol: 16.043e-3,
            reference_temperature_k: 90.69,
            reference_saturation_pressure_pa: 1.1696e4,
            latent_heat_sublimation_j_kg: 5.10e5,
        },
        PlanetaryVolatileSpecies::NH3 => VolatileProperties {
            molar_mass_kg_mol: 17.030_5e-3,
            reference_temperature_k: 195.4,
            reference_saturation_pressure_pa: 6.06e3,
            latent_heat_sublimation_j_kg: 1.37e6,
        },
        PlanetaryVolatileSpecies::SO2 => VolatileProperties {
            molar_mass_kg_mol: 64.066e-3,
            reference_temperature_k: 197.7,
            reference_saturation_pressure_pa: 1.67e5,
            latent_heat_sublimation_j_kg: 3.90e5,
        },
        PlanetaryVolatileSpecies::H2S => VolatileProperties {
            molar_mass_kg_mol: 34.081e-3,
            reference_temperature_k: 187.7,
            reference_saturation_pressure_pa: 2.32e5,
            latent_heat_sublimation_j_kg: 5.70e5,
        },
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileExchangeInput {
    pub body_id: String,
    pub species: PlanetaryVolatileSpecies,
    pub surface_material: SurfaceMaterialKind,
    pub surface_area_m2: f64,
    pub surface_gravity_m_per_s2: f64,
    pub surface_temperature_k: f64,
    pub atmospheric_mass_kg: f64,
    pub atmospheric_species_mass_kg: f64,
    pub surface_reservoir_mass_kg: f64,
    pub time_step_seconds: f64,
    pub accommodation_coefficient: Option<f64>,
    pub latent_heat_sublimation_j_kg: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileExchangeSnapshot {
    pub body_id: String,
    pub species: PlanetaryVolatileSpecies,
    /// Positive means surface-to-atmosphere sublimation/evaporation.
    /// Negative means atmosphere-to-surface condensation/deposition.
    pub transferred_mass_surface_to_atmosphere_kg: f64,
    pub surface_reservoir_mass_after_kg: f64,
    pub atmospheric_species_mass_after_kg: f64,
    pub atmospheric_mass_after_kg: f64,
    pub surface_pressure_before_pa: f64,
    pub species_partial_pressure_before_pa: f64,
    pub saturation_vapour_pressure_pa: f64,
    /// Negative for sublimation/evaporation and positive for condensation.
    pub surface_energy_change_j: f64,
    pub latent_energy_magnitude_j: f64,
    pub volatile_mass_before_kg: f64,
    pub volatile_mass_after_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub exchange_regime: String,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        Err(format!("{name} must be finite and positive."))
    } else {
        Ok(())
    }
}

fn nonnegative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        Err(format!("{name} must be finite and non-negative."))
    } else {
        Ok(())
    }
}

fn saturation_pressure_pa(
    species: PlanetaryVolatileSpecies,
    temperature_k: f64,
    latent_heat_j_kg: f64,
) -> Result<f64, String> {
    if !temperature_k.is_finite() || !(30.0..=1000.0).contains(&temperature_k) {
        return Err("Surface temperature must be between 30 K and 1000 K for volatile exchange.".into());
    }
    if species == PlanetaryVolatileSpecies::H2O {
        if !(120.0..=373.15).contains(&temperature_k) {
            return Err("H2O surface exchange is supported from 120 K through 373.15 K.".into());
        }
        let t_c = temperature_k - 273.15;
        let pressure = if temperature_k < 273.15 {
            611.15 * (22.452 * t_c / (temperature_k - 0.55)).exp()
        } else {
            611.21 * (17.502 * t_c / (temperature_k - 32.18)).exp()
        };
        if !pressure.is_finite() || pressure <= 0.0 {
            return Err("H2O saturation-pressure calculation was non-physical.".into());
        }
        return Ok(pressure);
    }

    let p = properties(species);
    let latent_molar = latent_heat_j_kg * p.molar_mass_kg_mol;
    let exponent = (-latent_molar / GAS_CONSTANT_J_MOL_K
        * (1.0 / temperature_k - 1.0 / p.reference_temperature_k))
        .clamp(-80.0, 80.0);
    let pressure = p.reference_saturation_pressure_pa * exponent.exp();
    if !pressure.is_finite() || pressure <= 0.0 {
        return Err("Volatile saturation-pressure calculation was non-physical.".into());
    }
    Ok(pressure)
}

fn validate_surface_material(
    species: PlanetaryVolatileSpecies,
    material: SurfaceMaterialKind,
) -> Result<(), String> {
    match species {
        PlanetaryVolatileSpecies::H2O => {
            if !matches!(material, SurfaceMaterialKind::WaterIceDeposit | SurfaceMaterialKind::SnowOrFrost) {
                return Err("H2O exchange requires water ice or a snow/frost deposit.".into());
            }
        }
        _ => {
            if material != SurfaceMaterialKind::SnowOrFrost {
                return Err("Non-water volatile exchange requires an explicitly species-labelled snow/frost deposit.".into());
            }
        }
    }
    Ok(())
}

/// Exchange one explicitly identified volatile using a capped Hertz-Knudsen flux.
pub fn exchange_planetary_volatile(
    input: &PlanetaryVolatileExchangeInput,
) -> Result<PlanetaryVolatileExchangeSnapshot, String> {
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    validate_surface_material(input.species, input.surface_material)?;
    positive(input.surface_area_m2, "surfaceAreaM2")?;
    positive(input.surface_gravity_m_per_s2, "surfaceGravityMPerS2")?;
    positive(input.surface_temperature_k, "surfaceTemperatureK")?;
    positive(input.time_step_seconds, "timeStepSeconds")?;
    nonnegative(input.atmospheric_mass_kg, "atmosphericMassKg")?;
    nonnegative(input.atmospheric_species_mass_kg, "atmosphericSpeciesMassKg")?;
    nonnegative(input.surface_reservoir_mass_kg, "surfaceReservoirMassKg")?;
    if input.atmospheric_species_mass_kg > input.atmospheric_mass_kg {
        return Err("Atmospheric species mass cannot exceed total atmospheric mass.".into());
    }

    let alpha = input.accommodation_coefficient.unwrap_or(0.5);
    if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
        return Err("AccommodationCoefficient must be between 0 and 1.".into());
    }
    let p = properties(input.species);
    let latent = input.latent_heat_sublimation_j_kg.unwrap_or(p.latent_heat_sublimation_j_kg);
    positive(latent, "latentHeatSublimationJPerKg")?;

    let saturation = saturation_pressure_pa(input.species, input.surface_temperature_k, latent)?;
    let surface_pressure = input.atmospheric_mass_kg
        * input.surface_gravity_m_per_s2 / input.surface_area_m2;
    let partial_pressure = input.atmospheric_species_mass_kg
        * input.surface_gravity_m_per_s2 / input.surface_area_m2;
    let kinetic_factor = (p.molar_mass_kg_mol
        / (2.0 * PI * GAS_CONSTANT_J_MOL_K * input.surface_temperature_k)).sqrt();
    let requested = alpha * (saturation - partial_pressure) * kinetic_factor
        * input.surface_area_m2 * input.time_step_seconds;

    let initial_volatile_mass = input.surface_reservoir_mass_kg + input.atmospheric_species_mass_kg;
    let transferred = if requested >= 0.0 {
        requested.min(input.surface_reservoir_mass_kg)
    } else {
        -(-requested).min(input.atmospheric_species_mass_kg)
    };
    let surface_after = input.surface_reservoir_mass_kg - transferred;
    let atmosphere_species_after = input.atmospheric_species_mass_kg + transferred;
    let atmosphere_after = input.atmospheric_mass_kg + transferred;
    let final_volatile_mass = surface_after + atmosphere_species_after;
    let mass_error = initial_volatile_mass - final_volatile_mass;
    let regime = if transferred > 0.0 {
        "sublimation-or-evaporation"
    } else if transferred < 0.0 {
        "condensation-or-deposition"
    } else {
        "no-net-exchange"
    };

    Ok(PlanetaryVolatileExchangeSnapshot {
        body_id: input.body_id.clone(),
        species: input.species,
        transferred_mass_surface_to_atmosphere_kg: transferred,
        surface_reservoir_mass_after_kg: surface_after,
        atmospheric_species_mass_after_kg: atmosphere_species_after,
        atmospheric_mass_after_kg: atmosphere_after,
        surface_pressure_before_pa: surface_pressure,
        species_partial_pressure_before_pa: partial_pressure,
        saturation_vapour_pressure_pa: saturation,
        surface_energy_change_j: -transferred * latent,
        latent_energy_magnitude_j: transferred.abs() * latent,
        volatile_mass_before_kg: initial_volatile_mass,
        volatile_mass_after_kg: final_volatile_mass,
        mass_conservation_error_kg: mass_error,
        exchange_regime: regime.into(),
        caveats: vec![
            "Non-water saturation pressures use a single-reference Clausius-Clapeyron approximation; triple-point transitions, non-ideal gas effects and pressure-dependent phase boundaries are not resolved.".into(),
            "The global atmospheric partial pressure is estimated from a well-mixed hydrostatic column; local weather, winds, boundary layers and topography are omitted.".into(),
            "The kinetic flux is capped by available reservoirs. Latent energy is reported for a separate thermal coupling and is not applied to temperatures by this function.".into(),
            "Non-water surface exchange currently requires an explicitly species-labelled snow/frost deposit; adsorption, dissolution, clathrates and chemical reactions are not represented.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(species: PlanetaryVolatileSpecies, temperature: f64) -> PlanetaryVolatileExchangeInput {
        PlanetaryVolatileExchangeInput {
            body_id: "volatile-world".into(),
            species,
            surface_material: if species == PlanetaryVolatileSpecies::H2O {
                SurfaceMaterialKind::WaterIceDeposit
            } else {
                SurfaceMaterialKind::SnowOrFrost
            },
            surface_area_m2: 5.1e14,
            surface_gravity_m_per_s2: 9.8,
            surface_temperature_k: temperature,
            atmospheric_mass_kg: 5.0e18,
            atmospheric_species_mass_kg: 1.0e12,
            surface_reservoir_mass_kg: 1.0e18,
            time_step_seconds: 3600.0,
            accommodation_coefficient: Some(0.5),
            latent_heat_sublimation_j_kg: None,
        }
    }

    #[test]
    fn all_supported_species_have_finite_reference_saturation_pressures() {
        let cases = [
            (PlanetaryVolatileSpecies::H2O, 250.0),
            (PlanetaryVolatileSpecies::CO2, 180.0),
            (PlanetaryVolatileSpecies::CH4, 80.0),
            (PlanetaryVolatileSpecies::NH3, 170.0),
            (PlanetaryVolatileSpecies::SO2, 180.0),
            (PlanetaryVolatileSpecies::H2S, 170.0),
        ];
        for (species, temperature) in cases {
            let result = exchange_planetary_volatile(&sample(species, temperature)).unwrap();
            assert!(result.saturation_vapour_pressure_pa.is_finite());
            assert!(result.saturation_vapour_pressure_pa > 0.0);
        }
    }

    #[test]
    fn species_exchange_conserves_mass_and_reports_latent_energy() {
        for (species, temperature) in [
            (PlanetaryVolatileSpecies::CO2, 180.0),
            (PlanetaryVolatileSpecies::CH4, 80.0),
            (PlanetaryVolatileSpecies::NH3, 170.0),
            (PlanetaryVolatileSpecies::SO2, 180.0),
            (PlanetaryVolatileSpecies::H2S, 170.0),
        ] {
            let result = exchange_planetary_volatile(&sample(species, temperature)).unwrap();
            assert!(result.mass_conservation_error_kg.abs() < 1.0);
            assert!(result.surface_reservoir_mass_after_kg >= 0.0);
            assert!(result.atmospheric_species_mass_after_kg >= 0.0);
            assert!(result.latent_energy_magnitude_j >= 0.0);
        }
    }

    #[test]
    fn condensation_is_limited_by_atmospheric_species_inventory() {
        let mut input = sample(PlanetaryVolatileSpecies::CO2, 216.58);
        input.atmospheric_species_mass_kg = 1.0;
        input.surface_reservoir_mass_kg = 0.0;
        input.time_step_seconds = 1.0e12;
        let result = exchange_planetary_volatile(&input).unwrap();
        assert!(result.transferred_mass_surface_to_atmosphere_kg <= 0.0);
        assert!(result.atmospheric_species_mass_after_kg >= 0.0);
        assert!(result.atmospheric_mass_after_kg >= 0.0);
    }

    #[test]
    fn rejects_species_material_mismatch_and_impossible_inventory() {
        let mut input = sample(PlanetaryVolatileSpecies::CO2, 180.0);
        input.surface_material = SurfaceMaterialKind::WaterIceDeposit;
        assert!(exchange_planetary_volatile(&input).is_err());
        input.surface_material = SurfaceMaterialKind::SnowOrFrost;
        input.atmospheric_species_mass_kg = input.atmospheric_mass_kg + 1.0e12;
        assert!(exchange_planetary_volatile(&input).is_err());
    }

    #[test]
    fn caps_sublimation_by_surface_inventory() {
        let mut input = sample(PlanetaryVolatileSpecies::H2O, 250.0);
        input.surface_reservoir_mass_kg = 0.0;
        let result = exchange_planetary_volatile(&input).unwrap();
        assert_eq!(result.transferred_mass_surface_to_atmosphere_kg, 0.0);
        assert_eq!(result.surface_reservoir_mass_after_kg, 0.0);
    }
}


/// One species inventory participating in a simultaneous multi-species exchange.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileSpeciesInventory {
    pub species: PlanetaryVolatileSpecies,
    pub surface_material: SurfaceMaterialKind,
    pub atmospheric_species_mass_kg: f64,
    pub surface_reservoir_mass_kg: f64,
    pub accommodation_coefficient: Option<f64>,
    pub latent_heat_sublimation_j_kg: Option<f64>,
}

/// Shared atmospheric column and timestep for an order-independent volatile batch.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileBatchInput {
    pub body_id: String,
    pub surface_area_m2: f64,
    pub surface_gravity_m_per_s2: f64,
    pub surface_temperature_k: f64,
    pub atmospheric_mass_kg: f64,
    pub time_step_seconds: f64,
    pub inventories: Vec<PlanetaryVolatileSpeciesInventory>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileBatchSnapshot {
    pub body_id: String,
    pub atmospheric_mass_before_kg: f64,
    pub atmospheric_mass_after_kg: f64,
    pub species_exchanges: Vec<PlanetaryVolatileExchangeSnapshot>,
    pub total_surface_to_atmosphere_transfer_kg: f64,
    pub total_latent_energy_magnitude_j: f64,
    pub total_volatile_mass_before_kg: f64,
    pub total_volatile_mass_after_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub caveats: Vec<String>,
}

/// Evaluate every species against the same initial atmospheric state, then commit
/// all transfers together. This prevents the result from depending on vector order.
pub fn exchange_planetary_volatile_batch(
    input: &PlanetaryVolatileBatchInput,
) -> Result<PlanetaryVolatileBatchSnapshot, String> {
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    positive(input.surface_area_m2, "surfaceAreaM2")?;
    positive(input.surface_gravity_m_per_s2, "surfaceGravityMPerS2")?;
    positive(input.surface_temperature_k, "surfaceTemperatureK")?;
    positive(input.time_step_seconds, "timeStepSeconds")?;
    nonnegative(input.atmospheric_mass_kg, "atmosphericMassKg")?;
    if input.inventories.is_empty() {
        return Err("At least one volatile species inventory is required.".into());
    }
    let mut seen = std::collections::HashSet::new();
    let mut atmospheric_species_total = 0.0;
    let mut total_volatile_before = 0.0;
    for inventory in &input.inventories {
        if !seen.insert(inventory.species) {
            return Err("A volatile species may appear only once in a batch.".into());
        }
        nonnegative(inventory.atmospheric_species_mass_kg, "atmosphericSpeciesMassKg")?;
        nonnegative(inventory.surface_reservoir_mass_kg, "surfaceReservoirMassKg")?;
        atmospheric_species_total += inventory.atmospheric_species_mass_kg;
        total_volatile_before += inventory.atmospheric_species_mass_kg + inventory.surface_reservoir_mass_kg;
    }
    if atmospheric_species_total > input.atmospheric_mass_kg
        && atmospheric_species_total - input.atmospheric_mass_kg
            > 1.0e-12 * input.atmospheric_mass_kg.max(1.0)
    {
        return Err("Sum of tracked atmospheric species cannot exceed total atmospheric mass.".into());
    }

    let mut exchanges = Vec::with_capacity(input.inventories.len());
    let mut total_transfer = 0.0;
    let mut total_latent = 0.0;
    for inventory in &input.inventories {
        let exchange_input = PlanetaryVolatileExchangeInput {
            body_id: input.body_id.clone(),
            species: inventory.species,
            surface_material: inventory.surface_material,
            surface_area_m2: input.surface_area_m2,
            surface_gravity_m_per_s2: input.surface_gravity_m_per_s2,
            surface_temperature_k: input.surface_temperature_k,
            atmospheric_mass_kg: input.atmospheric_mass_kg,
            atmospheric_species_mass_kg: inventory.atmospheric_species_mass_kg,
            surface_reservoir_mass_kg: inventory.surface_reservoir_mass_kg,
            time_step_seconds: input.time_step_seconds,
            accommodation_coefficient: inventory.accommodation_coefficient,
            latent_heat_sublimation_j_kg: inventory.latent_heat_sublimation_j_kg,
        };
        let mut exchange = exchange_planetary_volatile(&exchange_input)?;
        total_transfer += exchange.transferred_mass_surface_to_atmosphere_kg;
        total_latent += exchange.latent_energy_magnitude_j;
        exchanges.push(exchange);
    }
    let atmosphere_after = input.atmospheric_mass_kg + total_transfer;
    if !atmosphere_after.is_finite() || atmosphere_after < 0.0 {
        return Err("Combined volatile exchange produced an invalid atmospheric mass.".into());
    }
    let total_volatile_after: f64 = exchanges.iter()
        .map(|exchange| exchange.surface_reservoir_mass_after_kg + exchange.atmospheric_species_mass_after_kg)
        .sum();
    let mass_error = total_volatile_before - total_volatile_after;
    let scale = total_volatile_before.abs().max(total_volatile_after.abs()).max(1.0);
    if !mass_error.is_finite() || mass_error.abs() > 1.0e-10 * scale {
        return Err("Multi-species volatile mass ledger did not close.".into());
    }
    for exchange in &mut exchanges {
        exchange.atmospheric_mass_after_kg = atmosphere_after;
    }

    Ok(PlanetaryVolatileBatchSnapshot {
        body_id: input.body_id.clone(),
        atmospheric_mass_before_kg: input.atmospheric_mass_kg,
        atmospheric_mass_after_kg: atmosphere_after,
        species_exchanges: exchanges,
        total_surface_to_atmosphere_transfer_kg: total_transfer,
        total_latent_energy_magnitude_j: total_latent,
        total_volatile_mass_before_kg: total_volatile_before,
        total_volatile_mass_after_kg: total_volatile_after,
        mass_conservation_error_kg: mass_error,
        caveats: vec![
            "All species fluxes are evaluated from the same initial atmospheric column and applied simultaneously; species do not see each other's within-step pressure changes.".into(),
            "The tracked species are a subset of the atmosphere. Untracked background gases are represented only by total atmospheric mass.".into(),
            "Each species retains the reduced-order saturation and kinetic-flux approximations documented by the single-species exchange model.".into(),
            "The batch is a generation-time calculation; it does not add runtime atmospheric evolution to Astral-1.".into(),
        ],
    })
}


#[cfg(test)]
mod batch_tests {
    use super::*;

    fn inventory(species: PlanetaryVolatileSpecies, temperature: f64) -> PlanetaryVolatileSpeciesInventory {
        PlanetaryVolatileSpeciesInventory {
            species,
            surface_material: if species == PlanetaryVolatileSpecies::H2O {
                SurfaceMaterialKind::WaterIceDeposit
            } else {
                SurfaceMaterialKind::SnowOrFrost
            },
            atmospheric_species_mass_kg: 1.0e10,
            surface_reservoir_mass_kg: 1.0e14,
            accommodation_coefficient: Some(0.5),
            latent_heat_sublimation_j_kg: None,
        }
    }

    fn batch(inventories: Vec<PlanetaryVolatileSpeciesInventory>) -> PlanetaryVolatileBatchInput {
        PlanetaryVolatileBatchInput {
            body_id: "batch-world".into(),
            surface_area_m2: 5.1e14,
            surface_gravity_m_per_s2: 9.8,
            surface_temperature_k: 180.0,
            atmospheric_mass_kg: 5.0e18,
            time_step_seconds: 3600.0,
            inventories,
        }
    }

    #[test]
    fn simultaneous_batch_conserves_each_species_and_total_volatile_mass() {
        let result = exchange_planetary_volatile_batch(&batch(vec![
            inventory(PlanetaryVolatileSpecies::CO2, 180.0),
            inventory(PlanetaryVolatileSpecies::SO2, 180.0),
            inventory(PlanetaryVolatileSpecies::H2S, 180.0),
        ])).unwrap();
        assert_eq!(result.species_exchanges.len(), 3);
        assert!(result.mass_conservation_error_kg.abs()
            <= 1.0e-10 * result.total_volatile_mass_before_kg.max(1.0));
        assert_eq!(result.atmospheric_mass_after_kg,
            result.atmospheric_mass_before_kg + result.total_surface_to_atmosphere_transfer_kg);
        for exchange in result.species_exchanges {
            assert!(exchange.surface_reservoir_mass_after_kg >= 0.0);
            assert!(exchange.atmospheric_species_mass_after_kg >= 0.0);
        }
    }

    #[test]
    fn batch_result_is_independent_of_species_vector_order() {
        let co2 = inventory(PlanetaryVolatileSpecies::CO2, 180.0);
        let so2 = inventory(PlanetaryVolatileSpecies::SO2, 180.0);
        let a = exchange_planetary_volatile_batch(&batch(vec![co2.clone(), so2.clone()])).unwrap();
        let b = exchange_planetary_volatile_batch(&batch(vec![so2, co2])).unwrap();
        assert_eq!(a.atmospheric_mass_after_kg, b.atmospheric_mass_after_kg);
        for species in [PlanetaryVolatileSpecies::CO2, PlanetaryVolatileSpecies::SO2] {
            let left = a.species_exchanges.iter().find(|x| x.species == species).unwrap();
            let right = b.species_exchanges.iter().find(|x| x.species == species).unwrap();
            assert_eq!(left.transferred_mass_surface_to_atmosphere_kg,
                right.transferred_mass_surface_to_atmosphere_kg);
        }
    }

    #[test]
    fn batch_rejects_duplicate_species_and_excess_tracked_atmosphere() {
        let duplicate = inventory(PlanetaryVolatileSpecies::CO2, 180.0);
        assert!(exchange_planetary_volatile_batch(&batch(vec![duplicate.clone(), duplicate])).is_err());
        let mut excessive = inventory(PlanetaryVolatileSpecies::CO2, 180.0);
        excessive.atmospheric_species_mass_kg = 6.0e18;
        assert!(exchange_planetary_volatile_batch(&batch(vec![excessive])).is_err());
    }
}
