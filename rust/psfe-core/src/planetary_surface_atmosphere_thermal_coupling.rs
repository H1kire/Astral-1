//! Couple conservative H2O surface-atmosphere exchange to the planetary thermal column.
//!
//! The exchange latent-energy term is applied once as an additional surface energy flux.
//! This is an explicit split step: exchange is evaluated at the beginning-of-step surface
//! temperature, then the thermal column advances using that energy contribution.

use serde::{Deserialize, Serialize};

use crate::planetary_surface_atmosphere_exchange::{
    exchange_surface_water_with_atmosphere, SurfaceAtmosphereWaterExchangeInput,
    SurfaceAtmosphereWaterExchangeSnapshot,
};
use crate::planetary_thermal_coupling::ThermalLayerDomain;
use crate::planetary_thermal_properties::{
    evolve_planetary_thermal_coupling_with_surface_phase_change,
    PlanetaryThermalPhaseStepInput, TemperatureDependentThermalStep,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceAtmosphereWaterThermalCouplingInput {
    pub thermal_step: PlanetaryThermalPhaseStepInput,
    pub water_exchange: SurfaceAtmosphereWaterExchangeInput,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceAtmosphereWaterThermalCouplingSnapshot {
    pub water_exchange: SurfaceAtmosphereWaterExchangeSnapshot,
    pub thermal_step: TemperatureDependentThermalStep,
    /// Latent exchange contribution applied to the surface boundary, W/m².
    pub latent_surface_heat_flux_w_m2: f64,
    /// Updated total atmospheric mass after the exchanged H2O has moved.
    pub atmospheric_mass_after_exchange_kg: f64,
    pub caveats: Vec<String>,
}

/// Exchange H2O and apply its latent energy to the same conservative thermal step.
pub fn evolve_surface_atmosphere_water_thermal_coupling(
    input: &SurfaceAtmosphereWaterThermalCouplingInput,
) -> Result<SurfaceAtmosphereWaterThermalCouplingSnapshot, String> {
    let thermal = &input.thermal_step.thermal_input;
    let exchange = &input.water_exchange;
    if thermal.body_id != exchange.body_id {
        return Err("Thermal and surface-atmosphere exchange body IDs must match.".into());
    }
    if (thermal.timestep_seconds - exchange.time_step_seconds).abs()
        > 1.0e-10 * thermal.timestep_seconds.abs().max(exchange.time_step_seconds.abs()).max(1.0)
    {
        return Err("Thermal and surface-atmosphere exchange timesteps must match.".into());
    }
    let surface = thermal.layers.first()
        .ok_or_else(|| "Thermal column must contain a surface layer.".to_string())?;
    if surface.domain != ThermalLayerDomain::Surface {
        return Err("The first thermal layer must represent the surface.".into());
    }
    if (surface.temperature_k - exchange.surface_temperature_k).abs()
        > 1.0e-8 * surface.temperature_k.abs().max(exchange.surface_temperature_k.abs()).max(1.0)
    {
        return Err("Water exchange temperature must match the initial thermal surface temperature.".into());
    }
    let surface_model = input.thermal_step.surface_layers.iter()
        .find(|model| model.layer_id == surface.id)
        .ok_or_else(|| "Water exchange requires an explicit thermal surface material model.".to_string())?;
    if surface_model.material != exchange.surface_material {
        return Err("Water exchange material must match the thermal surface material.".into());
    }
    if !exchange.surface_area_m2.is_finite() || exchange.surface_area_m2 <= 0.0 {
        return Err("Surface area must be finite and positive.".into());
    }

    let water_result = exchange_surface_water_with_atmosphere(exchange)?;
    let latent_flux = water_result.net_surface_energy_change_j
        / exchange.surface_area_m2 / thermal.timestep_seconds;
    if !latent_flux.is_finite() {
        return Err("Latent surface heat flux is non-physical.".into());
    }

    let mut thermal_input = thermal.clone();
    thermal_input.surface_net_heat_flux_w_m2 += latent_flux;
    let thermal_result = evolve_planetary_thermal_coupling_with_surface_phase_change(
        &thermal_input,
        &input.thermal_step.rock_layers,
        &input.thermal_step.surface_layers,
        &input.thermal_step.phase_layers,
    )?;

    Ok(SurfaceAtmosphereWaterThermalCouplingSnapshot {
        atmospheric_mass_after_exchange_kg: water_result.atmospheric_mass_after_exchange_kg,
        water_exchange: water_result,
        thermal_step: thermal_result,
        latent_surface_heat_flux_w_m2: latent_flux,
        caveats: vec![
            "H2O exchange is evaluated at the beginning-of-step surface temperature; this is an explicit split step, not an iterated exchange/temperature equilibrium.".into(),
            "Latent sublimation or deposition energy is applied to the solid-column surface boundary exactly once; atmospheric temperature and enthalpy are not advanced by this adapter.".into(),
            "Only explicitly identified H2O over water-ice or snow/frost deposits is supported; other volatile phase curves require dedicated material models.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_surface_phase_change::SurfacePhaseChangeParameters;
    use crate::planetary_surface_materials::SurfaceMaterialKind;
    use crate::planetary_thermal_coupling::{PlanetaryThermalCouplingInput, PlanetaryThermalLayerInput};
    use crate::planetary_thermal_properties::{
        TemperatureDependentRockLayer, TemperatureDependentSurfaceLayer,
        TemperatureDependentSurfacePhaseLayer,
    };
    use crate::planetary_materials::RockType;

    fn request() -> SurfaceAtmosphereWaterThermalCouplingInput {
        let surface = SurfaceMaterialKind::WaterIceDeposit;
        let phase = SurfacePhaseChangeParameters::water_ice("ice", surface).unwrap();
        SurfaceAtmosphereWaterThermalCouplingInput {
            thermal_step: PlanetaryThermalPhaseStepInput {
                thermal_input: PlanetaryThermalCouplingInput {
                    body_id: "ice-world".into(),
                    timestep_seconds: 1.0,
                    surface_net_heat_flux_w_m2: 0.0,
                    basal_internal_heat_flux_w_m2: 0.0,
                    layers: vec![
                        PlanetaryThermalLayerInput {
                            id: "ice".into(), domain: ThermalLayerDomain::Surface,
                            thickness_m: 0.1, density_kg_m3: 917.0,
                            specific_heat_j_kg_k: 2000.0, thermal_conductivity_w_mk: 2.2,
                            temperature_k: 250.0,
                        },
                        PlanetaryThermalLayerInput {
                            id: "crust".into(), domain: ThermalLayerDomain::Crust,
                            thickness_m: 10.0, density_kg_m3: 3000.0,
                            specific_heat_j_kg_k: 800.0, thermal_conductivity_w_mk: 2.0,
                            temperature_k: 260.0,
                        },
                        PlanetaryThermalLayerInput {
                            id: "mantle".into(), domain: ThermalLayerDomain::UpperMantle,
                            thickness_m: 100.0, density_kg_m3: 3300.0,
                            specific_heat_j_kg_k: 1000.0, thermal_conductivity_w_mk: 4.0,
                            temperature_k: 500.0,
                        },
                    ],
                },
                rock_layers: vec![TemperatureDependentRockLayer {
                    layer_id: "crust".into(), rock: RockType::Basalt, porosity: 0.05,
                }],
                surface_layers: vec![TemperatureDependentSurfaceLayer {
                    layer_id: "ice".into(), material: surface,
                    bulk_density_kg_m3: 917.0, porosity: 0.05,
                }],
                phase_layers: vec![TemperatureDependentSurfacePhaseLayer {
                    parameters: phase, liquid_mass_fraction: 0.0,
                }],
            },
            water_exchange: SurfaceAtmosphereWaterExchangeInput {
                body_id: "ice-world".into(), surface_material: surface,
                volatile_species: "H2O".into(), surface_area_m2: 5.1e14,
                surface_gravity_m_per_s2: 9.8, surface_temperature_k: 250.0,
                atmospheric_mass_kg: 5.0e18,
                atmospheric_water_vapour_mass_kg: 1.0e15,
                surface_water_reservoir_mass_kg: 1.0e18,
                time_step_seconds: 1.0,
                accommodation_coefficient: Some(0.5),
                latent_heat_sublimation_j_kg: None,
            },
        }
    }

    #[test]
    fn sublimation_cools_surface_and_energy_closure_is_preserved() {
        let result = evolve_surface_atmosphere_water_thermal_coupling(&request()).unwrap();
        assert!(result.water_exchange.transferred_mass_from_surface_to_atmosphere_kg > 0.0);
        assert!(result.latent_surface_heat_flux_w_m2 < 0.0);
        assert!(result.thermal_step.next_input.layers[0].temperature_k < 250.0);
        assert!((result.thermal_step.coupling.energy_closure_error_j_m2).abs() < 1.0e-5);
        assert!(result.atmospheric_mass_after_exchange_kg > 5.0e18);
    }

    #[test]
    fn condensation_releases_heat_to_surface() {
        let mut input = request();
        input.water_exchange.surface_temperature_k = 273.15;
        input.thermal_step.thermal_input.layers[0].temperature_k = 273.15;
        input.water_exchange.atmospheric_water_vapour_mass_kg = 1.0e17;\n        input.water_exchange.time_step_seconds = 3600.0;\n        input.thermal_step.thermal_input.timestep_seconds = 3600.0;
        let result = evolve_surface_atmosphere_water_thermal_coupling(&input).unwrap();
        assert!(result.water_exchange.transferred_mass_from_surface_to_atmosphere_kg < 0.0);
        assert!(result.latent_surface_heat_flux_w_m2 > 0.0);
        assert!(result.thermal_step.next_input.layers[0].temperature_k > 273.15);\n        assert_eq!(result.thermal_step.next_surface_phase_layers[0].liquid_mass_fraction, 1.0);
    }

    #[test]
    fn mismatched_body_timestep_or_surface_state_is_rejected() {
        let mut input = request();
        input.water_exchange.body_id = "other-world".into();
        assert!(evolve_surface_atmosphere_water_thermal_coupling(&input).is_err());
        input = request();
        input.water_exchange.time_step_seconds *= 2.0;
        assert!(evolve_surface_atmosphere_water_thermal_coupling(&input).is_err());
        input = request();
        input.water_exchange.surface_temperature_k = 240.0;
        assert!(evolve_surface_atmosphere_water_thermal_coupling(&input).is_err());
    }

    #[test]
    fn non_ice_surface_cannot_use_water_ice_exchange_adapter() {
        let mut input = request();
        input.water_exchange.surface_material = SurfaceMaterialKind::Regolith;
        assert!(evolve_surface_atmosphere_water_thermal_coupling(&input).is_err());
    }
}
