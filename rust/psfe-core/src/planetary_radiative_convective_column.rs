use crate::planetary_convection::{
    adjust_atmospheric_convection, ConvectiveAdjustmentInput, ConvectiveAdjustmentSnapshot,
};
use crate::planetary_radiative_transfer::{
    evolve_atmospheric_radiative_transfer, AtmosphericRadiativeTransferInput,
    AtmosphericRadiativeTransferSnapshot,
};
use serde::{Deserialize, Serialize};

const CAPACITY_RELATIVE_TOLERANCE: f64 = 1.0e-6;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RadiativeConvectiveColumnInput {
    pub radiative: AtmosphericRadiativeTransferInput,
    pub convection: ConvectiveAdjustmentInput,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RadiativeConvectiveColumnSnapshot {
    pub body_id: String,
    pub radiative: AtmosphericRadiativeTransferSnapshot,
    pub convection: ConvectiveAdjustmentSnapshot,
    pub final_layer_temperatures_k: Vec<f64>,
    pub radiative_energy_closure_error_w_m2: f64,
    pub convective_enthalpy_closure_error_j_m2: f64,
    pub convective_enthalpy_closure_error_w_m2: f64,
    pub combined_energy_closure_error_w_m2: f64,
    pub caveats: Vec<String>,
}

/// Advance one atmospheric column by a radiative split-step followed by
/// enthalpy-conserving dry convective adjustment.
pub fn evolve_radiative_convective_column(
    input: &RadiativeConvectiveColumnInput,
) -> Result<RadiativeConvectiveColumnSnapshot, String> {
    let radiative_input = &input.radiative;
    let convection_input = &input.convection;

    if radiative_input.body_id != convection_input.body_id {
        return Err("Radiative and convective column body IDs must match.".into());
    }
    if radiative_input.timestep_seconds <= 0.0 || !radiative_input.timestep_seconds.is_finite() {
        return Err("Radiative timestep must be finite and positive.".into());
    }
    if radiative_input.layers.len() != convection_input.layers.len() {
        return Err("Radiative and convective columns must contain the same number of layers.".into());
    }

    for (index, (radiative_layer, convective_layer)) in radiative_input
        .layers
        .iter()
        .zip(&convection_input.layers)
        .enumerate()
    {
        if radiative_layer.id != convective_layer.id {
            return Err(format!("Radiative and convective layer IDs differ at index {index}."));
        }
        let temperature_scale = radiative_layer.temperature_k.abs().max(1.0);
        if (radiative_layer.temperature_k - convective_layer.temperature_k).abs()
            > 1.0e-9 * temperature_scale
        {
            return Err(format!("Radiative and convective temperatures differ in layer '{}'.", radiative_layer.id));
        }

        let column_mass = (convective_layer.bottom_pressure_pa - convective_layer.top_pressure_pa)
            / convective_layer.gravity_m_s2;
        let expected_capacity = column_mass * convective_layer.specific_heat_j_kg_k;
        let capacity_scale = expected_capacity.abs().max(radiative_layer.heat_capacity_j_m2_k.abs()).max(1.0);
        if (radiative_layer.heat_capacity_j_m2_k - expected_capacity).abs()
            > CAPACITY_RELATIVE_TOLERANCE * capacity_scale
        {
            return Err(format!(
                "Radiative heat capacity in layer '{}' must match pressure-derived column mass times convective specific heat.",
                radiative_layer.id
            ));
        }
    }

    let radiative = evolve_atmospheric_radiative_transfer(radiative_input)?;

    let mut adjusted_input = convection_input.clone();
    for (layer, radiative_snapshot) in adjusted_input.layers.iter_mut().zip(&radiative.layers) {
        layer.temperature_k = radiative_snapshot.temperature_after_k;
    }
    let convection = adjust_atmospheric_convection(&adjusted_input)?;

    let final_layer_temperatures_k = convection.layers
        .iter()
        .map(|layer| layer.temperature_after_k)
        .collect::<Vec<_>>();
    let convective_enthalpy_closure_error_j_m2 = convection.enthalpy_closure_error_j_m2;
    let convective_enthalpy_closure_error_w_m2 =
        convective_enthalpy_closure_error_j_m2 / radiative_input.timestep_seconds;
    let radiative_energy_closure_error_w_m2 = radiative.column_energy_closure_error_w_m2;
    let combined_energy_closure_error_w_m2 =
        radiative_energy_closure_error_w_m2 + convective_enthalpy_closure_error_w_m2;

    Ok(RadiativeConvectiveColumnSnapshot {
        body_id: radiative_input.body_id.clone(),
        radiative,
        convection,
        final_layer_temperatures_k,
        radiative_energy_closure_error_w_m2,
        convective_enthalpy_closure_error_j_m2,
        convective_enthalpy_closure_error_w_m2,
        combined_energy_closure_error_w_m2,
        caveats: vec![
            "One split step is performed: radiative transfer first, followed by dry convective adjustment; this is not an iterated radiative-convective equilibrium solver.".into(),
            "Radiative layer heat capacities are required to match pressure-derived atmospheric column mass multiplied by the convective specific heat.".into(),
            "The surface is advanced by the radiative solver but is not part of the atmospheric convective adjustment.".into(),
            "Moist convection, latent-heat coupling, radiative feedback iteration, cloud microphysics feedback and horizontal transport are not included in this coupled step.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_atmosphere::{AtmosphericConstituent, AtmosphericConstituentFraction};
    use crate::planetary_convection::ConvectiveLayerInput;
    use crate::planetary_radiative_transfer::RadiativeLayerInput;

    fn sample(lower_temperature: f64) -> RadiativeConvectiveColumnInput {
        let gravity = 9.81;
        let cp = 1004.0;
        let layers = vec![
            ("upper", 1.0e4, 1.0e5, 220.0),
            ("lower", 1.0e5, 1.0e6, lower_temperature),
        ];
        let radiative_layers = layers.iter().map(|(id, top, bottom, temperature)| {
            let capacity = (bottom - top) / gravity * cp;
            RadiativeLayerInput {
                id: (*id).into(),
                temperature_k: *temperature,
                heat_capacity_j_m2_k: capacity,
                shortwave_optical_depth: 0.0,
                longwave_optical_depth: 0.0,
            }
        }).collect();
        let convective_layers = layers.iter().map(|(id, top, bottom, temperature)| {
            ConvectiveLayerInput {
                id: (*id).into(),
                top_pressure_pa: *top,
                bottom_pressure_pa: *bottom,
                temperature_k: *temperature,
                gravity_m_s2: gravity,
                specific_heat_j_kg_k: cp,
                composition: vec![AtmosphericConstituentFraction {
                    constituent: AtmosphericConstituent::Nitrogen,
                    mass_fraction: 1.0,
                }],
            }
        }).collect();

        RadiativeConvectiveColumnInput {
            radiative: AtmosphericRadiativeTransferInput {
                body_id: "coupled-world".into(),
                incoming_stellar_flux_w_m2: 1361.0,
                surface_temperature_k: 288.0,
                surface_heat_capacity_j_m2_k: 2.0e7,
                surface_bond_albedo: 0.3,
                timestep_seconds: 3600.0,
                layers: radiative_layers,
            },
            convection: ConvectiveAdjustmentInput {
                body_id: "coupled-world".into(),
                layers: convective_layers,
                maximum_passes: Some(64),
                convergence_tolerance: Some(1.0e-8),
            },
        }
    }

    #[test]
    fn stable_column_remains_stable_when_radiative_opacity_is_zero() {
        let result = evolve_radiative_convective_column(&sample(300.0)).unwrap();
        assert_eq!(result.convection.adjusted_pair_count, 0);
        assert!(result.convection.convectively_stable);
        assert!(result.combined_energy_closure_error_w_m2.abs() < 1.0e-8);
    }

    #[test]
    fn superadiabatic_column_is_adjusted_after_radiative_step() {
        let result = evolve_radiative_convective_column(&sample(500.0)).unwrap();
        assert!(result.convection.adjusted_pair_count > 0);
        assert!(result.convection.convectively_stable);
        assert!((result.final_layer_temperatures_k[1] - 500.0).abs() > 1.0);
    }

    #[test]
    fn reports_radiative_and_convective_energy_closure_separately() {
        let result = evolve_radiative_convective_column(&sample(500.0)).unwrap();
        assert!(result.radiative_energy_closure_error_w_m2.abs() < 1.0e-8);
        assert!(result.convective_enthalpy_closure_error_j_m2.abs() < 1.0e-5);
        assert!(result.combined_energy_closure_error_w_m2.abs() < 1.0e-8);
    }

    #[test]
    fn rejects_mismatched_layer_mapping_and_heat_capacity() {
        let mut input = sample(300.0);
        input.convection.layers[0].id = "wrong-layer".into();
        assert!(evolve_radiative_convective_column(&input).is_err());

        let mut input = sample(300.0);
        input.radiative.layers[0].heat_capacity_j_m2_k *= 1.5;
        assert!(evolve_radiative_convective_column(&input).is_err());
    }
}
