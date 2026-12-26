//! Conservative exchange of explicitly identified H2O between a surface reservoir and atmosphere.
//! The reduced-order Hertz-Knudsen flux is capped by available reservoirs; this is not a
//! full boundary-layer, wind, frost-transport, or coupled radiative-equilibrium solver.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;
use crate::planetary_surface_materials::SurfaceMaterialKind;

const R: f64 = 8.314_462_618;
const MOLAR_MASS_WATER_KG_PER_MOL: f64 = 18.015_28e-3;
const DEFAULT_LATENT_HEAT_SUBLIMATION_J_KG: f64 = 2.834e6;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceAtmosphereWaterExchangeInput {
    pub body_id: String,
    pub surface_material: SurfaceMaterialKind,
    /// Chemical identity is explicit; no material name is used to infer another species.
    pub volatile_species: String,
    pub surface_area_m2: f64,
    pub surface_gravity_m_per_s2: f64,
    pub surface_temperature_k: f64,
    pub atmospheric_mass_kg: f64,
    pub atmospheric_water_vapour_mass_kg: f64,
    pub surface_water_reservoir_mass_kg: f64,
    pub time_step_seconds: f64,
    pub accommodation_coefficient: Option<f64>,
    pub latent_heat_sublimation_j_kg: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceAtmosphereWaterExchangeSnapshot {
    pub body_id: String,
    /// Positive means sublimation/evaporation; negative means condensation/deposition.
    pub transferred_mass_from_surface_to_atmosphere_kg: f64,
    pub surface_water_reservoir_mass_kg: f64,
    pub atmospheric_water_vapour_mass_kg: f64,
    pub atmospheric_mass_after_exchange_kg: f64,
    pub surface_pressure_before_pa: f64,
    pub water_vapour_partial_pressure_before_pa: f64,
    pub saturation_vapour_pressure_pa: f64,
    pub net_surface_energy_change_j: f64,
    pub latent_energy_exchange_j: f64,
    pub mass_conservation_error_kg: f64,
    pub exchange_regime: String,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 { Err(format!("{name} must be finite and positive.")) } else { Ok(()) }
}
fn nonnegative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 { Err(format!("{name} must be finite and non-negative.")) } else { Ok(()) }
}

/// Approximate saturation pressure over ice or liquid water, Pa.
pub fn water_saturation_vapour_pressure_pa(temperature_k: f64) -> Result<f64, String> {
    if !temperature_k.is_finite() || !(120.0..=373.15).contains(&temperature_k) {
        return Err("Water saturation-pressure temperature must be between 120 K and 373.15 K.".into());
    }
    let t = temperature_k - 273.15;
    let pressure = if temperature_k < 273.15 {
        611.15 * (22.452 * t / (temperature_k - 0.55)).exp()
    } else {
        611.21 * (17.502 * t / (temperature_k - 32.18)).exp()
    };
    if !pressure.is_finite() || pressure <= 0.0 {
        return Err("Water saturation-pressure calculation produced a non-physical value.".into());
    }
    Ok(pressure)
}

