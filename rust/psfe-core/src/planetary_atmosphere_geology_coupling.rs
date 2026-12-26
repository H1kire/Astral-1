//! Coupled atmosphere-to-geology energy exchange for a representative planetary column.
//!
//! The atmosphere solver computes the net radiative flux at the surface. That flux is
//! applied exactly once as the top boundary condition of the surface-crust-mantle
//! thermal column. The radiative solver's isolated surface-temperature estimate is
//! retained as a diagnostic only; it is not applied as a second temperature update.

use crate::planetary_radiative_convective_column::{
    evolve_radiative_convective_column, RadiativeConvectiveColumnInput,
    RadiativeConvectiveColumnSnapshot,
};
use crate::planetary_thermal_coupling::{
    evolve_planetary_thermal_coupling, PlanetaryThermalCouplingInput,
    PlanetaryThermalCouplingSnapshot, ThermalLayerDomain,
};
use serde::{Deserialize, Serialize};

const RELATIVE_TOLERANCE: f64 = 1.0e-6;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryAtmosphereGeologyCouplingInput {
    pub atmosphere: RadiativeConvectiveColumnInput,
    pub geology: PlanetaryThermalCouplingInput,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryAtmosphereGeologyCouplingSnapshot {
    pub body_id: String,
    pub atmosphere: RadiativeConvectiveColumnSnapshot,
    pub geology: PlanetaryThermalCouplingSnapshot,
    pub transferred_surface_radiative_flux_w_m2: f64,
    pub atmosphere_radiative_closure_error_j_m2: f64,
    pub geology_energy_closure_error_j_m2: f64,
    pub combined_energy_closure_error_j_m2: f64,
    pub combined_energy_closure_relative_error: f64,
    pub caveats: Vec<String>,
}

/// Advance atmosphere and solid surface/interior as one energy-coupled split step.
///
/// Atmospheric radiation is evaluated first. Its signed net surface flux is then
/// supplied once to the geological column. The geological surface temperature is
/// therefore advanced together with conductive exchange into crust and mantle.
pub fn evolve_planetary_atmosphere_geology_coupling(
    input: &PlanetaryAtmosphereGeologyCouplingInput,
) -> Result<PlanetaryAtmosphereGeologyCouplingSnapshot, String> {
    let radiative_input = &input.atmosphere.radiative;
    let geology_input = &input.geology;

    if radiative_input.body_id != geology_input.body_id {
        return Err("Atmosphere and geology body IDs must match.".into());
    }
    if (radiative_input.timestep_seconds - geology_input.timestep_seconds).abs()
        > RELATIVE_TOLERANCE * radiative_input.timestep_seconds.abs().max(1.0)
    {
        return Err("Atmosphere and geology timesteps must match.".into());
    }
    let surface = geology_input.layers.first()
        .ok_or_else(|| "A geological surface layer is required.".to_string())?;
    if surface.domain != ThermalLayerDomain::Surface {
        return Err("The first geological layer must represent the surface.".into());
    }
    let surface_capacity = surface.thickness_m
        * surface.density_kg_m3
        * surface.specific_heat_j_kg_k;
    let capacity_scale = surface_capacity.abs()
        .max(radiative_input.surface_heat_capacity_j_m2_k.abs()).max(1.0);
    if !surface_capacity.is_finite()
        || (surface_capacity - radiative_input.surface_heat_capacity_j_m2_k).abs()
            > RELATIVE_TOLERANCE * capacity_scale
    {
        return Err("Atmospheric and geological surface areal heat capacities must match.".into());
    }
    let temperature_scale = surface.temperature_k.abs()
        .max(radiative_input.surface_temperature_k.abs()).max(1.0);
    if (surface.temperature_k - radiative_input.surface_temperature_k).abs()
        > RELATIVE_TOLERANCE * temperature_scale
    {
        return Err("Atmospheric and geological initial surface temperatures must match.".into());
    }

    let atmosphere = evolve_radiative_convective_column(&input.atmosphere)?;
    let transferred_flux = atmosphere.radiative.surface_net_radiative_flux_w_m2;

    let mut geology_input = geology_input.clone();
    geology_input.surface_net_heat_flux_w_m2 = transferred_flux;
    let geology = evolve_planetary_thermal_coupling(&geology_input)?;

    let atmosphere_closure_j_m2 =
        -atmosphere.radiative_energy_closure_error_w_m2 * radiative_input.timestep_seconds;
    let geology_closure_j_m2 = geology.energy_closure_error_j_m2;
    let combined_closure = atmosphere_closure_j_m2 + geology_closure_j_m2;
    let closure_scale = geology.initial_column_energy_j_m2.abs()
        .max(geology.final_column_energy_j_m2.abs())
        .max(geology.total_external_energy_input_j_m2.abs())
        .max(1.0);
    let combined_closure_relative = combined_closure.abs() / closure_scale;

    Ok(PlanetaryAtmosphereGeologyCouplingSnapshot {
        body_id: geology.body_id.clone(),
        atmosphere,
        geology,
        transferred_surface_radiative_flux_w_m2: transferred_flux,
        atmosphere_radiative_closure_error_j_m2: atmosphere_closure_j_m2,
        geology_energy_closure_error_j_m2: geology_closure_j_m2,
        combined_energy_closure_error_j_m2: combined_closure,
        combined_energy_closure_relative_error: combined_closure_relative,
        caveats: vec![
            "One split step is used: atmospheric grey radiation and dry convection, followed by conductive exchange through a representative surface-crust-upper-mantle column.".into(),
            "The surface radiative flux is transferred exactly once. The atmosphere solver's isolated surface-temperature estimate is diagnostic and is not applied as a second surface update.".into(),
            "This is a reduced-order one-dimensional coupling; lateral transport, moist convection, radiative-convective equilibrium iteration, phase changes and temperature-dependent material properties are omitted.".into(),
            "Basal geothermal flux remains an independent geological boundary condition and must not duplicate heat sources already represented elsewhere.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_atmosphere::{AtmosphericConstituent, AtmosphericConstituentFraction};
    use crate::planetary_convection::{ConvectiveAdjustmentInput, ConvectiveLayerInput};
    use crate::planetary_radiative_transfer::{
        AtmosphericRadiativeTransferInput, RadiativeLayerInput,
    };
    use crate::planetary_thermal_coupling::PlanetaryThermalLayerInput;

    fn sample() -> PlanetaryAtmosphereGeologyCouplingInput {
        let surface_capacity = 1.0 * 1000.0 * 1000.0;
        let atmosphere_capacity = 90.0 * 1000.0;
        let composition = vec![AtmosphericConstituentFraction {
            constituent: AtmosphericConstituent::Nitrogen,
            mass_fraction: 1.0,
        }];
        PlanetaryAtmosphereGeologyCouplingInput {
            atmosphere: RadiativeConvectiveColumnInput {
                radiative: AtmosphericRadiativeTransferInput {
                    body_id: "coupled-world".into(),
                    incoming_stellar_flux_w_m2: 500.0,
                    surface_temperature_k: 280.0,
                    surface_heat_capacity_j_m2_k: surface_capacity,
                    surface_bond_albedo: 0.2,
                    timestep_seconds: 1.0,
                    layers: vec![RadiativeLayerInput {
                        id: "lower-atmosphere".into(),
                        temperature_k: 240.0,
                        heat_capacity_j_m2_k: atmosphere_capacity,
                        shortwave_optical_depth: 0.1,
                        longwave_optical_depth: 0.8,
                    }],
                },
                convection: ConvectiveAdjustmentInput {
                    body_id: "coupled-world".into(),
                    layers: vec![ConvectiveLayerInput {
                        id: "lower-atmosphere".into(),
                        top_pressure_pa: 100.0,
                        bottom_pressure_pa: 1000.0,
                        temperature_k: 240.0,
                        gravity_m_s2: 10.0,
                        specific_heat_j_kg_k: 1000.0,
                        composition,
                    }],
                    maximum_passes: Some(8),
                    convergence_tolerance: Some(1.0e-8),
                },
            },
            geology: PlanetaryThermalCouplingInput {
                body_id: "coupled-world".into(),
                timestep_seconds: 1.0,
                surface_net_heat_flux_w_m2: 0.0,
                basal_internal_heat_flux_w_m2: 0.02,
                layers: vec![
                    PlanetaryThermalLayerInput {
                        id: "surface".into(), domain: ThermalLayerDomain::Surface,
                        thickness_m: 1.0, density_kg_m3: 1000.0,
                        specific_heat_j_kg_k: 1000.0, thermal_conductivity_w_mk: 1.0,
                        temperature_k: 280.0,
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
            },
        }
    }

    #[test]
    fn transfers_radiative_surface_flux_once_and_closes_combined_energy() {
        let input = sample();
        let result = evolve_planetary_atmosphere_geology_coupling(&input).unwrap();
        let expected_flux = result.atmosphere.radiative.surface_net_radiative_flux_w_m2;
        assert!((result.transferred_surface_radiative_flux_w_m2 - expected_flux).abs() < 1.0e-12);
        assert!((result.geology.surface_energy_input_j_m2 - expected_flux).abs() < 1.0e-9);
        assert!(result.combined_energy_closure_relative_error < 1.0e-12);
        assert_ne!(
            result.geology.layers[0].temperature_after_k,
            result.atmosphere.radiative.surface_temperature_after_k
        );
    }

    #[test]
    fn rejects_mismatched_surface_capacity() {
        let mut input = sample();
        input.geology.layers[0].specific_heat_j_kg_k *= 2.0;
        assert!(evolve_planetary_atmosphere_geology_coupling(&input).is_err());
    }

    #[test]
    fn rejects_mismatched_body_and_surface_temperature() {
        let mut input = sample();
        input.geology.body_id = "other-world".into();
        assert!(evolve_planetary_atmosphere_geology_coupling(&input).is_err());

        let mut input = sample();
        input.geology.layers[0].temperature_k += 10.0;
        assert!(evolve_planetary_atmosphere_geology_coupling(&input).is_err());
    }
}
