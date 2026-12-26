//! Reduced-order condensed-material equations of state for PSFE generation.
//!
//! Uses an isothermal Murnaghan compression law with a pressure-softened
//! thermal-expansion coefficient. Parameters are representative game-scale
//! reference values, not a substitute for laboratory tables or ab-initio EOS.
use serde::{Deserialize, Serialize};

fn positive(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value > 0.0 { Ok(()) }
    else { Err(format!("{name} must be finite and positive.")) }
}
fn non_negative(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value >= 0.0 { Ok(()) }
    else { Err(format!("{name} must be finite and non-negative.")) }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CondensedEosMaterial {
    IronNickelAlloy,
    SilicateRock,
    WaterIce,
    CarbonaceousRock,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CondensedEosParameters {
    pub material: CondensedEosMaterial,
    pub reference_density_kg_m3: f64,
    pub reference_bulk_modulus_pa: f64,
    pub pressure_derivative: f64,
    pub thermal_expansivity_per_k: f64,
    pub reference_temperature_k: f64,
    pub validity_note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct EosMaterialFraction {
    pub material: CondensedEosMaterial,
    pub mass_fraction: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CondensedEosState {
    pub material: CondensedEosMaterial,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub density_kg_m3: f64,
    pub isothermal_bulk_modulus_pa: f64,
    pub compression_density_factor: f64,
    pub thermal_density_factor: f64,
    pub parameters: CondensedEosParameters,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MixtureEosState {
    pub density_kg_m3: f64,
    pub isothermal_bulk_modulus_pa: f64,
    pub material_states: Vec<CondensedEosState>,
    pub mass_fraction_sum: f64,
    pub caveats: Vec<String>,
}

pub fn reference_parameters(material: CondensedEosMaterial) -> CondensedEosParameters {
    let (rho, bulk, derivative, alpha, temperature, note) = match material {
        CondensedEosMaterial::IronNickelAlloy => (
            7_800.0, 160.0e9, 5.5, 3.5e-5, 300.0,
            "Representative Fe-Ni alloy reference; alloying and melting alter the true EOS."
        ),
        CondensedEosMaterial::SilicateRock => (
            3_500.0, 250.0e9, 4.2, 3.0e-5, 1_600.0,
            "Representative silicate aggregate; mineral proportions and high-pressure polymorphs alter the true EOS."
        ),
        CondensedEosMaterial::WaterIce => (
            1_200.0, 2.2e9, 4.5, 1.5e-4, 273.0,
            "Low-pressure water/ice reference; high-pressure ice, superionic water and fluid transitions are only approximated."
        ),
        CondensedEosMaterial::CarbonaceousRock => (
            1_600.0, 15.0e9, 5.0, 8.0e-5, 300.0,
            "Representative porous-carbonaceous aggregate; pore collapse and composition-specific transitions are not resolved."
        ),
    };
    CondensedEosParameters {
        material, reference_density_kg_m3: rho, reference_bulk_modulus_pa: bulk,
        pressure_derivative: derivative, thermal_expansivity_per_k: alpha,
        reference_temperature_k: temperature, validity_note: note.into(),
    }
}

/// Evaluate a condensed material with the Murnaghan isothermal compression law:
/// rho(P,T) = rho0 * (1 + K' P/K0)^(1/K') * exp(-alpha_eff * (T-T0)).
pub fn evaluate_condensed_eos(
    material: CondensedEosMaterial,
    pressure_pa: f64,
    temperature_k: f64,
) -> Result<CondensedEosState, String> {
    non_negative(pressure_pa, "pressurePa")?;
    positive(temperature_k, "temperatureK")?;
    let p = reference_parameters(material);
    positive(p.reference_density_kg_m3, "referenceDensityKgM3")?;
    positive(p.reference_bulk_modulus_pa, "referenceBulkModulusPa")?;
    positive(p.pressure_derivative, "pressureDerivative")?;
    positive(p.thermal_expansivity_per_k, "thermalExpansivityPerK")?;
    positive(p.reference_temperature_k, "referenceTemperatureK")?;

    let pressure_ratio = p.pressure_derivative * pressure_pa / p.reference_bulk_modulus_pa;
    let compression_density_factor = (1.0 + pressure_ratio).powf(1.0 / p.pressure_derivative);
    let isothermal_bulk_modulus_pa = p.reference_bulk_modulus_pa + p.pressure_derivative * pressure_pa;
    let pressure_softening = (1.0 + pressure_ratio).sqrt();
    let alpha_effective = p.thermal_expansivity_per_k / pressure_softening;
    let thermal_density_factor = (-alpha_effective * (temperature_k - p.reference_temperature_k)).exp();
    let density = p.reference_density_kg_m3 * compression_density_factor * thermal_density_factor;
    if !density.is_finite() || density <= 0.0 || !isothermal_bulk_modulus_pa.is_finite() {
        return Err("Condensed EOS produced a non-physical state.".into());
    }

    Ok(CondensedEosState {
        material, pressure_pa, temperature_k, density_kg_m3: density,
        isothermal_bulk_modulus_pa, compression_density_factor, thermal_density_factor,
        parameters: p,
        caveats: vec![
            "Murnaghan compression is a reduced-order isothermal EOS; shear strength, anisotropy and full mineral thermodynamics are omitted.".into(),
            "Thermal expansion is represented by a pressure-softened exponential correction; it is not a full Helmholtz free-energy model.".into(),
        ],
    })
}

/// Mix component specific volumes by mass fraction and combine bulk moduli
/// with a Reuss (isostress) approximation.
pub fn evaluate_condensed_mixture_eos(
    materials: &[EosMaterialFraction],
    pressure_pa: f64,
    temperature_k: f64,
) -> Result<MixtureEosState, String> {
    if materials.is_empty() { return Err("EOS mixture requires at least one material.".into()); }
    let mut mass_sum = 0.0;
    let mut specific_volume = 0.0;
    let mut compliance = 0.0;
    let mut states = Vec::with_capacity(materials.len());
    for item in materials {
        if !item.mass_fraction.is_finite() || item.mass_fraction < 0.0 {
            return Err("EOS mixture mass fractions must be finite and non-negative.".into());
        }
        let state = evaluate_condensed_eos(item.material, pressure_pa, temperature_k)?;
        mass_sum += item.mass_fraction;
        specific_volume += item.mass_fraction / state.density_kg_m3;
        compliance += item.mass_fraction / state.isothermal_bulk_modulus_pa;
        states.push(state);
    }
    if (mass_sum - 1.0).abs() > 1.0e-8 {
        return Err("EOS mixture mass fractions must sum to one.".into());
    }
    if specific_volume <= 0.0 || compliance <= 0.0 {
        return Err("EOS mixture produced a non-physical volume or compliance.".into());
    }
    Ok(MixtureEosState {
        density_kg_m3: 1.0 / specific_volume,
        isothermal_bulk_modulus_pa: 1.0 / compliance,
        material_states: states,
        mass_fraction_sum: mass_sum,
        caveats: vec![
            "Mixture density uses additive component specific volumes; chemical reactions and excess volumes are not solved.".into(),
            "Mixture bulk modulus uses a Reuss bound; microstructure and phase connectivity are not resolved.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressure_increases_condensed_material_density_and_bulk_modulus() {
        for material in [
            CondensedEosMaterial::IronNickelAlloy,
            CondensedEosMaterial::SilicateRock,
            CondensedEosMaterial::WaterIce,
            CondensedEosMaterial::CarbonaceousRock,
        ] {
            let reference = evaluate_condensed_eos(material, 0.0, 300.0).unwrap();
            let compressed = evaluate_condensed_eos(material, 100.0e9, 300.0).unwrap();
            assert!(compressed.density_kg_m3 > reference.density_kg_m3);
            assert!(compressed.isothermal_bulk_modulus_pa > reference.isothermal_bulk_modulus_pa);
        }
    }

    #[test]
    fn thermal_expansion_reduces_density_at_fixed_pressure() {
        let cold = evaluate_condensed_eos(CondensedEosMaterial::SilicateRock, 30.0e9, 1_000.0).unwrap();
        let hot = evaluate_condensed_eos(CondensedEosMaterial::SilicateRock, 30.0e9, 3_000.0).unwrap();
        assert!(hot.density_kg_m3 < cold.density_kg_m3);
    }

    #[test]
    fn volatile_mixture_closes_mass_fractions_and_volume() {
        let mix = evaluate_condensed_mixture_eos(&[
            EosMaterialFraction { material: CondensedEosMaterial::WaterIce, mass_fraction: 0.75 },
            EosMaterialFraction { material: CondensedEosMaterial::CarbonaceousRock, mass_fraction: 0.25 },
        ], 5.0e9, 500.0).unwrap();
        assert!((mix.mass_fraction_sum - 1.0).abs() < 1.0e-12);
        assert!(mix.density_kg_m3.is_finite() && mix.density_kg_m3 > 0.0);
        assert!(mix.isothermal_bulk_modulus_pa > 0.0);
    }

    #[test]
    fn invalid_pressure_and_non_closed_mixture_are_rejected() {
        assert!(evaluate_condensed_eos(CondensedEosMaterial::SilicateRock, -1.0, 300.0).is_err());
        assert!(evaluate_condensed_mixture_eos(&[
            EosMaterialFraction { material: CondensedEosMaterial::WaterIce, mass_fraction: 0.8 },
        ], 1.0e9, 300.0).is_err());
    }
}
