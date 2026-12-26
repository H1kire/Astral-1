//! Generation-time assembly and export of gas/ice giant internal structure.
 //!
 //! Unlike terrestrial bodies, giants are not routed through a fabricated silicate
 //! crust/mantle assembly. Their condensed interior and H/He envelope are solved
 //! together by the unified hydrostatic model and exported in the shared passport.

use serde::{Deserialize, Serialize};

use crate::planetary_giant_eos::{
    model_unified_giant_structure, UnifiedGiantStructureInput, UnifiedGiantStructureSnapshot,
};
use crate::planetary_generation_export::{
    build_planetary_generation_export, PlanetaryGenerationExportInput,
    PlanetaryGenerationExportSnapshot,
};
use crate::planetary_structure::PlanetaryBodyArchetype;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantPlanetGenerationPipelineInput {
    pub archetype: PlanetaryBodyArchetype,
    pub structure: UnifiedGiantStructureInput,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantPlanetGenerationPipelineSnapshot {
    pub body_id: String,
    pub archetype: PlanetaryBodyArchetype,
    pub completed_stages: Vec<String>,
    pub giant_structure: UnifiedGiantStructureSnapshot,
    pub export: PlanetaryGenerationExportSnapshot,
    pub caveats: Vec<String>,
}

/// Generate a static gas/ice giant passport from one coupled hydrostatic interior model.
pub fn run_giant_planet_generation_pipeline(
    input: &GiantPlanetGenerationPipelineInput,
) -> Result<GiantPlanetGenerationPipelineSnapshot, String> {
    if !matches!(input.archetype, PlanetaryBodyArchetype::GasGiant | PlanetaryBodyArchetype::IceGiant) {
        return Err("Unified giant generation requires the gas-giant or ice-giant archetype.".into());
    }
    let giant_structure = model_unified_giant_structure(&input.structure)?;
    if !giant_structure.converged {
        return Err(format!(
            "Giant hydrostatic structure did not converge; maximum relative density residual is {:.3e}.",
            giant_structure.maximum_relative_density_residual,
        ));
    }
    let export = build_planetary_generation_export(&PlanetaryGenerationExportInput {
        body_id: giant_structure.body_id.clone(),
        body_mass_kg: giant_structure.total_mass_kg,
        body_radius_m: giant_structure.physical_radius_m,
        structure: None,
        giant_structure: Some(giant_structure.clone()),
        atmosphere_profile: None,
        cloud_condensation: None,
        thermal_column: None,
        volatile_inventory: None,
        volatile_geology: None,
    })?;
    let caveats = export.caveats.clone();
    Ok(GiantPlanetGenerationPipelineSnapshot {
        body_id: giant_structure.body_id.clone(),
        archetype: input.archetype,
        completed_stages: vec![
            "unified-condensed-interior-and-hhe-hydrostatic-solution".into(),
            "mass-radius-and-density-closure-validation".into(),
            "shared-static-planetary-passport-export".into(),
        ],
        giant_structure,
        export,
        caveats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_physics::SolidCompositionFractions;
    use crate::planetary_giant_eos::HydrogenHeliumComposition;

    fn input(archetype: PlanetaryBodyArchetype) -> GiantPlanetGenerationPipelineInput {
        GiantPlanetGenerationPipelineInput {
            archetype,
            structure: UnifiedGiantStructureInput {
                body_id: "giant-a".into(),
                total_mass_kg: 1.0e26,
                solid_composition: SolidCompositionFractions {
                    iron: 0.25, silicates: 0.45, water_ice: 0.22, carbonaceous: 0.08,
                },
                envelope_mass_fraction: 0.75,
                envelope_composition: HydrogenHeliumComposition {
                    hydrogen_mass_fraction: 0.71,
                    helium_mass_fraction: 0.27,
                    heavy_element_mass_fraction: 0.02,
                },
                equilibrium_temperature_k: 140.0,
                intrinsic_temperature_k: Some(800.0),
                photospheric_pressure_pa: Some(1.0e5),
                gas_adiabatic_gradient: Some(0.28),
                solid_geothermal_gradient_k_per_m: None,
                radial_shell_count_per_layer: Some(12),
                maximum_iterations: Some(60),
            },
        }
    }

    #[test]
    fn gas_giant_pipeline_exports_unified_mass_closed_structure() {
        let result = run_giant_planet_generation_pipeline(&input(PlanetaryBodyArchetype::GasGiant)).unwrap();
        assert_eq!(result.export.body_id, result.body_id);
        assert!(result.export.structure.is_none());
        let exported = result.export.giant_structure.as_ref().unwrap();
        assert!(exported.converged);
        assert!(exported.mass_conservation_error_kg.abs() / exported.total_mass_kg < 1.0e-12);
        assert_eq!(exported.radial_profile.len(), result.giant_structure.radial_profile.len());
        assert_eq!(result.completed_stages.len(), 3);
    }

    #[test]
    fn ice_giant_uses_the_same_coupled_solver_and_export_contract() {
        let result = run_giant_planet_generation_pipeline(&input(PlanetaryBodyArchetype::IceGiant)).unwrap();
        assert_eq!(result.archetype, PlanetaryBodyArchetype::IceGiant);
        assert!(result.export.giant_structure.is_some());
    }

    #[test]
    fn terrestrial_archetype_cannot_enter_giant_pipeline() {
        assert!(run_giant_planet_generation_pipeline(&input(PlanetaryBodyArchetype::Terrestrial)).is_err());
    }
}
