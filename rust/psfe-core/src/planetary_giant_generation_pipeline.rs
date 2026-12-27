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
use crate::planetary_atmosphere::{
    build_atmospheric_cloud_profile_coupling, AtmosphericCloudProfileCouplingInput,
    AtmosphericCloudProfileCouplingSnapshot,
};
use crate::planetary_radiative_convective_column::{
    evolve_radiative_convective_column, RadiativeConvectiveColumnInput,
    RadiativeConvectiveColumnSnapshot,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantPlanetGenerationPipelineInput {
    pub archetype: PlanetaryBodyArchetype,
    pub structure: UnifiedGiantStructureInput,
    #[serde(default)]
    pub atmosphere_clouds: Option<AtmosphericCloudProfileCouplingInput>,
    #[serde(default)]
    pub atmosphere_radiative: Option<RadiativeConvectiveColumnInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantPlanetGenerationPipelineSnapshot {
    pub body_id: String,
    pub archetype: PlanetaryBodyArchetype,
    pub completed_stages: Vec<String>,
    pub giant_structure: UnifiedGiantStructureSnapshot,
    pub atmosphere_clouds: Option<AtmosphericCloudProfileCouplingSnapshot>,
    pub atmosphere_radiative: Option<RadiativeConvectiveColumnSnapshot>,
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
    let atmosphere_clouds = if let Some(atmosphere_input) = &input.atmosphere_clouds {
        let profile = &atmosphere_input.profile;
        if profile.body_id != giant_structure.body_id {
            return Err("Giant atmospheric profile body ID must match the unified structure.".into());
        }
        let close = |a: f64, b: f64| {
            (a - b).abs() <= 1.0e-8 * a.abs().max(b.abs()).max(1.0)
        };
        if !close(profile.body_mass_kg, giant_structure.total_mass_kg)
            || !close(profile.body_radius_m, giant_structure.physical_radius_m)
        {
            return Err("Giant atmospheric profile mass/radius must match the unified hydrostatic structure.".into());
        }
        let result = build_atmospheric_cloud_profile_coupling(atmosphere_input)?;
        if result.profile.body_id != giant_structure.body_id
            || result.condensation.body_id != giant_structure.body_id
        {
            return Err("Giant atmosphere and cloud-condensation results must match the unified body.".into());
        }
        Some(result)
    } else {
        None
    };

    let atmosphere_radiative = if let Some(radiative_input) = &input.atmosphere_radiative {
        if radiative_input.radiative.body_id != giant_structure.body_id
            || radiative_input.convection.body_id != giant_structure.body_id
        {
            return Err("Giant radiative and convective atmosphere body IDs must match the unified structure.".into());
        }
        if let Some(clouds) = &atmosphere_clouds {
            let surface_temperature = input.atmosphere_clouds.as_ref()
                .map(|value| value.profile.surface_temperature_k)
                .unwrap_or(0.0);
            if (radiative_input.radiative.surface_temperature_k - surface_temperature).abs()
                > 1.0e-5 * surface_temperature.abs().max(1.0)
            {
                return Err("Giant radiative-column surface temperature must match its hydrostatic atmosphere profile.".into());
            }
            let _ = clouds;
        }
        Some(evolve_radiative_convective_column(radiative_input)?)
    } else {
        None
    };

    let export = build_planetary_generation_export(&PlanetaryGenerationExportInput {
        body_id: giant_structure.body_id.clone(),
        body_mass_kg: giant_structure.total_mass_kg,
        body_radius_m: giant_structure.physical_radius_m,
        structure: None,
        giant_structure: Some(giant_structure.clone()),
        atmosphere_profile: atmosphere_clouds.as_ref().map(|value| value.profile.clone()),
        cloud_condensation: atmosphere_clouds.as_ref().map(|value| value.condensation.clone()),
        thermal_column: None,
        volatile_inventory: None,
        volatile_geology: None,
    })?;
    let mut completed_stages = vec![
        "unified-condensed-interior-and-hhe-hydrostatic-solution".into(),
        "mass-radius-and-density-closure-validation".into(),
    ];
    if atmosphere_clouds.is_some() {
        completed_stages.push("giant-hydrostatic-atmosphere-and-cloud-condensation".into());
    }
    if atmosphere_radiative.is_some() {
        completed_stages.push("giant-atmospheric-radiative-transfer-and-convection".into());
    }
    completed_stages.push("shared-static-planetary-passport-export".into());
    let mut caveats = export.caveats.clone();
    if let Some(value) = &atmosphere_clouds { caveats.extend(value.caveats.clone()); }
    if let Some(value) = &atmosphere_radiative { caveats.extend(value.caveats.clone()); }
    Ok(GiantPlanetGenerationPipelineSnapshot {
        body_id: giant_structure.body_id.clone(),
        archetype: input.archetype,
        completed_stages,
        giant_structure,
        atmosphere_clouds,
        atmosphere_radiative,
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
            atmosphere_clouds: None,
            atmosphere_radiative: None,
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
    fn giant_pipeline_exports_matching_hydrostatic_atmosphere_and_cloud_layers() {
        use crate::planetary_atmosphere::{
            AtmosphericCloudProfileCouplingInput, AtmosphericConstituent,
            AtmosphericConstituentFraction, AtmosphericCondensationInput,
            AtmosphericCondensationLayerInput, AtmosphericVerticalLayerInput,
            AtmosphericVerticalProfileInput, CondensableInventoryInput, CondensableSpecies,
        };
        let mut request = input(PlanetaryBodyArchetype::GasGiant);
        let giant = model_unified_giant_structure(&request.structure).unwrap();
        let atmosphere_mass = 1.0e22;
        let gravity = 6.67430e-11 * giant.total_mass_kg / giant.physical_radius_m.powi(2);
        let area = 4.0 * std::f64::consts::PI * giant.physical_radius_m.powi(2);
        let surface_pressure = atmosphere_mass * gravity / area;
        let top_pressure = 0.1 * surface_pressure;
        let bottom_pressure = surface_pressure;
        let layer_mass = area * (bottom_pressure - top_pressure) / gravity;
        let mean_temperature = 120.0;
        let composition = vec![
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Hydrogen, mass_fraction: 0.71 },
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Helium, mass_fraction: 0.29 },
        ];
        request.atmosphere_clouds = Some(AtmosphericCloudProfileCouplingInput {
            profile: AtmosphericVerticalProfileInput {
                body_id: giant.body_id.clone(),
                body_mass_kg: giant.total_mass_kg,
                body_radius_m: giant.physical_radius_m,
                atmosphere_mass_kg: atmosphere_mass,
                surface_temperature_k: mean_temperature,
                layers: vec![AtmosphericVerticalLayerInput {
                    id: "giant-lower-atmosphere".into(),
                    top_pressure_pa: top_pressure,
                    bottom_pressure_pa: bottom_pressure,
                    top_temperature_k: 100.0,
                    bottom_temperature_k: 140.0,
                    composition,
                    cloud_condensate_mass_fraction: 0.0,
                }],
            },
            condensation: AtmosphericCondensationInput {
                body_id: giant.body_id.clone(),
                layers: vec![AtmosphericCondensationLayerInput {
                    id: "giant-lower-atmosphere".into(),
                    pressure_pa: (top_pressure * bottom_pressure).sqrt(),
                    temperature_k: mean_temperature,
                    dry_gas_mass_kg: layer_mass,
                    dry_gas_mean_molecular_mass_kg_per_mol: 2.3e-3,
                    condensables: vec![CondensableInventoryInput {
                        species: CondensableSpecies::Methane,
                        total_mass_kg: 0.0,
                        initial_vapour_mass_kg: 0.0,
                    }],
                }],
            },
        });
        let result = run_giant_planet_generation_pipeline(&request).unwrap();
        assert!(result.atmosphere_clouds.is_some());
        assert!(result.export.atmosphere_profile.is_some());
        assert!(result.export.cloud_condensation.is_some());
        assert!(result.completed_stages.iter().any(|stage| stage.contains("atmosphere-and-cloud")));
    }

    #[test]
    fn terrestrial_archetype_cannot_enter_giant_pipeline() {
        assert!(run_giant_planet_generation_pipeline(&input(PlanetaryBodyArchetype::Terrestrial)).is_err());
    }
}
