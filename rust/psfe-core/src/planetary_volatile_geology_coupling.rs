//! Conservative volatile exchange across mantle, crust, surface and atmosphere.
//!
//! The geological structure supplies body identity and the existence/mass scale of
//! the crust and mantle. Explicit per-step transfer fractions control the reduced-order
//! mantle-to-crust and crust-to-surface reservoirs; the final surface/atmosphere step
//! uses the species-aware kinetic exchange model. No reservoir is silently discarded.

use serde::{Deserialize, Serialize};

use crate::planetary_structure::PlanetaryStructureAssemblySnapshot;
use crate::planetary_surface_materials::SurfaceMaterialKind;
use crate::planetary_volatile_cycle::{
    exchange_planetary_volatile, PlanetaryVolatileExchangeSnapshot,
    PlanetaryVolatileSpecies, PlanetaryVolatileExchangeInput,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileGeologyCouplingInput {
    pub structure: PlanetaryStructureAssemblySnapshot,
    pub species: PlanetaryVolatileSpecies,
    pub mantle_volatile_mass_kg: f64,
    pub crust_volatile_mass_kg: f64,
    pub surface_volatile_mass_kg: f64,
    pub atmospheric_mass_kg: f64,
    pub atmospheric_species_mass_kg: f64,
    pub surface_material: SurfaceMaterialKind,
    pub surface_area_m2: f64,
    pub surface_gravity_m_per_s2: f64,
    pub surface_temperature_k: f64,
    pub timestep_seconds: f64,
    /// Fraction of the remaining mantle volatile reservoir transferred into crust.
    pub mantle_to_crust_fraction_per_step: f64,
    /// Fraction of the post-degassing crust reservoir transferred to surface deposits.
    pub crust_to_surface_fraction_per_step: f64,
    pub accommodation_coefficient: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryVolatileGeologyCouplingSnapshot {
    pub body_id: String,
    pub species: PlanetaryVolatileSpecies,
    pub mantle_volatile_mass_after_kg: f64,
    pub crust_volatile_mass_after_kg: f64,
    pub surface_volatile_mass_after_kg: f64,
    pub atmospheric_species_mass_after_kg: f64,
    pub atmospheric_mass_after_kg: f64,
    pub mantle_to_crust_transfer_kg: f64,
    pub crust_to_surface_transfer_kg: f64,
    pub surface_atmosphere_exchange: PlanetaryVolatileExchangeSnapshot,
    pub total_volatile_mass_before_kg: f64,
    pub total_volatile_mass_after_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub caveats: Vec<String>,
}

fn nonnegative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        Err(format!("{name} must be finite and non-negative."))
    } else {
        Ok(())
    }
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        Err(format!("{name} must be finite and positive."))
    } else {
        Ok(())
    }
}

fn fraction(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        Err(format!("{name} must be in [0, 1]."))
    } else {
        Ok(())
    }
}

