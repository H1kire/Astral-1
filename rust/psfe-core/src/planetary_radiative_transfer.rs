use serde::{Deserialize, Serialize};

const STEFAN_BOLTZMANN: f64 = 5.670_374_419e-8;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RadiativeLayerInput {
    pub id: String,
    pub temperature_k: f64,
    pub heat_capacity_j_m2_k: f64,
    /// Effective shortwave absorption optical depth for the layer.
    pub shortwave_optical_depth: f64,
    /// Effective grey longwave absorption optical depth for the layer.
    pub longwave_optical_depth: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericRadiativeTransferInput {
    pub body_id: String,
    /// Stellar flux incident at the top of the atmosphere, W/m².
    pub incoming_stellar_flux_w_m2: f64,
    pub surface_temperature_k: f64,
    pub surface_heat_capacity_j_m2_k: f64,
    /// Broadband fraction of surface-reaching stellar flux reflected to space.
    pub surface_bond_albedo: f64,
    pub timestep_seconds: f64,
    /// Layers are ordered from top to bottom.
    pub layers: Vec<RadiativeLayerInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RadiativeLayerSnapshot {
    pub id: String,
    pub incoming_shortwave_flux_w_m2: f64,
    pub absorbed_shortwave_flux_w_m2: f64,
    pub incoming_longwave_down_w_m2: f64,
    pub outgoing_longwave_down_w_m2: f64,
    pub incoming_longwave_up_w_m2: f64,
    pub outgoing_longwave_up_w_m2: f64,
    pub net_radiative_flux_w_m2: f64,
    pub temperature_before_k: f64,
    pub temperature_after_k: f64,
    pub radiative_temperature_change_k: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericRadiativeTransferSnapshot {
    pub body_id: String,
    pub layers: Vec<RadiativeLayerSnapshot>,
    pub absorbed_stellar_flux_w_m2: f64,
    pub reflected_stellar_flux_w_m2: f64,
    pub surface_absorbed_stellar_flux_w_m2: f64,
    pub surface_incoming_longwave_flux_w_m2: f64,
    pub surface_outgoing_longwave_flux_w_m2: f64,
    pub surface_net_radiative_flux_w_m2: f64,
    pub surface_temperature_before_k: f64,
    pub surface_temperature_after_k: f64,
    pub outgoing_longwave_flux_to_space_w_m2: f64,
    pub column_energy_closure_error_w_m2: f64,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

fn nonnegative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{name} must be finite and non-negative."));
    }
    Ok(())
}

fn fraction(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(format!("{name} must be between 0 and 1."));
    }
    Ok(())
}

/// Advance one grey, one-dimensional atmospheric column by explicit radiative
/// transfer. Shortwave radiation travels downward; longwave radiation uses a
/// two-stream layer-emission approximation.
pub fn evolve_atmospheric_radiative_transfer(
    input: &AtmosphericRadiativeTransferInput,
) -> Result<AtmosphericRadiativeTransferSnapshot, String> {
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    positive(input.incoming_stellar_flux_w_m2, "incomingStellarFluxWm2")?;
    positive(input.surface_temperature_k, "surfaceTemperatureK")?;
    positive(input.surface_heat_capacity_j_m2_k, "surfaceHeatCapacityJm2K")?;
    positive(input.timestep_seconds, "timestepSeconds")?;
    fraction(input.surface_bond_albedo, "surfaceBondAlbedo")?;
    if input.layers.is_empty() {
        return Err("At least one atmospheric radiative layer is required.".into());
    }

    let mut ids = std::collections::BTreeSet::new();
    for layer in &input.layers {
        if layer.id.trim().is_empty() || !ids.insert(layer.id.clone()) {
            return Err("Radiative layer IDs must be non-empty and unique.".into());
        }
        positive(layer.temperature_k, "layerTemperatureK")?;
        positive(layer.heat_capacity_j_m2_k, "layerHeatCapacityJm2K")?;
        nonnegative(layer.shortwave_optical_depth, "shortwaveOpticalDepth")?;
        nonnegative(layer.longwave_optical_depth, "longwaveOpticalDepth")?;
    }

    let mut shortwave_flux = input.incoming_stellar_flux_w_m2;
    let mut shortwave_in = Vec::with_capacity(input.layers.len());
    let mut shortwave_absorbed = Vec::with_capacity(input.layers.len());
    for layer in &input.layers {
        let transmission = (-layer.shortwave_optical_depth).exp();
        let absorbed = shortwave_flux * (1.0 - transmission);
        shortwave_in.push(shortwave_flux);
        shortwave_absorbed.push(absorbed);
        shortwave_flux *= transmission;
    }
    let surface_absorbed_shortwave = shortwave_flux * (1.0 - input.surface_bond_albedo);
    let reflected_shortwave = shortwave_flux * input.surface_bond_albedo;

    let mut longwave_down_in = vec![0.0; input.layers.len()];
    let mut longwave_down_out = vec![0.0; input.layers.len()];
    let mut down_flux = 0.0;
    for (index, layer) in input.layers.iter().enumerate() {
        let transmission = (-layer.longwave_optical_depth).exp();
        let layer_emission = (1.0 - transmission) * STEFAN_BOLTZMANN * layer.temperature_k.powi(4);
        longwave_down_in[index] = down_flux;
        down_flux = transmission * down_flux + 0.5 * layer_emission;
        longwave_down_out[index] = down_flux;
    }

    let surface_outgoing_longwave =
        STEFAN_BOLTZMANN * input.surface_temperature_k.powi(4);
    let mut up_flux = surface_outgoing_longwave;
    let mut longwave_up_in = vec![0.0; input.layers.len()];
    let mut longwave_up_out = vec![0.0; input.layers.len()];
    for index in (0..input.layers.len()).rev() {
        let layer = &input.layers[index];
        let transmission = (-layer.longwave_optical_depth).exp();
        let layer_emission = (1.0 - transmission) * STEFAN_BOLTZMANN * layer.temperature_k.powi(4);
        longwave_up_in[index] = up_flux;
        up_flux = transmission * up_flux + 0.5 * layer_emission;
        longwave_up_out[index] = up_flux;
    }
    let outgoing_longwave_to_space = up_flux;

    let mut layer_snapshots = Vec::with_capacity(input.layers.len());
    let mut total_atmospheric_net = 0.0;
    for (index, layer) in input.layers.iter().enumerate() {
        let net = shortwave_absorbed[index]
            + longwave_down_in[index]
            + longwave_up_in[index]
            - longwave_down_out[index]
            - longwave_up_out[index];
        let delta_temperature =
            net * input.timestep_seconds / layer.heat_capacity_j_m2_k;
        let after = layer.temperature_k + delta_temperature;
        if !after.is_finite() || after <= 0.0 {
            return Err(format!(
                "Radiative transfer produced a non-physical temperature in layer '{}'.",
                layer.id
            ));
        }
        total_atmospheric_net += net;
        layer_snapshots.push(RadiativeLayerSnapshot {
            id: layer.id.clone(),
            incoming_shortwave_flux_w_m2: shortwave_in[index],
            absorbed_shortwave_flux_w_m2: shortwave_absorbed[index],
            incoming_longwave_down_w_m2: longwave_down_in[index],
            outgoing_longwave_down_w_m2: longwave_down_out[index],
            incoming_longwave_up_w_m2: longwave_up_in[index],
            outgoing_longwave_up_w_m2: longwave_up_out[index],
            net_radiative_flux_w_m2: net,
            temperature_before_k: layer.temperature_k,
            temperature_after_k: after,
            radiative_temperature_change_k: delta_temperature,
        });
    }

    let surface_incoming_longwave = down_flux;
    let surface_net = surface_absorbed_shortwave + surface_incoming_longwave
        - surface_outgoing_longwave;
    let surface_after = input.surface_temperature_k
        + surface_net * input.timestep_seconds / input.surface_heat_capacity_j_m2_k;
    if !surface_after.is_finite() || surface_after <= 0.0 {
        return Err("Radiative transfer produced a non-physical surface temperature.".into());
    }

    let absorbed_stellar = input.incoming_stellar_flux_w_m2 - reflected_shortwave;
    let closure = absorbed_stellar
        - outgoing_longwave_to_space
        - total_atmospheric_net
        - surface_net;

    Ok(AtmosphericRadiativeTransferSnapshot {
        body_id: input.body_id.clone(),
        layers: layer_snapshots,
        absorbed_stellar_flux_w_m2: absorbed_stellar,
        reflected_stellar_flux_w_m2: reflected_shortwave,
        surface_absorbed_stellar_flux_w_m2: surface_absorbed_shortwave,
        surface_incoming_longwave_flux_w_m2: surface_incoming_longwave,
        surface_outgoing_longwave_flux_w_m2: surface_outgoing_longwave,
        surface_net_radiative_flux_w_m2: surface_net,
        surface_temperature_before_k: input.surface_temperature_k,
        surface_temperature_after_k: surface_after,
        outgoing_longwave_flux_to_space_w_m2: outgoing_longwave_to_space,
        column_energy_closure_error_w_m2: closure,
        caveats: vec![
            "Grey broadband optical depths are supplied by the caller; this model does not calculate molecular line-by-line or band-resolved opacity.".into(),
            "Longwave transfer uses a two-stream, layer-emission approximation with equal upward/downward emission; scattering and angular dependence are omitted.".into(),
            "Shortwave absorption is represented by Beer-Lambert attenuation and a surface broadband albedo; atmospheric scattering and wavelength dependence are not resolved.".into(),
            "Temperatures are advanced explicitly from radiative flux divergence. Convection, horizontal transport, latent-heat coupling and radiative-convective equilibrium iteration are separate processes.".into(),
            "Layer heat capacities and effective optical depths must be derived or supplied by the caller; they are not inferred from composition in this module.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> AtmosphericRadiativeTransferInput {
        AtmosphericRadiativeTransferInput {
            body_id: "radiative-world".into(),
            incoming_stellar_flux_w_m2: 1361.0,
            surface_temperature_k: 288.0,
            surface_heat_capacity_j_m2_k: 2.0e7,
            surface_bond_albedo: 0.3,
            timestep_seconds: 3600.0,
            layers: vec![
                RadiativeLayerInput {
                    id: "upper".into(),
                    temperature_k: 220.0,
                    heat_capacity_j_m2_k: 1.0e6,
                    shortwave_optical_depth: 0.05,
                    longwave_optical_depth: 0.15,
                },
                RadiativeLayerInput {
                    id: "lower".into(),
                    temperature_k: 260.0,
                    heat_capacity_j_m2_k: 2.0e6,
                    shortwave_optical_depth: 0.10,
                    longwave_optical_depth: 0.8,
                },
            ],
        }
    }

    #[test]
    fn conserves_column_energy_to_roundoff() {
        let result = evolve_atmospheric_radiative_transfer(&sample()).unwrap();
        assert!(result.column_energy_closure_error_w_m2.abs() < 1.0e-9);
    }

    #[test]
    fn shortwave_flux_decreases_downward() {
        let result = evolve_atmospheric_radiative_transfer(&sample()).unwrap();
        assert!(result.layers[0].incoming_shortwave_flux_w_m2
            > result.layers[1].incoming_shortwave_flux_w_m2);
        assert!(result.surface_absorbed_stellar_flux_w_m2 > 0.0);
    }

    #[test]
    fn longwave_opacity_increases_downward_back_radiation() {
        let mut input = sample();
        let baseline = evolve_atmospheric_radiative_transfer(&input).unwrap();
        for layer in &mut input.layers {
            layer.longwave_optical_depth *= 2.0;
        }
        let opaque = evolve_atmospheric_radiative_transfer(&input).unwrap();
        assert!(opaque.surface_incoming_longwave_flux_w_m2
            > baseline.surface_incoming_longwave_flux_w_m2);
    }

    #[test]
    fn radiative_heating_and_cooling_change_layer_temperatures() {
        let result = evolve_atmospheric_radiative_transfer(&sample()).unwrap();
        assert_ne!(
            result.layers[0].temperature_after_k,
            result.layers[0].temperature_before_k
        );
        assert_ne!(
            result.surface_temperature_after_k,
            result.surface_temperature_before_k
        );
    }

    #[test]
    fn rejects_invalid_optical_depth_and_duplicate_ids() {
        let mut input = sample();
        input.layers[0].shortwave_optical_depth = -0.1;
        assert!(evolve_atmospheric_radiative_transfer(&input).is_err());
        let mut input = sample();
        input.layers[1].id = input.layers[0].id.clone();
        assert!(evolve_atmospheric_radiative_transfer(&input).is_err());
    }
}
