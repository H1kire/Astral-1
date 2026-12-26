//! Integrated, mass-conserving H2O surface reservoir state.
//!
//! The module combines explicit ice, liquid-water and atmospheric-vapour reservoirs.
//! Vapour exchange uses the existing capped Hertz-Knudsen model; freezing/melting is
//! recovered from the conserved surface-water enthalpy. This is a game-scale split
//! step, not a full hydrological or atmospheric circulation model.

use serde::{Deserialize, Serialize};

use crate::planetary_surface_atmosphere_exchange::{
    exchange_surface_water_with_atmosphere, SurfaceAtmosphereWaterExchangeInput,
    SurfaceAtmosphereWaterExchangeSnapshot,
};
use crate::planetary_surface_phase_change::{
    surface_phase_specific_enthalpy_j_kg, surface_phase_state_from_enthalpy,
    SurfacePhaseChangeParameters, SurfacePhaseState,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetarySurfaceWaterCycleInput {
    pub phase_parameters: SurfacePhaseChangeParameters,
    /// Initial state of the combined surface ice + liquid-water reservoir.
    pub initial_surface_phase: SurfacePhaseState,
    pub initial_surface_ice_mass_kg: f64,
    pub initial_surface_liquid_mass_kg: f64,
    pub water_exchange: SurfaceAtmosphereWaterExchangeInput,
    /// Non-latent energy added to the surface-water reservoir during this step.
    /// Sublimation/condensation latent energy is handled by the exchange/thermal adapter
    /// and must not be included here a second time.
    pub non_latent_surface_energy_input_j: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetarySurfaceWaterCycleSnapshot {
    pub body_id: String,
    pub surface_ice_mass_before_kg: f64,
    pub surface_liquid_mass_before_kg: f64,
    pub atmospheric_water_vapour_mass_before_kg: f64,
    pub surface_ice_mass_after_kg: f64,
    pub surface_liquid_mass_after_kg: f64,
    pub atmospheric_water_vapour_mass_after_kg: f64,
    pub total_water_mass_before_kg: f64,
    pub total_water_mass_after_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub surface_phase_after: SurfacePhaseState,
    pub surface_specific_enthalpy_after_j_kg: f64,
    pub water_exchange: SurfaceAtmosphereWaterExchangeSnapshot,
    pub caveats: Vec<String>,
}

fn nonnegative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{name} must be finite and non-negative."));
    }
    Ok(())
}

fn close_enough(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1.0e-9 * a.abs().max(b.abs()).max(1.0)
}

