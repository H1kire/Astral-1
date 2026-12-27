//! Conservative phase-change thermodynamics for volatile surface deposits.
//!
//! This first implementation is deliberately explicit: callers provide the volatile
//! species and transition properties. The built-in water-ice preset is game-scale;
//! mixed salts, pressure-dependent melting curves and sublimation are not inferred.

use serde::{Deserialize, Serialize};
use crate::planetary_surface_materials::SurfaceMaterialKind;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfacePhaseChangeParameters {
    pub layer_id: String,
    pub material: SurfaceMaterialKind,
    /// Chemical identity is explicit; "H2O" is the only preset supported here.
    pub volatile_species: String,
    pub transition_temperature_k: f64,
    pub latent_heat_fusion_j_kg: f64,
    pub solid_specific_heat_j_kg_k: f64,
    pub liquid_specific_heat_j_kg_k: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfacePhaseState {
    pub temperature_k: f64,
    pub liquid_mass_fraction: f64,
    pub specific_enthalpy_j_kg: f64,
    pub phase: String,
}

impl SurfacePhaseChangeParameters {
    /// Representative H2O ice/water transition. This is not a pressure-dependent
    /// phase diagram and should not be applied to unidentified frost species.
    pub fn water_ice(layer_id: impl Into<String>, material: SurfaceMaterialKind) -> Result<Self, String> {
        if !matches!(material, SurfaceMaterialKind::WaterIceDeposit | SurfaceMaterialKind::SnowOrFrost) {
            return Err("Water phase-change preset requires a water-ice or snow/frost deposit.".into());
        }
        Ok(Self {
            layer_id: layer_id.into(),
            material,
            volatile_species: "H2O".into(),
            transition_temperature_k: 273.15,
            latent_heat_fusion_j_kg: 333_550.0,
            solid_specific_heat_j_kg_k: 2_100.0,
            liquid_specific_heat_j_kg_k: 4_180.0,
        })
    }

    pub fn validate(&self) -> Result<(), String> {
        if self.layer_id.trim().is_empty() || self.volatile_species.trim().is_empty()
            || !matches!(self.material, SurfaceMaterialKind::WaterIceDeposit | SurfaceMaterialKind::SnowOrFrost)
            || self.volatile_species != "H2O"
            || !self.transition_temperature_k.is_finite() || self.transition_temperature_k <= 0.0
            || !self.latent_heat_fusion_j_kg.is_finite() || self.latent_heat_fusion_j_kg <= 0.0
            || !self.solid_specific_heat_j_kg_k.is_finite() || self.solid_specific_heat_j_kg_k <= 0.0
            || !self.liquid_specific_heat_j_kg_k.is_finite() || self.liquid_specific_heat_j_kg_k <= 0.0 {
            return Err("Surface phase-change parameters are incomplete or non-physical; only explicitly identified H2O ice is currently supported.".into());
        }
        Ok(())
    }
}

/// Specific enthalpy relative to solid H2O at its melting point (J/kg).
/// The latent interval is represented as a temperature plateau at Tm.
pub fn surface_phase_specific_enthalpy_j_kg(
    parameters: &SurfacePhaseChangeParameters,
    temperature_k: f64,
    liquid_mass_fraction: f64,
) -> Result<f64, String> {
    parameters.validate()?;
    if !temperature_k.is_finite() || temperature_k <= 0.0
        || !liquid_mass_fraction.is_finite() || !(0.0..=1.0).contains(&liquid_mass_fraction) {
        return Err("Phase enthalpy requires positive temperature and a liquid fraction in [0, 1].".into());
    }
    let tm = parameters.transition_temperature_k;
    let h = if temperature_k < tm {
        if liquid_mass_fraction > 0.0 { return Err("A partially liquid state must be at the transition temperature or above.".into()); }
        parameters.solid_specific_heat_j_kg_k * (temperature_k - tm)
    } else if temperature_k == tm {
        parameters.latent_heat_fusion_j_kg * liquid_mass_fraction
    } else {
        if liquid_mass_fraction < 1.0 { return Err("A fully liquid state is required above the transition temperature.".into()); }
        parameters.latent_heat_fusion_j_kg
            + parameters.liquid_specific_heat_j_kg_k * (temperature_k - tm)
    };
    if h.is_finite() { Ok(h) } else { Err("Surface phase enthalpy overflowed.".into()) }
}

/// Recover temperature and liquid fraction from conserved specific enthalpy.
pub fn surface_phase_state_from_enthalpy(
    parameters: &SurfacePhaseChangeParameters,
    specific_enthalpy_j_kg: f64,
) -> Result<SurfacePhaseState, String> {
    parameters.validate()?;
    if !specific_enthalpy_j_kg.is_finite() {
        return Err("Specific enthalpy must be finite.".into());
    }
    let tm = parameters.transition_temperature_k;
    let latent = parameters.latent_heat_fusion_j_kg;
    let (temperature_k, liquid_mass_fraction, phase) = if specific_enthalpy_j_kg < 0.0 {
        (tm + specific_enthalpy_j_kg / parameters.solid_specific_heat_j_kg_k, 0.0, "solid")
    } else if specific_enthalpy_j_kg <= latent {
        (tm, (specific_enthalpy_j_kg / latent).clamp(0.0, 1.0),
            if specific_enthalpy_j_kg == 0.0 { "solid" } else if specific_enthalpy_j_kg == latent { "liquid" } else { "solid-liquid" })
    } else {
        (tm + (specific_enthalpy_j_kg - latent) / parameters.liquid_specific_heat_j_kg_k, 1.0, "liquid")
    };
    if !temperature_k.is_finite() || temperature_k <= 0.0 {
        return Err("Enthalpy inversion produced a non-physical phase temperature.".into());
    }
    Ok(SurfacePhaseState { temperature_k, liquid_mass_fraction, specific_enthalpy_j_kg, phase: phase.into() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn water_ice_absorbs_latent_heat_at_constant_melting_temperature() {
        let p = SurfacePhaseChangeParameters::water_ice("ice-cap", SurfaceMaterialKind::WaterIceDeposit).unwrap();
        let half_latent = 0.5 * p.latent_heat_fusion_j_kg;
        let state = surface_phase_state_from_enthalpy(&p, half_latent).unwrap();
        assert_eq!(state.temperature_k, p.transition_temperature_k);
        assert!((state.liquid_mass_fraction - 0.5).abs() < 1.0e-12);
        assert_eq!(state.phase, "solid-liquid");
        assert!((surface_phase_specific_enthalpy_j_kg(&p, state.temperature_k, state.liquid_mass_fraction).unwrap() - half_latent).abs() < 1.0e-8);
    }

    #[test]
    fn water_phase_enthalpy_round_trips_solid_mushy_and_liquid_states() {
        let p = SurfacePhaseChangeParameters::water_ice("ice-cap", SurfaceMaterialKind::SnowOrFrost).unwrap();
        for (temperature, fraction) in [(180.0, 0.0), (p.transition_temperature_k, 0.25), (p.transition_temperature_k, 1.0), (320.0, 1.0)] {
            let h = surface_phase_specific_enthalpy_j_kg(&p, temperature, fraction).unwrap();
            let recovered = surface_phase_state_from_enthalpy(&p, h).unwrap();
            assert!((recovered.temperature_k - temperature).abs() < 1.0e-10);
            assert!((recovered.liquid_mass_fraction - fraction).abs() < 1.0e-10);
        }
    }

    #[test]
    fn water_preset_rejects_unidentified_or_non_ice_materials() {
        assert!(SurfacePhaseChangeParameters::water_ice("salt", SurfaceMaterialKind::EvaporiteDeposit).is_err());
        let mut p = SurfacePhaseChangeParameters::water_ice("frost", SurfaceMaterialKind::SnowOrFrost).unwrap();
        p.volatile_species = "CO2".into();
        assert!(p.validate().is_err());
    }

    #[test]
    fn phase_change_rejects_nonphysical_enthalpy_inversion() {
        let p = SurfacePhaseChangeParameters::water_ice("ice", SurfaceMaterialKind::WaterIceDeposit).unwrap();
        assert!(surface_phase_state_from_enthalpy(&p, -1.0e9).is_err());
    }
}
