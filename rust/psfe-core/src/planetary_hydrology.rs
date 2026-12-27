//! Reduced-order surface runoff, soil infiltration and groundwater recharge.
//!
//! A conservative bucket model routes liquid H2O between surface storage, soil pore
//! water, groundwater and accumulated runoff. It is intentionally not a spatial
//! watershed solver and does not infer permeability from rock type.

use serde::{Deserialize, Serialize};

const WATER_DENSITY_KG_M3: f64 = 1000.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryHydrologyInput {
    pub body_id: String,
    pub surface_area_m2: f64,
    pub timestep_seconds: f64,
    pub surface_liquid_mass_kg: f64,
    pub surface_storage_capacity_kg: f64,
    pub soil_pore_water_mass_kg: f64,
    pub soil_pore_capacity_kg: f64,
    pub groundwater_mass_kg: f64,
    pub groundwater_capacity_kg: f64,
    pub accumulated_runoff_mass_kg: f64,
    /// Effective saturated infiltration conductivity in metres per second.
    pub infiltration_conductivity_m_s: f64,
    /// Effective downward drainage conductivity in metres per second.
    pub groundwater_percolation_conductivity_m_s: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryHydrologySnapshot {
    pub body_id: String,
    pub surface_liquid_mass_before_kg: f64,
    pub soil_pore_water_mass_before_kg: f64,
    pub groundwater_mass_before_kg: f64,
    pub accumulated_runoff_mass_before_kg: f64,
    pub infiltrated_mass_kg: f64,
    pub groundwater_recharge_mass_kg: f64,
    pub generated_runoff_mass_kg: f64,
    pub surface_liquid_mass_after_kg: f64,
    pub soil_pore_water_mass_after_kg: f64,
    pub groundwater_mass_after_kg: f64,
    pub accumulated_runoff_mass_after_kg: f64,
    pub total_water_mass_before_kg: f64,
    pub total_water_mass_after_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub caveats: Vec<String>,
}

fn finite_nonnegative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{name} must be finite and non-negative."));
    }
    Ok(())
}

fn rate_capacity_kg(conductivity_m_s: f64, area_m2: f64, dt_s: f64) -> f64 {
    conductivity_m_s * area_m2 * dt_s * WATER_DENSITY_KG_M3
}