/// Exchange H2O using a capped Hertz-Knudsen net mass flux.
/// Positive flux consumes the surface reservoir; negative flux removes atmospheric vapour.
pub fn exchange_surface_water_with_atmosphere(
    input: &SurfaceAtmosphereWaterExchangeInput,
) -> Result<SurfaceAtmosphereWaterExchangeSnapshot, String> {
    if input.body_id.trim().is_empty() { return Err("bodyId must not be empty.".into()); }
    if input.volatile_species != "H2O" {
        return Err("This surface-atmosphere exchange model currently supports explicitly identified H2O only.".into());
    }
    if !matches!(input.surface_material, SurfaceMaterialKind::WaterIceDeposit | SurfaceMaterialKind::SnowOrFrost) {
        return Err("H2O exchange requires an explicitly water-ice or snow/frost surface material.".into());
    }
    positive(input.surface_area_m2, "surfaceAreaM2")?;
    positive(input.surface_gravity_m_per_s2, "surfaceGravityMPerS2")?;
    positive(input.surface_temperature_k, "surfaceTemperatureK")?;
    positive(input.time_step_seconds, "timeStepSeconds")?;
    nonnegative(input.atmospheric_mass_kg, "atmosphericMassKg")?;
    nonnegative(input.atmospheric_water_vapour_mass_kg, "atmosphericWaterVapourMassKg")?;
    nonnegative(input.surface_water_reservoir_mass_kg, "surfaceWaterReservoirMassKg")?;
    if input.atmospheric_water_vapour_mass_kg > input.atmospheric_mass_kg + 1e-9 {
        return Err("Atmospheric water vapour mass cannot exceed total atmospheric mass.".into());
    }
    let alpha = input.accommodation_coefficient.unwrap_or(0.5);
    if !alpha.is_finite() || !(0.0..=1.0).contains(&alpha) {
        return Err("AccommodationCoefficient must be between 0 and 1.".into());
    }
    let latent = input.latent_heat_sublimation_j_kg.unwrap_or(DEFAULT_LATENT_HEAT_SUBLIMATION_J_KG);
    positive(latent, "latentHeatSublimationJPerKg")?;

    let saturation = water_saturation_vapour_pressure_pa(input.surface_temperature_k)?;
    let surface_pressure = input.atmospheric_mass_kg * input.surface_gravity_m_per_s2 / input.surface_area_m2;
    let vapour_partial_pressure = input.atmospheric_water_vapour_mass_kg
        * input.surface_gravity_m_per_s2 / input.surface_area_m2;
    let thermal_speed_factor = (MOLAR_MASS_WATER_KG_PER_MOL
        / (2.0 * PI * R * input.surface_temperature_k)).sqrt();
    let mass_flux_kg_m2_s = alpha * (saturation - vapour_partial_pressure) * thermal_speed_factor;
    let requested_mass = mass_flux_kg_m2_s * input.surface_area_m2 * input.time_step_seconds;
    let initial_water_total = input.surface_water_reservoir_mass_kg + input.atmospheric_water_vapour_mass_kg;
    let transferred = if requested_mass >= 0.0 {
        requested_mass.min(input.surface_water_reservoir_mass_kg)
    } else {
        -(-requested_mass).min(input.atmospheric_water_vapour_mass_kg)
    };
    let surface_after = input.surface_water_reservoir_mass_kg - transferred;
    let vapour_after = input.atmospheric_water_vapour_mass_kg + transferred;
    let latent_energy = transferred.abs() * latent;
    // Sublimation consumes surface energy; condensation releases it.
    let surface_energy_change = -transferred * latent;
    let error = initial_water_total - (surface_after + vapour_after);
    let regime = if transferred > 0.0 { "sublimation" }
        else if transferred < 0.0 { "condensation" } else { "no-net-exchange" };

    Ok(SurfaceAtmosphereWaterExchangeSnapshot {
        body_id: input.body_id.clone(),
        transferred_mass_from_surface_to_atmosphere_kg: transferred,
        surface_water_reservoir_mass_kg: surface_after,
        atmospheric_water_vapour_mass_kg: vapour_after,
        atmospheric_mass_after_exchange_kg: input.atmospheric_mass_kg + transferred,
        surface_pressure_before_pa: surface_pressure,
        water_vapour_partial_pressure_before_pa: vapour_partial_pressure,
        saturation_vapour_pressure_pa: saturation,
        net_surface_energy_change_j: surface_energy_change,
        latent_energy_exchange_j: latent_energy,
        mass_conservation_error_kg: error,
        exchange_regime: regime.into(),
        caveats: vec![
            "Hertz-Knudsen exchange is a game-scale kinetic boundary flux; near-surface turbulence, winds, roughness, and boundary-layer resistance are omitted.".into(),
            "Atmospheric water partial pressure is estimated from the global vapour mass under a well-mixed hydrostatic column.".into(),
            "The model exchanges mass and reports latent energy but does not itself update surface temperature, atmospheric temperature, clouds, or radiative balance.".into(),
            "Only explicitly identified H2O on water-ice or snow/frost deposits is supported; CO2 frost and other volatiles require separate phase properties.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> SurfaceAtmosphereWaterExchangeInput {
        SurfaceAtmosphereWaterExchangeInput {
            body_id: "ice-world".into(),
            surface_material: SurfaceMaterialKind::WaterIceDeposit,
            volatile_species: "H2O".into(),
            surface_area_m2: 5.1e14,
            surface_gravity_m_per_s2: 9.8,
            surface_temperature_k: 250.0,
            atmospheric_mass_kg: 5.0e18,
            atmospheric_water_vapour_mass_kg: 1.0e15,
            surface_water_reservoir_mass_kg: 1.0e18,
            time_step_seconds: 3600.0,
            accommodation_coefficient: Some(0.5),
            latent_heat_sublimation_j_kg: None,
        }
    }

    #[test]
    fn warm_undersaturated_surface_sublimates_and_closes_mass() {
        let result = exchange_surface_water_with_atmosphere(&sample()).unwrap();
        assert!(result.transferred_mass_from_surface_to_atmosphere_kg > 0.0);
        assert_eq!(result.exchange_regime, "sublimation");
        assert!(result.net_surface_energy_change_j < 0.0);
        assert!(result.mass_conservation_error_kg.abs() < 1.0);
    }

    #[test]
    fn supersaturated_atmosphere_deposits_water_on_surface() {
        let mut input = sample();
        input.surface_temperature_k = 273.15;
        input.atmospheric_water_vapour_mass_kg = 4.0e18;
        let result = exchange_surface_water_with_atmosphere(&input).unwrap();
        assert!(result.transferred_mass_from_surface_to_atmosphere_kg < 0.0);
        assert_eq!(result.exchange_regime, "condensation");
        assert!(result.net_surface_energy_change_j > 0.0);
    }

    #[test]
    fn transfer_is_limited_by_available_surface_or_atmospheric_water() {
        let mut input = sample();
        input.surface_water_reservoir_mass_kg = 1.0;
        input.time_step_seconds = 1.0e12;
        let result = exchange_surface_water_with_atmosphere(&input).unwrap();
        assert!(result.transferred_mass_from_surface_to_atmosphere_kg <= 1.0);
        assert!(result.surface_water_reservoir_mass_kg >= 0.0);
    }

    #[test]
    fn rejects_ambiguous_materials_and_non_water_species() {
        let mut input = sample();
        input.volatile_species = "CO2".into();
        assert!(exchange_surface_water_with_atmosphere(&input).is_err());
        input.volatile_species = "H2O".into();
        input.surface_material = SurfaceMaterialKind::EvaporiteDeposit;
        assert!(exchange_surface_water_with_atmosphere(&input).is_err());
    }

    #[test]
    fn rejects_vapour_inventory_larger_than_atmosphere() {
        let mut input = sample();
        input.atmospheric_water_vapour_mass_kg = input.atmospheric_mass_kg * 1.01;
        assert!(exchange_surface_water_with_atmosphere(&input).is_err());
    }
}