/// Transfer one volatile species through the geological reservoirs into the atmosphere.
pub fn evolve_planetary_volatile_geology_coupling(
    input: &PlanetaryVolatileGeologyCouplingInput,
) -> Result<PlanetaryVolatileGeologyCouplingSnapshot, String> {
    let structure = &input.structure;
    if structure.body_id.trim().is_empty() {
        return Err("Geological structure bodyId must not be empty.".into());
    }
    if structure.crust.is_none() || structure.interior.is_none() {
        return Err("Volatile geology coupling requires explicit crust and mantle/interior models.".into());
    }
    if structure.crust_mass_kg <= 0.0 || structure.mantle_mass_kg <= 0.0 {
        return Err("Volatile geology coupling requires positive crust and mantle masses.".into());
    }
    if structure.crust.as_ref().map(|x| x.body_id.as_str()) != Some(structure.body_id.as_str())
        || structure.interior.as_ref().map(|x| x.body_id.as_str()) != Some(structure.body_id.as_str()) {
        return Err("Crust and mantle body IDs must match the unified structure.".into());
    }

    for (value, name) in [
        (input.mantle_volatile_mass_kg, "mantleVolatileMassKg"),
        (input.crust_volatile_mass_kg, "crustVolatileMassKg"),
        (input.surface_volatile_mass_kg, "surfaceVolatileMassKg"),
        (input.atmospheric_mass_kg, "atmosphericMassKg"),
        (input.atmospheric_species_mass_kg, "atmosphericSpeciesMassKg"),
    ] {
        nonnegative(value, name)?;
    }
    positive(input.surface_area_m2, "surfaceAreaM2")?;
    positive(input.surface_gravity_m_per_s2, "surfaceGravityMPerS2")?;
    positive(input.surface_temperature_k, "surfaceTemperatureK")?;
    positive(input.timestep_seconds, "timestepSeconds")?;
    fraction(input.mantle_to_crust_fraction_per_step, "mantleToCrustFractionPerStep")?;
    fraction(input.crust_to_surface_fraction_per_step, "crustToSurfaceFractionPerStep")?;
    if input.atmospheric_species_mass_kg > input.atmospheric_mass_kg {
        return Err("Atmospheric volatile mass cannot exceed total atmospheric mass.".into());
    }
    if input.mantle_volatile_mass_kg > structure.mantle_mass_kg
        || input.crust_volatile_mass_kg > structure.crust_mass_kg
    {
        return Err("Mantle or crust volatile reservoir mass exceeds its represented host mass.".into());
    }

    let total_before = input.mantle_volatile_mass_kg
        + input.crust_volatile_mass_kg
        + input.surface_volatile_mass_kg
        + input.atmospheric_species_mass_kg;

    let mantle_to_crust = input.mantle_volatile_mass_kg
        * input.mantle_to_crust_fraction_per_step;
    let mantle_after = input.mantle_volatile_mass_kg - mantle_to_crust;
    let crust_before_surface = input.crust_volatile_mass_kg + mantle_to_crust;
    if crust_before_surface > structure.crust_mass_kg {
        return Err("Mantle degassing would overfill the represented crust volatile reservoir.".into());
    }
    let crust_to_surface = crust_before_surface * input.crust_to_surface_fraction_per_step;
    let crust_after = crust_before_surface - crust_to_surface;
    let surface_before_exchange = input.surface_volatile_mass_kg + crust_to_surface;

    let exchange_input = PlanetaryVolatileExchangeInput {
        body_id: structure.body_id.clone(),
        species: input.species,
        surface_material: input.surface_material,
        surface_area_m2: input.surface_area_m2,
        surface_gravity_m_per_s2: input.surface_gravity_m_per_s2,
        surface_temperature_k: input.surface_temperature_k,
        atmospheric_mass_kg: input.atmospheric_mass_kg,
        atmospheric_species_mass_kg: input.atmospheric_species_mass_kg,
        surface_reservoir_mass_kg: surface_before_exchange,
        time_step_seconds: input.timestep_seconds,
        accommodation_coefficient: input.accommodation_coefficient,
        latent_heat_sublimation_j_kg: None,
    };
    let exchange = exchange_planetary_volatile(&exchange_input)?;
    let surface_after = exchange.surface_reservoir_mass_after_kg;
    let atmosphere_species_after = exchange.atmospheric_species_mass_after_kg;
    let atmosphere_after = exchange.atmospheric_mass_after_kg;
    let total_after = mantle_after + crust_after + surface_after + atmosphere_species_after;
    let mass_error = total_before - total_after;
    let scale = total_before.abs().max(total_after.abs()).max(1.0);
    if !mass_error.is_finite() || mass_error.abs() > 1.0e-10 * scale {
        return Err("Combined mantle-crust-surface-atmosphere volatile mass ledger did not close.".into());
    }

    Ok(PlanetaryVolatileGeologyCouplingSnapshot {
        body_id: structure.body_id.clone(),
        species: input.species,
        mantle_volatile_mass_after_kg: mantle_after,
        crust_volatile_mass_after_kg: crust_after,
        surface_volatile_mass_after_kg: surface_after,
        atmospheric_species_mass_after_kg: atmosphere_species_after,
        atmospheric_mass_after_kg: atmosphere_after,
        mantle_to_crust_transfer_kg: mantle_to_crust,
        crust_to_surface_transfer_kg: crust_to_surface,
        surface_atmosphere_exchange: exchange,
        total_volatile_mass_before_kg: total_before,
        total_volatile_mass_after_kg: total_after,
        mass_conservation_error_kg: mass_error,
        caveats: vec![
            "Mantle-to-crust and crust-to-surface transfers use caller-supplied per-step fractions; magma transport, tectonics, fracture networks and eruption physics are not explicitly solved.".into(),
            "The host structure constrains body identity and available crust/mantle mass, but volatile concentrations and mineral-specific solubilities are not yet derived from mineral chemistry.".into(),
            "Surface-to-atmosphere exchange uses a species-specific reduced-order kinetic flux. Atmospheric chemistry, photolysis, escape and atmospheric redox reactions are outside this coupling.".into(),
            "The module is a generation-time reservoir model. It does not add runtime geology or atmospheric evolution to Astral-1.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_crust::{CrustLayerInput, CrustRegionInput, PlanetaryCrustInput};
    use crate::planetary_interior::{LithosphereLayerInput, MantleShellInput, PlanetaryInteriorInput};
    use crate::planetary_materials::RockType;
    use crate::planetary_structure::{
        assemble_planetary_structure, PlanetaryBodyArchetype, PlanetaryStructureAssemblyInput,
    };

    fn structure() -> PlanetaryStructureAssemblySnapshot {
        let body_id = "volatile-geology-world".to_string();
        let body_mass = 5.0e24;
        let radius = 6.0e6;
        let crust = PlanetaryCrustInput {
            body_id: body_id.clone(),
            body_mass_kg: body_mass,
            body_radius_m: radius,
            regions: vec![CrustRegionInput {
                id: "temperate".into(),
                surface_coverage_fraction: 1.0,
                layers: vec![CrustLayerInput {
                    id: "upper-crust".into(), rock: RockType::Basalt,
                    thickness_m: 20_000.0, porosity: 0.08,
                    top_temperature_k: 280.0, bottom_temperature_k: 700.0,
                }],
            }],
        };
        let interior = PlanetaryInteriorInput {
            body_id: body_id.clone(),
            body_mass_kg: body_mass,
            body_radius_m: radius,
            crust_thickness_m: 20_000.0,
            lithosphere: vec![LithosphereLayerInput {
                id: "lithosphere".into(), rock: RockType::Basalt, porosity: 0.05,
                thickness_m: 40_000.0, temperature_top_k: 500.0, temperature_bottom_k: 1400.0,
                young_modulus_pa: 7.0e10, yield_strength_pa: 2.0e8,
                thermal_conductivity_w_mk: 2.5,
            }],
            mantle: vec![MantleShellInput {
                id: "upper-mantle".into(), rock: RockType::Peridotite,
                thickness_m: 1_000_000.0, reference_density_kg_m3: 3300.0,
                reference_temperature_k: 1500.0, mean_temperature_k: 1600.0,
                bulk_modulus_pa: 1.3e11, thermal_expansivity_per_k: 3.0e-5,
                dynamic_viscosity_pa_s: 1.0e21, heat_capacity_j_kgk: 1200.0,
                thermal_conductivity_w_mk: 4.0,
            }],
        };
        assemble_planetary_structure(&PlanetaryStructureAssemblyInput {
            body_id, archetype: PlanetaryBodyArchetype::Terrestrial,
            body_mass_kg: body_mass, body_radius_m: radius,
            crust: Some(crust), interior: Some(interior), core: None,
            surface_regions: vec![],
        }).unwrap()
    }

    fn sample() -> PlanetaryVolatileGeologyCouplingInput {
        let structure = structure();
        PlanetaryVolatileGeologyCouplingInput {
            structure,
            species: PlanetaryVolatileSpecies::CO2,
            mantle_volatile_mass_kg: 1.0e18,
            crust_volatile_mass_kg: 1.0e16,
            surface_volatile_mass_kg: 1.0e15,
            atmospheric_mass_kg: 5.0e18,
            atmospheric_species_mass_kg: 1.0e15,
            surface_material: SurfaceMaterialKind::SnowOrFrost,
            surface_area_m2: 5.1e14,
            surface_gravity_m_per_s2: 9.8,
            surface_temperature_k: 180.0,
            timestep_seconds: 3600.0,
            mantle_to_crust_fraction_per_step: 1.0e-4,
            crust_to_surface_fraction_per_step: 1.0e-3,
            accommodation_coefficient: Some(0.5),
        }
    }

    #[test]
    fn volatile_moves_through_all_four_reservoirs_and_closes_mass() {
        let result = evolve_planetary_volatile_geology_coupling(&sample()).unwrap();
        assert!(result.mantle_to_crust_transfer_kg > 0.0);
        assert!(result.crust_to_surface_transfer_kg > 0.0);
        assert!(result.surface_volatile_mass_after_kg >= 0.0);
        assert!(result.atmospheric_species_mass_after_kg >= 0.0);
        assert!(result.mass_conservation_error_kg.abs() < 1.0e7);
    }

    #[test]
    fn accepts_all_supported_volatile_species_with_explicit_frost_identity() {
        for (species, temperature) in [
            (PlanetaryVolatileSpecies::CO2, 180.0),
            (PlanetaryVolatileSpecies::CH4, 80.0),
            (PlanetaryVolatileSpecies::NH3, 170.0),
            (PlanetaryVolatileSpecies::SO2, 180.0),
            (PlanetaryVolatileSpecies::H2S, 170.0),
        ] {
            let mut input = sample();
            input.species = species;
            input.surface_temperature_k = temperature;
            let result = evolve_planetary_volatile_geology_coupling(&input).unwrap();
            assert!(result.mass_conservation_error_kg.abs() < 1.0e7);
        }
    }

    #[test]
    fn rejects_missing_crust_or_mantle_and_reservoir_overdraw() {
        let mut input = sample();
        input.structure.interior = None;
        assert!(evolve_planetary_volatile_geology_coupling(&input).is_err());
        let mut input = sample();
        input.mantle_volatile_mass_kg = input.structure.mantle_mass_kg + 1.0;
        assert!(evolve_planetary_volatile_geology_coupling(&input).is_err());
    }

    #[test]
    fn rejects_wrong_body_or_invalid_transfer_fractions() {
        let mut input = sample();
        input.structure.body_id = "other".into();
        assert!(evolve_planetary_volatile_geology_coupling(&input).is_err());
        let mut input = sample();
        input.crust_to_surface_fraction_per_step = 1.1;
        assert!(evolve_planetary_volatile_geology_coupling(&input).is_err());
    }
}
