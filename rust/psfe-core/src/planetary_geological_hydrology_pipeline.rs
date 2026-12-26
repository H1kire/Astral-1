//! One-step regional hydrology pipeline driven by assembled planetary geology.
//!
//! Derives pore capacity and vertical conductivity from the selected region, injects
//! those parameters into the conservative bucket model, and returns both diagnostics.
//! This is a game-scale coupling; groundwater storage capacity remains caller supplied.

use serde::{Deserialize, Serialize};

use crate::planetary_hydrology::{
    evolve_planetary_hydrology, PlanetaryHydrologyInput, PlanetaryHydrologySnapshot,
};
use crate::planetary_hydrology_geology::{
    derive_regional_hydrology_parameters, RegionalHydrologyDerivationInput,
    RegionalHydrologyParameters,
};
use crate::planetary_structure::PlanetaryStructureAssemblySnapshot;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GeologicalHydrologyStepInput {
    pub structure: PlanetaryStructureAssemblySnapshot,
    pub derivation: RegionalHydrologyDerivationInput,
    /// Dynamic water stores and timestep. Soil capacity and conductivities are replaced
    /// by values derived from geology; surface and groundwater capacities remain explicit.
    pub hydrology: PlanetaryHydrologyInput,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GeologicalHydrologyStepSnapshot {
    pub body_id: String,
    pub region_id: String,
    pub derived_parameters: RegionalHydrologyParameters,
    pub hydrology: PlanetaryHydrologySnapshot,
    pub caveats: Vec<String>,
}

/// Derive a region's soil capacity/permeability and evolve its water stores for one step.
pub fn evolve_geological_hydrology(
    input: &GeologicalHydrologyStepInput,
) -> Result<GeologicalHydrologyStepSnapshot, String> {
    if input.hydrology.body_id != input.structure.body_id
        || input.derivation.body_id != input.structure.body_id
    {
        return Err("Structure, geology derivation and hydrology body IDs must match.".into());
    }
    let area_tolerance = 1.0e-10
        * input.derivation.represented_surface_area_m2.abs().max(1.0);
    if !input.hydrology.surface_area_m2.is_finite()
        || (input.hydrology.surface_area_m2
            - input.derivation.represented_surface_area_m2).abs()
            > area_tolerance
    {
        return Err(
            "Hydrology surface area must match the represented area used for geology derivation."
                .into(),
        );
    }

    let derived = derive_regional_hydrology_parameters(
        &input.structure,
        &input.derivation,
    )?;

    let mut hydrology_input = input.hydrology.clone();
    hydrology_input.surface_area_m2 = derived.regional_surface_area_m2;
    hydrology_input.soil_pore_capacity_kg = derived.soil_pore_capacity_kg;
    hydrology_input.infiltration_conductivity_m_s =
        derived.infiltration_conductivity_m_s;
    hydrology_input.groundwater_percolation_conductivity_m_s =
        derived.groundwater_percolation_conductivity_m_s;

    let hydrology = evolve_planetary_hydrology(&hydrology_input)?;
    let mut caveats = derived.caveats.clone();
    caveats.extend(hydrology.caveats.iter().cloned());
    caveats.push(
        "The regional coverage fraction scales the effective hydrology area; incoming water stores must already represent this same region."
            .into(),
    );
    caveats.push(
        "Groundwater capacity and surface-water storage capacity remain caller supplied; only soil pore capacity and transport conductivities are geology-derived."
            .into(),
    );

    Ok(GeologicalHydrologyStepSnapshot {
        body_id: input.structure.body_id.clone(),
        region_id: input.derivation.region_id.clone(),
        derived_parameters: derived,
        hydrology,
        caveats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_structure::{
        PlanetaryBodyArchetype, PlanetaryStructureAssemblySnapshot,
        SurfaceDepositLayerSnapshot, SurfaceDepositRegionSnapshot,
    };
    use crate::planetary_surface_materials::SurfaceMaterialKind;

    fn structure() -> PlanetaryStructureAssemblySnapshot {
        PlanetaryStructureAssemblySnapshot {
            body_id: "test-world".into(),
            archetype: PlanetaryBodyArchetype::SmallBody,
            body_mass_kg: 1.0e20,
            body_radius_m: 1.0e5,
            crust: None,
            interior: None,
            core: None,
            core_mass_kg: 0.0,
            surface_regions: vec![SurfaceDepositRegionSnapshot {
                id: "region-a".into(),
                surface_coverage_fraction: 0.5,
                total_thickness_m: 2.0,
                mass_kg: 1.0e9,
                layers: vec![SurfaceDepositLayerSnapshot {
                    id: "deposit-a".into(),
                    material: SurfaceMaterialKind::UnconsolidatedSediment,
                    thickness_m: 2.0,
                    outer_radius_m: 1.0e5,
                    inner_radius_m: 1.0e5 - 2.0,
                    bulk_density_kg_m3: 1200.0,
                    porosity: 0.4,
                    characteristic_grain_size_m: 1.0e-3,
                    mass_kg: 1.0e9,
                    reference_volatile_mass_fraction: 0.0,
                    composition_basis: "test".into(),
                }],
            }],
            surface_deposit_mass_kg: 1.0e9,
            crust_mass_kg: 0.0,
            mantle_mass_kg: 0.0,
            accounted_solid_mass_kg: 1.0e9,
            unassigned_mass_kg: 1.0e20 - 1.0e9,
            caveats: vec![],
        }
    }

    fn input() -> GeologicalHydrologyStepInput {
        GeologicalHydrologyStepInput {
            structure: structure(),
            derivation: RegionalHydrologyDerivationInput {
                body_id: "test-world".into(),
                region_id: "region-a".into(),
                represented_surface_area_m2: 1.0e6,
                connected_pore_fraction: 0.7,
                permeability_scale: 1.0,
            },
            hydrology: PlanetaryHydrologyInput {
                body_id: "test-world".into(),
                surface_area_m2: 1.0e6,
                timestep_seconds: 100.0,
                surface_liquid_mass_kg: 2.0e8,
                surface_storage_capacity_kg: 1.0e8,
                soil_pore_water_mass_kg: 1.0e7,
                // Deliberately bogus: pipeline must replace it with geology-derived value.
                soil_pore_capacity_kg: 9.0e12,
                groundwater_mass_kg: 1.0e7,
                groundwater_capacity_kg: 1.0e9,
                accumulated_runoff_mass_kg: 0.0,
                infiltration_conductivity_m_s: 0.0,
                groundwater_percolation_conductivity_m_s: 0.0,
            },
        }
    }

    #[test]
    fn pipeline_uses_geology_derived_capacity_and_conductivity() {
        let result = evolve_geological_hydrology(&input()).unwrap();
        assert_eq!(
            result.hydrology.soil_pore_water_mass_before_kg,
            1.0e7
        );
        assert_eq!(
            result.derived_parameters.soil_pore_capacity_kg,
            2.0 * 0.4 * 0.7 * 0.5 * 1.0e6 * 1000.0
        );
        assert!(result.hydrology.infiltrated_mass_kg > 0.0);
        assert!(result.hydrology.mass_conservation_error_kg.abs() < 1.0e-3);
    }

    #[test]
    fn regional_coverage_scales_effective_flow_area() {
        let result = evolve_geological_hydrology(&input()).unwrap();
        assert_eq!(result.derived_parameters.regional_surface_area_m2, 5.0e5);
        assert!(result.hydrology.infiltrated_mass_kg < 2.0e8);
    }

    #[test]
    fn rejects_mismatched_body_or_area() {
        let mut request = input();
        request.hydrology.body_id = "other-world".into();
        assert!(evolve_geological_hydrology(&request).is_err());
        request = input();
        request.hydrology.surface_area_m2 = 2.0e6;
        assert!(evolve_geological_hydrology(&request).is_err());
    }

    #[test]
    fn rejects_existing_soil_water_above_derived_capacity() {
        let mut request = input();
        request.hydrology.soil_pore_water_mass_kg = 3.0e8;
        assert!(evolve_geological_hydrology(&request).is_err());
    }
}
