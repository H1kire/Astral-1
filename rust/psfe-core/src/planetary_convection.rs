use crate::planetary_atmosphere::AtmosphericConstituentFraction;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

const R_UNIVERSAL: f64 = 8.31446261815324;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConvectiveLayerInput {
    pub id: String,
    pub top_pressure_pa: f64,
    pub bottom_pressure_pa: f64,
    pub temperature_k: f64,
    pub gravity_m_s2: f64,
    pub specific_heat_j_kg_k: f64,
    pub composition: Vec<AtmosphericConstituentFraction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConvectiveAdjustmentInput {
    pub body_id: String,
    /// Layers ordered from top to bottom.
    pub layers: Vec<ConvectiveLayerInput>,
    pub maximum_passes: Option<usize>,
    pub convergence_tolerance: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConvectiveLayerSnapshot {
    pub id: String,
    pub pressure_center_pa: f64,
    pub temperature_before_k: f64,
    pub temperature_after_k: f64,
    pub temperature_change_k: f64,
    pub mean_molecular_mass_kg_per_mol: f64,
    pub dry_adiabatic_exponent: f64,
    pub column_mass_kg_m2: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConvectiveAdjustmentSnapshot {
    pub body_id: String,
    pub layers: Vec<ConvectiveLayerSnapshot>,
    pub passes_performed: usize,
    pub adjusted_pair_count: usize,
    pub initial_column_enthalpy_j_m2: f64,
    pub final_column_enthalpy_j_m2: f64,
    pub enthalpy_closure_error_j_m2: f64,
    pub maximum_remaining_superadiabatic_excess_k: f64,
    pub convectively_stable: bool,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

fn mixture_molar_mass(composition: &[AtmosphericConstituentFraction]) -> Result<f64, String> {
    if composition.is_empty() {
        return Err("Each convective layer requires a non-empty gas composition.".into());
    }
    let mut seen = BTreeSet::new();
    let mut sum = 0.0;
    let mut reciprocal_mass = 0.0;
    for item in composition {
        if !seen.insert(item.constituent) {
            return Err("Convective layer contains duplicate atmospheric constituents.".into());
        }
        if !item.mass_fraction.is_finite() || item.mass_fraction < 0.0 || item.mass_fraction > 1.0 {
            return Err("Atmospheric mass fractions must be finite and between 0 and 1.".into());
        }
        sum += item.mass_fraction;
        reciprocal_mass += item.mass_fraction / item.constituent.molar_mass_kg_per_mol();
    }
    if (sum - 1.0).abs() > 1.0e-6 || reciprocal_mass <= 0.0 {
        return Err("Atmospheric mass fractions must sum to one and contain gas mass.".into());
    }
    Ok(1.0 / reciprocal_mass)
}

/// Apply dry convective adjustment to a pressure-coordinate column.
///
/// Adjacent superadiabatic pairs are relaxed to a neutral dry adiabat. The
/// neutral profile is scaled so that the pair's column enthalpy is conserved.
pub fn adjust_atmospheric_convection(
    input: &ConvectiveAdjustmentInput,
) -> Result<ConvectiveAdjustmentSnapshot, String> {
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    if input.layers.is_empty() {
        return Err("At least one convective layer is required.".into());
    }
    let maximum_passes = input.maximum_passes.unwrap_or(64);
    if !(1..=1024).contains(&maximum_passes) {
        return Err("maximumPasses must be between 1 and 1024.".into());
    }
    let tolerance = input.convergence_tolerance.unwrap_or(1.0e-8);
    if !tolerance.is_finite() || tolerance < 0.0 || tolerance > 1.0 {
        return Err("convergenceTolerance must be finite and between 0 and 1.".into());
    }

    let mut ids = BTreeSet::new();
    let mut temperatures = Vec::with_capacity(input.layers.len());
    let mut centers = Vec::with_capacity(input.layers.len());
    let mut masses = Vec::with_capacity(input.layers.len());
    let mut heat_capacities = Vec::with_capacity(input.layers.len());
    let mut gas_constants = Vec::with_capacity(input.layers.len());
    let mut exponents = Vec::with_capacity(input.layers.len());
    let mut molecular_masses = Vec::with_capacity(input.layers.len());
    let mut previous_bottom: Option<f64> = None;

    for layer in &input.layers {
        if layer.id.trim().is_empty() || !ids.insert(layer.id.clone()) {
            return Err("Convective layer IDs must be non-empty and unique.".into());
        }
        positive(layer.top_pressure_pa, "topPressurePa")?;
        positive(layer.bottom_pressure_pa, "bottomPressurePa")?;
        positive(layer.temperature_k, "temperatureK")?;
        positive(layer.gravity_m_s2, "gravityMS2")?;
        positive(layer.specific_heat_j_kg_k, "specificHeatJKgK")?;
        if layer.bottom_pressure_pa <= layer.top_pressure_pa {
            return Err("Each convective layer bottom pressure must exceed its top pressure.".into());
        }
        if let Some(previous) = previous_bottom {
            if (layer.top_pressure_pa - previous).abs() > 1.0e-5 * previous.max(1.0) {
                return Err("Convective layers must be contiguous and ordered from top to bottom.".into());
            }
        }
        previous_bottom = Some(layer.bottom_pressure_pa);
        let mu = mixture_molar_mass(&layer.composition)?;
        let r_specific = R_UNIVERSAL / mu;
        let exponent = r_specific / layer.specific_heat_j_kg_k;
        if !exponent.is_finite() || exponent <= 0.0 || exponent > 0.5 {
            return Err("Dry adiabatic exponent is outside the supported physical range (0, 0.5].".into());
        }
        temperatures.push(layer.temperature_k);
        centers.push((layer.top_pressure_pa * layer.bottom_pressure_pa).sqrt());
        masses.push((layer.bottom_pressure_pa - layer.top_pressure_pa) / layer.gravity_m_s2);
        heat_capacities.push(layer.specific_heat_j_kg_k);
        gas_constants.push(r_specific);
        exponents.push(exponent);
        molecular_masses.push(mu);
    }

    let initial_enthalpy: f64 = (0..temperatures.len())
        .map(|i| masses[i] * heat_capacities[i] * temperatures[i])
        .sum();
    let mut adjusted_pairs = 0usize;
    let mut passes_performed = 0usize;

    for pass in 0..maximum_passes {
        let mut changed = false;
        for i in 0..temperatures.len().saturating_sub(1) {
            let j = i + 1;
            let pair_exponent = (masses[i] * gas_constants[i] + masses[j] * gas_constants[j])
                / (masses[i] * heat_capacities[i] + masses[j] * heat_capacities[j]);
            let pressure_ratio = centers[j] / centers[i];
            let neutral_lower = temperatures[i] * pressure_ratio.powf(pair_exponent);
            if temperatures[j] > neutral_lower * (1.0 + tolerance) {
                let reference_pressure = (centers[i] * centers[j]).sqrt();
                let initial_pair_enthalpy = masses[i] * heat_capacities[i] * temperatures[i]
                    + masses[j] * heat_capacities[j] * temperatures[j];
                let shape_i = (centers[i] / reference_pressure).powf(pair_exponent);
                let shape_j = (centers[j] / reference_pressure).powf(pair_exponent);
                let denominator = masses[i] * heat_capacities[i] * shape_i
                    + masses[j] * heat_capacities[j] * shape_j;
                let reference_temperature = initial_pair_enthalpy / denominator;
                let next_i = reference_temperature * shape_i;
                let next_j = reference_temperature * shape_j;
                if !next_i.is_finite() || !next_j.is_finite() || next_i <= 0.0 || next_j <= 0.0 {
                    return Err("Convective adjustment produced a non-physical temperature.".into());
                }
                temperatures[i] = next_i;
                temperatures[j] = next_j;
                adjusted_pairs += 1;
                changed = true;
            }
        }
        passes_performed = pass + 1;
        if !changed {
            break;
        }
    }

    let final_enthalpy: f64 = (0..temperatures.len())
        .map(|i| masses[i] * heat_capacities[i] * temperatures[i])
        .sum();
    let closure_error = final_enthalpy - initial_enthalpy;
    let mut maximum_excess: f64 = 0.0;
    for i in 0..temperatures.len().saturating_sub(1) {
        let j = i + 1;
        let pair_exponent = (masses[i] * gas_constants[i] + masses[j] * gas_constants[j])
            / (masses[i] * heat_capacities[i] + masses[j] * heat_capacities[j]);
        let neutral_lower = temperatures[i] * (centers[j] / centers[i]).powf(pair_exponent);
        maximum_excess = maximum_excess.max((temperatures[j] - neutral_lower).max(0.0));
    }

    let snapshots = input.layers.iter().enumerate().map(|(i, layer)| ConvectiveLayerSnapshot {
        id: layer.id.clone(),
        pressure_center_pa: centers[i],
        temperature_before_k: layer.temperature_k,
        temperature_after_k: temperatures[i],
        temperature_change_k: temperatures[i] - layer.temperature_k,
        mean_molecular_mass_kg_per_mol: molecular_masses[i],
        dry_adiabatic_exponent: exponents[i],
        column_mass_kg_m2: masses[i],
    }).collect();

    Ok(ConvectiveAdjustmentSnapshot {
        body_id: input.body_id.clone(),
        layers: snapshots,
        passes_performed,
        adjusted_pair_count: adjusted_pairs,
        initial_column_enthalpy_j_m2: initial_enthalpy,
        final_column_enthalpy_j_m2: final_enthalpy,
        enthalpy_closure_error_j_m2: closure_error,
        maximum_remaining_superadiabatic_excess_k: maximum_excess,
        convectively_stable: maximum_excess <= tolerance.max(1.0e-8),
        caveats: vec![
            "Dry, adjacent-layer convective adjustment in pressure coordinates; moisture and latent heat are not included.".into(),
            "Specific heat is supplied per layer; composition-derived molecular mass assumes ideal-gas mixing.".into(),
            "Pairwise neutralization conserves column enthalpy for each adjusted pair but is a reduced-order mixing closure, not a fluid-dynamics solver.".into(),
            "No radiative-convective iteration, overshooting, entrainment, or horizontal transport is modeled.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_atmosphere::AtmosphericConstituent;

    fn layer(id: &str, top: f64, bottom: f64, temperature: f64) -> ConvectiveLayerInput {
        ConvectiveLayerInput {
            id: id.into(),
            top_pressure_pa: top,
            bottom_pressure_pa: bottom,
            temperature_k: temperature,
            gravity_m_s2: 9.81,
            specific_heat_j_kg_k: 1004.0,
            composition: vec![AtmosphericConstituentFraction {
                constituent: AtmosphericConstituent::Nitrogen,
                mass_fraction: 1.0,
            }],
        }
    }

    fn sample(upper: f64, lower: f64) -> ConvectiveAdjustmentInput {
        ConvectiveAdjustmentInput {
            body_id: "convective-world".into(),
            layers: vec![
                layer("upper", 100.0, 1_000.0, upper),
                layer("lower", 1_000.0, 10_000.0, lower),
            ],
            maximum_passes: Some(64),
            convergence_tolerance: Some(1.0e-8),
        }
    }

    #[test]
    fn stable_column_is_unchanged() {
        let input = sample(220.0, 260.0);
        let result = adjust_atmospheric_convection(&input).unwrap();
        assert_eq!(result.adjusted_pair_count, 0);
        assert_eq!(result.layers[0].temperature_after_k, 220.0);
        assert_eq!(result.layers[1].temperature_after_k, 260.0);
    }

    #[test]
    fn superadiabatic_pair_is_adjusted() {
        let input = sample(220.0, 420.0);
        let result = adjust_atmospheric_convection(&input).unwrap();
        assert!(result.adjusted_pair_count > 0);
        assert!(result.layers[1].temperature_after_k < 420.0);
        assert!(result.layers[0].temperature_after_k > 220.0);
        assert!(result.convectively_stable);
    }

    #[test]
    fn pairwise_adjustment_conserves_column_enthalpy() {
        let input = sample(220.0, 420.0);
        let result = adjust_atmospheric_convection(&input).unwrap();
        assert!(result.enthalpy_closure_error_j_m2.abs() / result.initial_column_enthalpy_j_m2 < 1.0e-12);
    }

    #[test]
    fn mixture_molecular_mass_is_mass_weighted_harmonic_mean() {
        let composition = vec![
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Hydrogen, mass_fraction: 0.75 },
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Helium, mass_fraction: 0.25 },
        ];
        let mu = mixture_molar_mass(&composition).unwrap();
        let expected = 1.0 / (0.75 / 2.016e-3 + 0.25 / 4.0026e-3);
        assert!((mu - expected).abs() < 1.0e-12);
    }

    #[test]
    fn rejects_noncontiguous_or_invalid_layers() {
        let mut input = sample(220.0, 420.0);
        input.layers[1].top_pressure_pa = 900.0;
        assert!(adjust_atmospheric_convection(&input).is_err());
        let mut input = sample(220.0, 420.0);
        input.layers[0].specific_heat_j_kg_k = 0.0;
        assert!(adjust_atmospheric_convection(&input).is_err());
    }
}