/// Route one timestep of liquid water through four conserved hydrological stores.
///
/// Infiltration and percolation are conductivity-limited bucket transfers. Surface
/// water above its configured storage capacity becomes accumulated runoff. All
/// capacities and conductivities are explicit inputs: no universal soil properties
/// are inferred from the planet's name, crust rock, or surface material.
pub fn evolve_planetary_hydrology(
    input: &PlanetaryHydrologyInput,
) -> Result<PlanetaryHydrologySnapshot, String> {
    if input.body_id.trim().is_empty() || input.body_id != input.body_id.trim() {
        return Err("Hydrology body ID must be non-empty and trimmed.".into());
    }
    for (value, name) in [
        (input.surface_area_m2, "surfaceAreaM2"),
        (input.timestep_seconds, "timestepSeconds"),
    ] {
        if !value.is_finite() || value <= 0.0 {
            return Err(format!("{name} must be finite and positive."));
        }
    }
    for (value, name) in [
        (input.surface_liquid_mass_kg, "surfaceLiquidMassKg"),
        (input.surface_storage_capacity_kg, "surfaceStorageCapacityKg"),
        (input.soil_pore_water_mass_kg, "soilPoreWaterMassKg"),
        (input.soil_pore_capacity_kg, "soilPoreCapacityKg"),
        (input.groundwater_mass_kg, "groundwaterMassKg"),
        (input.groundwater_capacity_kg, "groundwaterCapacityKg"),
        (input.accumulated_runoff_mass_kg, "accumulatedRunoffMassKg"),
        (input.infiltration_conductivity_m_s, "infiltrationConductivityMS"),
        (input.groundwater_percolation_conductivity_m_s, "groundwaterPercolationConductivityMS"),
    ] {
        finite_nonnegative(value, name)?;
    }
    if input.soil_pore_water_mass_kg > input.soil_pore_capacity_kg {
        return Err("Soil pore water cannot exceed soil pore capacity.".into());
    }
    if input.groundwater_mass_kg > input.groundwater_capacity_kg {
        return Err("Groundwater mass cannot exceed groundwater capacity.".into());
    }

    let total_before = input.surface_liquid_mass_kg
        + input.soil_pore_water_mass_kg
        + input.groundwater_mass_kg
        + input.accumulated_runoff_mass_kg;
    if !total_before.is_finite() {
        return Err("Initial hydrological water inventory overflowed.".into());
    }

    let infiltration_capacity = rate_capacity_kg(
        input.infiltration_conductivity_m_s,
        input.surface_area_m2,
        input.timestep_seconds,
    );
    if !infiltration_capacity.is_finite() {
        return Err("Infiltration capacity overflowed.".into());
    }
    let available_soil_capacity =
        (input.soil_pore_capacity_kg - input.soil_pore_water_mass_kg).max(0.0);
    let infiltrated = input.surface_liquid_mass_kg
        .min(infiltration_capacity)
        .min(available_soil_capacity);
    let soil_after_infiltration = input.soil_pore_water_mass_kg + infiltrated;
    let surface_after_infiltration = input.surface_liquid_mass_kg - infiltrated;

    let percolation_capacity = rate_capacity_kg(
        input.groundwater_percolation_conductivity_m_s,
        input.surface_area_m2,
        input.timestep_seconds,
    );
    if !percolation_capacity.is_finite() {
        return Err("Groundwater percolation capacity overflowed.".into());
    }
    let available_groundwater_capacity =
        (input.groundwater_capacity_kg - input.groundwater_mass_kg).max(0.0);
    let recharge = soil_after_infiltration
        .min(percolation_capacity)
        .min(available_groundwater_capacity);
    let soil_after = soil_after_infiltration - recharge;
    let groundwater_after = input.groundwater_mass_kg + recharge;

    let generated_runoff =
        (surface_after_infiltration - input.surface_storage_capacity_kg).max(0.0);
    let surface_after = surface_after_infiltration - generated_runoff;
    let runoff_after = input.accumulated_runoff_mass_kg + generated_runoff;

    let total_after = surface_after + soil_after + groundwater_after + runoff_after;
    let error = total_before - total_after;
    let tolerance = 1.0e-10 * total_before.abs().max(1.0);
    if !total_after.is_finite() || !error.is_finite() || error.abs() > tolerance {
        return Err("Hydrology step failed its total-water mass-closure check.".into());
    }

    Ok(PlanetaryHydrologySnapshot {
        body_id: input.body_id.clone(),
        surface_liquid_mass_before_kg: input.surface_liquid_mass_kg,
        soil_pore_water_mass_before_kg: input.soil_pore_water_mass_kg,
        groundwater_mass_before_kg: input.groundwater_mass_kg,
        accumulated_runoff_mass_before_kg: input.accumulated_runoff_mass_kg,
        infiltrated_mass_kg: infiltrated,
        groundwater_recharge_mass_kg: recharge,
        generated_runoff_mass_kg: generated_runoff,
        surface_liquid_mass_after_kg: surface_after,
        soil_pore_water_mass_after_kg: soil_after,
        groundwater_mass_after_kg: groundwater_after,
        accumulated_runoff_mass_after_kg: runoff_after,
        total_water_mass_before_kg: total_before,
        total_water_mass_after_kg: total_after,
        mass_conservation_error_kg: error,
        caveats: vec![
            "This is a single well-mixed bucket per represented surface region; no spatial watershed routing, slope, river network, erosion, or flood dynamics are solved.".into(),
            "Infiltration and groundwater recharge use caller-supplied effective conductivities; permeability is not yet derived from grain size, porosity, fractures, ice cement, or saturation.".into(),
            "Surface storage, soil pore capacity, and groundwater capacity must be supplied by the caller and are not inferred from crust geometry in this module.".into(),
            "Only liquid H2O is routed; phase changes and atmospheric exchange remain in the separate surface-water-cycle and thermal-coupling steps.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> PlanetaryHydrologyInput {
        PlanetaryHydrologyInput {
            body_id: "water-world".into(),
            surface_area_m2: 1.0e6,
            timestep_seconds: 100.0,
            surface_liquid_mass_kg: 2.0e9,
            surface_storage_capacity_kg: 2.0e8,
            soil_pore_water_mass_kg: 1.0e8,
            soil_pore_capacity_kg: 8.0e8,
            groundwater_mass_kg: 2.0e8,
            groundwater_capacity_kg: 1.0e9,
            accumulated_runoff_mass_kg: 5.0e7,
            infiltration_conductivity_m_s: 1.0e-5,
            groundwater_percolation_conductivity_m_s: 2.0e-6,
        }
    }

    #[test]
    fn infiltration_reduces_surface_water_and_fills_soil_pores() {
        let result = evolve_planetary_hydrology(&input()).unwrap();
        assert!(result.infiltrated_mass_kg > 0.0);
        assert!(result.surface_liquid_mass_after_kg < result.surface_liquid_mass_before_kg);
        assert!(result.soil_pore_water_mass_after_kg > result.soil_pore_water_mass_before_kg);
    }

    #[test]
    fn excess_surface_water_becomes_accumulated_runoff() {
        let result = evolve_planetary_hydrology(&input()).unwrap();
        assert!(result.generated_runoff_mass_kg > 0.0);
        assert!(result.accumulated_runoff_mass_after_kg > result.accumulated_runoff_mass_before_kg);
        assert!(result.surface_liquid_mass_after_kg <= 2.0e8 + 1.0);
    }

    #[test]
    fn soil_percolation_recharges_groundwater_without_exceeding_capacity() {
        let mut request = input();
        request.surface_liquid_mass_kg = 0.0;
        request.surface_storage_capacity_kg = 0.0;
        request.soil_pore_water_mass_kg = 7.0e8;
        request.groundwater_mass_kg = 9.99e8;
        let result = evolve_planetary_hydrology(&request).unwrap();
        assert!(result.groundwater_recharge_mass_kg > 0.0);
        assert!(result.groundwater_mass_after_kg <= request.groundwater_capacity_kg);
        assert!(result.soil_pore_water_mass_after_kg < request.soil_pore_water_mass_kg);
    }

    #[test]
    fn closed_or_full_reservoirs_prevent_transfers_without_losing_water() {
        let mut request = input();
        request.infiltration_conductivity_m_s = 0.0;
        request.groundwater_percolation_conductivity_m_s = 0.0;
        request.surface_storage_capacity_kg = request.surface_liquid_mass_kg;
        let result = evolve_planetary_hydrology(&request).unwrap();
        assert_eq!(result.infiltrated_mass_kg, 0.0);
        assert_eq!(result.groundwater_recharge_mass_kg, 0.0);
        assert_eq!(result.generated_runoff_mass_kg, 0.0);
        assert_eq!(result.mass_conservation_error_kg, 0.0);
    }

    #[test]
    fn rejects_invalid_capacity_and_negative_transport_parameters() {
        let mut request = input();
        request.soil_pore_water_mass_kg = request.soil_pore_capacity_kg + 1.0;
        assert!(evolve_planetary_hydrology(&request).is_err());
        request = input();
        request.infiltration_conductivity_m_s = -1.0;
        assert!(evolve_planetary_hydrology(&request).is_err());
        request = input();
        request.body_id = " water-world ".into();
        assert!(evolve_planetary_hydrology(&request).is_err());
    }

    #[test]
    fn all_four_water_stores_close_mass_budget() {
        let result = evolve_planetary_hydrology(&input()).unwrap();
        assert!((result.total_water_mass_before_kg - result.total_water_mass_after_kg).abs() < 1.0e-3);
        assert!(result.mass_conservation_error_kg.abs() < 1.0e-3);
    }
}