/// Advance the three H2O reservoirs and resolve surface freezing/melting from enthalpy.
///
/// The initial ice/liquid split must agree with the supplied phase fraction. Exchange
/// transfers only H2O mass; the surface phase is then recovered from its remaining
/// enthalpy plus the caller-supplied non-latent energy. The vapour latent term remains
/// the responsibility of the thermal coupling adapter and is deliberately not added here.
pub fn evolve_planetary_surface_water_cycle(
    input: &PlanetarySurfaceWaterCycleInput,
) -> Result<PlanetarySurfaceWaterCycleSnapshot, String> {
    input.phase_parameters.validate()?;
    if input.water_exchange.body_id.trim().is_empty()
        || input.water_exchange.body_id != input.water_exchange.body_id.trim()
    {
        return Err("Water-cycle body ID must be non-empty and trimmed.".into());
    }
    if input.phase_parameters.material != input.water_exchange.surface_material
        || input.phase_parameters.volatile_species != input.water_exchange.volatile_species
    {
        return Err("Surface phase parameters and atmospheric exchange must describe the same material and volatile.".into());
    }
    nonnegative(input.initial_surface_ice_mass_kg, "initialSurfaceIceMassKg")?;
    nonnegative(input.initial_surface_liquid_mass_kg, "initialSurfaceLiquidMassKg")?;
    if !input.non_latent_surface_energy_input_j.is_finite() {
        return Err("Non-latent surface energy input must be finite.".into());
    }

    let surface_mass_before = input.initial_surface_ice_mass_kg
        + input.initial_surface_liquid_mass_kg;
    if !surface_mass_before.is_finite() || surface_mass_before <= 0.0 {
        return Err("The surface water reservoir must contain a finite positive mass.".into());
    }
    if !close_enough(input.water_exchange.surface_water_reservoir_mass_kg, surface_mass_before) {
        return Err("Exchange surface-water reservoir must equal initial ice plus liquid-water mass.".into());
    }
    if !close_enough(
        input.initial_surface_phase.temperature_k,
        input.water_exchange.surface_temperature_k,
    ) {
        return Err("Initial surface phase temperature must match the exchange temperature.".into());
    }
    let expected_liquid_fraction = input.initial_surface_liquid_mass_kg / surface_mass_before;
    if !close_enough(input.initial_surface_phase.liquid_mass_fraction, expected_liquid_fraction) {
        return Err("Initial phase liquid fraction must match the ice/liquid reservoir masses.".into());
    }
    let expected_enthalpy = surface_phase_specific_enthalpy_j_kg(
        &input.phase_parameters,
        input.initial_surface_phase.temperature_k,
        input.initial_surface_phase.liquid_mass_fraction,
    )?;
    if !close_enough(expected_enthalpy, input.initial_surface_phase.specific_enthalpy_j_kg) {
        return Err("Initial phase-state enthalpy is inconsistent with its temperature and liquid fraction.".into());
    }

    let water_before = surface_mass_before + input.water_exchange.atmospheric_water_vapour_mass_kg;
    if !water_before.is_finite() {
        return Err("Total initial water mass overflowed.".into());
    }

    let exchange = exchange_surface_water_with_atmosphere(&input.water_exchange)?;
    let surface_mass_after = exchange.surface_water_reservoir_mass_kg;
    let vapour_after = exchange.atmospheric_water_vapour_mass_kg;
    let water_after = surface_mass_after + vapour_after;

    // Mass leaving/entering the surface carries the current bulk specific enthalpy.
    // The exchange's latent heat is intentionally kept separate and applied once by
    // the thermal coupling layer.
    let surface_enthalpy_after_j = input.initial_surface_phase.specific_enthalpy_j_kg
        * surface_mass_after + input.non_latent_surface_energy_input_j;
    if !surface_enthalpy_after_j.is_finite() {
        return Err("Surface-water enthalpy inventory overflowed.".into());
    }
    if surface_mass_after <= 0.0 {
        if surface_enthalpy_after_j.abs() > 1.0e-9 {
            return Err("A depleted surface-water reservoir cannot retain thermal energy.".into());
        }
        return Err("Surface water was fully depleted; a phase state cannot be returned.".into());
    }
    let specific_enthalpy_after = surface_enthalpy_after_j / surface_mass_after;
    let phase_after = surface_phase_state_from_enthalpy(
        &input.phase_parameters,
        specific_enthalpy_after,
    )?;
    let ice_after = surface_mass_after * (1.0 - phase_after.liquid_mass_fraction);
    let liquid_after = surface_mass_after * phase_after.liquid_mass_fraction;
    let mass_error = water_before - (ice_after + liquid_after + vapour_after);
    let tolerance = 1.0e-9 * water_before.abs().max(1.0);
    if !mass_error.is_finite() || mass_error.abs() > tolerance {
        return Err("Integrated surface-water cycle failed its total H2O mass-closure check.".into());
    }

    Ok(PlanetarySurfaceWaterCycleSnapshot {
        body_id: input.water_exchange.body_id.clone(),
        surface_ice_mass_before_kg: input.initial_surface_ice_mass_kg,
        surface_liquid_mass_before_kg: input.initial_surface_liquid_mass_kg,
        atmospheric_water_vapour_mass_before_kg: input.water_exchange.atmospheric_water_vapour_mass_kg,
        surface_ice_mass_after_kg: ice_after,
        surface_liquid_mass_after_kg: liquid_after,
        atmospheric_water_vapour_mass_after_kg: vapour_after,
        total_water_mass_before_kg: water_before,
        total_water_mass_after_kg: water_after,
        mass_conservation_error_kg: mass_error,
        surface_phase_after: phase_after,
        surface_specific_enthalpy_after_j_kg: specific_enthalpy_after,
        water_exchange: exchange,
        caveats: vec![
            "The model contains one well-mixed surface-water reservoir and one atmospheric H2O-vapour reservoir; runoff, groundwater, lakes/oceans, and spatial transport are not represented.".into(),
            "Freezing and melting follow a single-pressure H2O enthalpy plateau at 273.15 K; salinity, pressure-dependent melting, and other frost species need separate phase models.".into(),
            "Vapour exchange is an explicit beginning-of-step Hertz-Knudsen estimate; the returned latent heat must be applied exactly once by the thermal coupling and is excluded from nonLatentSurfaceEnergyInputJ.".into(),
            "Mass transferred between surface and vapour carries the current bulk surface-water specific enthalpy in this reduced-order inventory; detailed vapour enthalpy and atmospheric thermal evolution are not solved.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_surface_materials::SurfaceMaterialKind;

    fn input() -> PlanetarySurfaceWaterCycleInput {
        let material = SurfaceMaterialKind::WaterIceDeposit;
        let parameters = SurfacePhaseChangeParameters::water_ice("water", material).unwrap();
        let phase = surface_phase_state_from_enthalpy(&parameters, -48_300.0).unwrap();
        PlanetarySurfaceWaterCycleInput {
            phase_parameters: parameters,
            initial_surface_phase: phase,
            initial_surface_ice_mass_kg: 8.0e17,
            initial_surface_liquid_mass_kg: 0.0,
            water_exchange: SurfaceAtmosphereWaterExchangeInput {
                body_id: "ocean-world".into(),
                surface_material: material,
                volatile_species: "H2O".into(),
                surface_area_m2: 5.1e14,
                surface_gravity_m_per_s2: 9.8,
                surface_temperature_k: 250.15,
                atmospheric_mass_kg: 5.0e18,
                atmospheric_water_vapour_mass_kg: 1.0e15,
                surface_water_reservoir_mass_kg: 8.0e17,
                time_step_seconds: 10.0,
                accommodation_coefficient: Some(0.5),
                latent_heat_sublimation_j_kg: None,
            },
            non_latent_surface_energy_input_j: 0.0,
        }
    }

    #[test]
    fn sublimation_transfers_mass_from_ice_to_vapour_without_losing_total_water() {
        let result = evolve_planetary_surface_water_cycle(&input()).unwrap();
        assert!(result.water_exchange.transferred_mass_from_surface_to_atmosphere_kg > 0.0);
        assert!(result.surface_ice_mass_after_kg < result.surface_ice_mass_before_kg);
        assert!(result.atmospheric_water_vapour_mass_after_kg > result.atmospheric_water_vapour_mass_before_kg);
        assert!(result.surface_liquid_mass_after_kg.abs() < 1.0);
        assert!(result.mass_conservation_error_kg.abs() < 1.0e6);
    }

    #[test]
    fn condensation_returns_mass_to_surface_and_closes_the_water_budget() {
        let mut request = input();
        request.water_exchange.surface_temperature_k = 273.15;
        request.initial_surface_phase = surface_phase_state_from_enthalpy(
            &request.phase_parameters, 0.0,
        ).unwrap();
        request.water_exchange.atmospheric_water_vapour_mass_kg = 1.0e17;
        request.water_exchange.time_step_seconds = 3600.0;
        let result = evolve_planetary_surface_water_cycle(&request).unwrap();
        assert!(result.water_exchange.transferred_mass_from_surface_to_atmosphere_kg < 0.0);
        assert!(result.surface_ice_mass_after_kg + result.surface_liquid_mass_after_kg
            > result.surface_ice_mass_before_kg + result.surface_liquid_mass_before_kg);
        assert!(result.mass_conservation_error_kg.abs() < 1.0e6);
    }

    #[test]
    fn positive_energy_melts_and_negative_energy_freezes_water() {
        let mut request = input();
        // Isolate the phase-energy ledger from vapour exchange in this test.
        request.water_exchange.accommodation_coefficient = Some(0.0);
        request.initial_surface_phase = surface_phase_state_from_enthalpy(
            &request.phase_parameters, 0.0,
        ).unwrap();
        request.water_exchange.surface_temperature_k = 273.15;
        request.non_latent_surface_energy_input_j = 0.25
            * request.phase_parameters.latent_heat_fusion_j_kg
            * request.initial_surface_ice_mass_kg;
        let melted = evolve_planetary_surface_water_cycle(&request).unwrap();
        assert!((melted.surface_phase_after.liquid_mass_fraction - 0.25).abs() < 1.0e-9);

        request.initial_surface_ice_mass_kg = 4.0e17;
        request.initial_surface_liquid_mass_kg = 4.0e17;
        request.water_exchange.surface_water_reservoir_mass_kg = 8.0e17;
        request.initial_surface_phase = surface_phase_state_from_enthalpy(
            &request.phase_parameters,
            request.phase_parameters.latent_heat_fusion_j_kg * 0.5,
        ).unwrap();
        request.non_latent_surface_energy_input_j = -0.25
            * request.phase_parameters.latent_heat_fusion_j_kg
            * 8.0e17;
        let frozen = evolve_planetary_surface_water_cycle(&request).unwrap();
        assert!((frozen.surface_phase_after.liquid_mass_fraction - 0.25).abs() < 1.0e-9);
    }

    #[test]
    fn rejects_inconsistent_reservoirs_phase_or_species() {
        let mut request = input();
        request.water_exchange.surface_water_reservoir_mass_kg *= 0.5;
        assert!(evolve_planetary_surface_water_cycle(&request).is_err());

        request = input();
        request.initial_surface_liquid_mass_kg = 1.0e16;
        assert!(evolve_planetary_surface_water_cycle(&request).is_err());

        request = input();
        request.water_exchange.volatile_species = "CO2".into();
        assert!(evolve_planetary_surface_water_cycle(&request).is_err());
    }

    #[test]
    fn rejects_depleted_surface_reservoir_and_invalid_energy() {
        let mut request = input();
        request.water_exchange.atmospheric_water_vapour_mass_kg = 0.0;
        request.water_exchange.surface_temperature_k = 273.15;
        request.initial_surface_phase = surface_phase_state_from_enthalpy(
            &request.phase_parameters, 0.0,
        ).unwrap();
        request.water_exchange.time_step_seconds = 1.0e12;
        assert!(evolve_planetary_surface_water_cycle(&request).is_err());

        request = input();
        request.non_latent_surface_energy_input_j = f64::NAN;
        assert!(evolve_planetary_surface_water_cycle(&request).is_err());
    }
}
