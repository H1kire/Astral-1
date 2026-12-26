//! End-to-end static planetary generation pipeline.
//!
//! This orchestrator joins the validated component models in dependency order:
//! solid structure -> volatile/geology exchange -> hydrostatic atmosphere/clouds ->
//! representative thermal column -> one immutable game export. It is generation-only;
//! Astral-1 does not evolve these layers at runtime.

use serde::{Deserialize, Serialize};

use crate::planetary_atmosphere::{
    build_atmospheric_cloud_profile_coupling, AtmosphericCloudProfileCouplingInput,
    AtmosphericCloudProfileCouplingSnapshot,
};
use crate::planetary_generation_export::{
    build_planetary_generation_export, PlanetaryGenerationExportSnapshot,
};
use crate::planetary_radiative_convective_column::{
    evolve_radiative_convective_column, RadiativeConvectiveColumnInput,
    RadiativeConvectiveColumnSnapshot,
};
use crate::planetary_structure::{
    assemble_planetary_structure, PlanetaryStructureAssemblyInput,
    PlanetaryStructureAssemblySnapshot,
};
use crate::planetary_thermal_coupling::{
    evolve_planetary_thermal_coupling, PlanetaryThermalCouplingInput,
    PlanetaryThermalCouplingSnapshot,
};
use crate::planetary_volatile_geology_coupling::{
    evolve_planetary_volatile_geology_batch, PlanetaryVolatileGeologyBatchInput,
    PlanetaryVolatileGeologyBatchSnapshot,
};

const G: f64 = 6.67430e-11;
const REL_TOL: f64 = 1.0e-8;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryGenerationPipelineInput {
    /// Source parameters for the unified crust/interior/core/surface assembly.
    pub structure: PlanetaryStructureAssemblyInput,
    /// Optional generation-time multi-species volatile transfer through geology.
    /// The pipeline replaces its structure with the freshly assembled snapshot.
    pub volatile_geology: Option<PlanetaryVolatileGeologyBatchInput>,
    /// Optional hydrostatic atmosphere profile plus equilibrium cloud condensates.
    pub atmosphere_clouds: Option<AtmosphericCloudProfileCouplingInput>,
    /// Optional radiative-transfer plus dry-convection atmospheric column.
    /// Its net surface flux is combined with geological/cloud latent heat before
    /// the single final solid thermal-column step.
    pub atmosphere_radiative: Option<RadiativeConvectiveColumnInput>,
    /// Optional standalone thermal column. If volatile geology is enabled, its
    /// thermal input may be supplied here or inside volatileGeology, but not both.
    pub thermal_column: Option<PlanetaryThermalCouplingInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryGenerationPipelineSnapshot {
    pub body_id: String,
    pub completed_stages: Vec<String>,
    pub structure: PlanetaryStructureAssemblySnapshot,
    pub volatile_geology: Option<PlanetaryVolatileGeologyBatchSnapshot>,
    pub atmosphere_clouds: Option<AtmosphericCloudProfileCouplingSnapshot>,
    pub atmosphere_radiative: Option<RadiativeConvectiveColumnSnapshot>,
    pub thermal_column: Option<PlanetaryThermalCouplingSnapshot>,
    pub export: PlanetaryGenerationExportSnapshot,
    pub caveats: Vec<String>,
}

fn close(a: f64, b: f64, tolerance: f64) -> bool {
    (a - b).abs() <= tolerance * a.abs().max(b.abs()).max(1.0)
}

/// Run all supplied planetary generation components in a deterministic dependency order.
///
/// The solid-structure assembly is required; atmosphere, volatile geology and thermal
/// coupling are optional. When a component is supplied, shared IDs, geometry,
/// atmospheric mass and thermal hand-offs are checked before the final export is built.
pub fn run_planetary_generation_pipeline(
    input: &PlanetaryGenerationPipelineInput,
) -> Result<PlanetaryGenerationPipelineSnapshot, String> {
    let structure = assemble_planetary_structure(&input.structure)?;
    let body_id = structure.body_id.clone();
    let body_mass_kg = structure.body_mass_kg;
    let body_radius_m = structure.body_radius_m;
    let surface_area_m2 = 4.0 * std::f64::consts::PI * body_radius_m.powi(2);
    let surface_gravity_m_s2 = G * body_mass_kg / body_radius_m.powi(2);

    let mut completed_stages = vec!["solid-structure-assembly".to_string()];
    let mut volatile_geology = None;
    let mut thermal_request = input.thermal_column.clone();

    if let Some(geology_input) = &input.volatile_geology {
        if thermal_request.is_some() && geology_input.thermal_column.is_some() {
            return Err("Thermal column was supplied both at pipeline level and inside volatile geology.".into());
        }
        if thermal_request.is_none() {
            thermal_request = geology_input.thermal_column.clone();
        }
        let mut geology_request = geology_input.clone();
        geology_request.structure = structure.clone();
        // Thermal evolution is deferred until after cloud condensation so every
        // generation-time latent-heat source is applied once in a single column step.
        geology_request.thermal_column = None;
        if !close(geology_request.surface_area_m2, surface_area_m2, REL_TOL) {
            return Err("Volatile-geology surface area must match the assembled body's full spherical surface area.".into());
        }
        if !close(geology_request.surface_gravity_m_per_s2, surface_gravity_m_s2, REL_TOL) {
            return Err("Volatile-geology surface gravity must match the assembled body's mass and radius.".into());
        }
        let result = evolve_planetary_volatile_geology_batch(&geology_request)?;
        if result.body_id != body_id {
            return Err("Volatile-geology result body ID differs from the assembled body.".into());
        }
        completed_stages.push("multi-species-volatile-geology-transfer".into());
        volatile_geology = Some(result);
    }

    let mut atmosphere_clouds = None;
    if let Some(atmosphere_input) = &input.atmosphere_clouds {
        let profile = &atmosphere_input.profile;
        if profile.body_id != body_id {
            return Err("Atmospheric profile body ID must match the assembled body.".into());
        }
        if !close(profile.body_mass_kg, body_mass_kg, REL_TOL)
            || !close(profile.body_radius_m, body_radius_m, REL_TOL)
        {
            return Err("Atmospheric profile mass and radius must match the assembled body.".into());
        }
        if let Some(geology) = &volatile_geology {
            let final_atmosphere_mass = geology.surface_atmosphere_exchange.atmospheric_mass_after_kg;
            if !close(profile.atmosphere_mass_kg, final_atmosphere_mass, REL_TOL) {
                return Err("Hydrostatic atmospheric mass must equal the post-geology volatile-exchange atmospheric mass.".into());
            }
            let geology_temperature = input.volatile_geology
                .as_ref()
                .map(|value| value.surface_temperature_k)
                .ok_or_else(|| "Volatile-geology input disappeared during pipeline assembly.".to_string())?;
            if !close(profile.surface_temperature_k, geology_temperature, REL_TOL) {
                return Err("Atmospheric profile surface temperature must match the volatile-geology surface temperature.".into());
            }
        }
        let result = build_atmospheric_cloud_profile_coupling(atmosphere_input)?;
        if result.profile.body_id != body_id || result.condensation.body_id != body_id {
            return Err("Atmosphere and cloud-condensation results must match the assembled body.".into());
        }
        completed_stages.push("hydrostatic-atmosphere-and-cloud-condensation".into());
        atmosphere_clouds = Some(result);
    }

    let atmosphere_radiative = if let Some(radiative_input) = &input.atmosphere_radiative {
        if radiative_input.radiative.body_id != body_id
            || radiative_input.convection.body_id != body_id
        {
            return Err("Radiative and convective atmospheric column body IDs must match the assembled body.".into());
        }
        if let Some(clouds) = &input.atmosphere_clouds {
            if !close(radiative_input.radiative.surface_temperature_k, clouds.profile.surface_temperature_k, 1.0e-5) {
                return Err("Radiative-column surface temperature must match the hydrostatic atmosphere profile.".into());
            }
        }
        let result = evolve_radiative_convective_column(radiative_input)?;
        completed_stages.push("atmospheric-radiative-transfer-and-convection".into());
        Some(result)
    } else {
        None
    };

    let thermal_column = if let Some(mut thermal_input) = thermal_request {
        if thermal_input.body_id != body_id {
            return Err("Thermal-column body ID must match the assembled body.".into());
        }
        if let Some(radiative) = &atmosphere_radiative {
            let radiative_input = input.atmosphere_radiative.as_ref()
                .ok_or_else(|| "Atmospheric radiative input disappeared during pipeline assembly.".to_string())?;
            if !close(thermal_input.timestep_seconds, radiative_input.radiative.timestep_seconds, REL_TOL) {
                return Err("Atmospheric radiative and solid thermal timesteps must match.".into());
            }
            let surface = thermal_input.layers.first()
                .ok_or_else(|| "Thermal column requires a surface layer for atmospheric radiative coupling.".to_string())?;
            let surface_capacity = surface.thickness_m * surface.density_kg_m3 * surface.specific_heat_j_kg_k;
            if !close(surface_capacity, radiative_input.radiative.surface_heat_capacity_j_m2_k, 1.0e-6)
                || !close(surface.temperature_k, radiative_input.radiative.surface_temperature_k, 1.0e-6)
            {
                return Err("Atmospheric radiative and solid thermal surface temperature/heat capacity must match.".into());
            }
            thermal_input.surface_net_heat_flux_w_m2 += radiative.radiative.surface_net_radiative_flux_w_m2;
        }
        if let Some(geology_input) = &input.volatile_geology {
            if !close(thermal_input.timestep_seconds, geology_input.timestep_seconds, REL_TOL) {
                return Err("Thermal and volatile-geology timesteps must match.".into());
            }
            let thermal_surface = thermal_input.layers.first()
                .ok_or_else(|| "Thermal column requires a surface layer when volatile geology is coupled.".to_string())?;
            if !close(thermal_surface.temperature_k, geology_input.surface_temperature_k, 1.0e-5) {
                return Err("Thermal surface temperature must match the volatile-geology surface temperature.".into());
            }
            if let Some(geology) = &volatile_geology {
                if let Some(latent_flux) = geology.latent_surface_heat_flux_w_m2 {
                    thermal_input.surface_net_heat_flux_w_m2 += latent_flux;
                }
            }
        }
        if let Some(clouds) = &atmosphere_clouds {
            if !thermal_input.timestep_seconds.is_finite() || thermal_input.timestep_seconds <= 0.0 {
                return Err("Thermal timestep must be finite and positive for cloud latent-heat coupling.".into());
            }
            thermal_input.surface_net_heat_flux_w_m2 += clouds.condensation.total_latent_energy_change_j
                / (surface_area_m2 * thermal_input.timestep_seconds);
        }
        if let Some(profile) = &atmosphere_clouds {
            let surface_layer = thermal_input.layers.first()
                .ok_or_else(|| "Thermal column requires a surface layer when atmosphere coupling is enabled.".to_string())?;
            if !close(surface_layer.temperature_k, profile.profile.layers.first()
                .map(|layer| layer.bottom_temperature_k)
                .unwrap_or(surface_layer.temperature_k), 1.0e-5)
            {
                return Err("Thermal surface temperature must match the bottom atmospheric-profile temperature.".into());
            }
        }
        let result = evolve_planetary_thermal_coupling(&thermal_input)?;
        completed_stages.push("combined-volatile-and-cloud-latent-heat-thermal-coupling".into());
        Some(result)
    } else {
        None
    };

    let volatile_inventory = volatile_geology.as_ref()
        .map(|result| result.surface_atmosphere_exchange.clone());
    let export = build_planetary_generation_export(
        &crate::planetary_generation_export::PlanetaryGenerationExportInput {
            body_id: body_id.clone(),
            body_mass_kg,
            body_radius_m,
            structure: Some(structure.clone()),
            giant_structure: None,
            atmosphere_profile: atmosphere_clouds.as_ref().map(|value| value.profile.clone()),
            cloud_condensation: atmosphere_clouds.as_ref().map(|value| value.condensation.clone()),
            thermal_column: thermal_column.clone(),
            volatile_inventory,
            volatile_geology: volatile_geology.clone(),
        },
    )?;
    completed_stages.push("static-planet-generation-export".into());

    let mut caveats = structure.caveats.clone();
    if let Some(value) = &volatile_geology { caveats.extend(value.caveats.clone()); }
    if let Some(value) = &atmosphere_clouds { caveats.extend(value.caveats.clone()); }
    if let Some(value) = &atmosphere_radiative { caveats.extend(value.caveats.clone()); }
    if let Some(value) = &thermal_column { caveats.extend(value.caveats.clone()); }
    caveats.extend(export.caveats.clone());
    caveats.push(
        "The pipeline is executed during procedural generation. Its output is a static planetary passport; no atmospheric, cloud, geological or thermal evolution is run by Astral-1 gameplay.".into(),
    );

    Ok(PlanetaryGenerationPipelineSnapshot {
        body_id,
        completed_stages,
        structure,
        volatile_geology,
        atmosphere_clouds,
        atmosphere_radiative,
        thermal_column,
        export,
        caveats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_crust::{CrustLayerInput, CrustRegionInput, PlanetaryCrustInput};
    use crate::planetary_materials::RockType;
    use crate::planetary_structure::{
        PlanetaryBodyArchetype, SurfaceDepositLayerInput, SurfaceDepositRegionInput,
    };
    use crate::planetary_surface_materials::SurfaceMaterialKind;

    fn sample() -> PlanetaryGenerationPipelineInput {
        PlanetaryGenerationPipelineInput {
            structure: PlanetaryStructureAssemblyInput {
                body_id: "pipeline-world".into(),
                archetype: PlanetaryBodyArchetype::SmallBody,
                body_mass_kg: 1.0e20,
                body_radius_m: 2.0e5,
                crust: None,
                interior: None,
                core: None,
                surface_regions: vec![SurfaceDepositRegionInput {
                    id: "global-regolith".into(),
                    surface_coverage_fraction: 1.0,
                    layers: vec![SurfaceDepositLayerInput {
                        id: "regolith".into(),
                        material: SurfaceMaterialKind::Regolith,
                        thickness_m: 2.0,
                        bulk_density_kg_m3: 1450.0,
                        porosity: 0.4,
                        characteristic_grain_size_m: 1.0e-3,
                    }],
                }],
            },
            volatile_geology: None,
            atmosphere_clouds: None,
            atmosphere_radiative: None,
            thermal_column: None,
        }
    }

    #[test]
    fn assembles_structure_and_emits_one_static_export_in_dependency_order() {
        let result = run_planetary_generation_pipeline(&sample()).unwrap();
        assert_eq!(result.body_id, "pipeline-world");
        assert_eq!(
            result.completed_stages,
            vec!["solid-structure-assembly", "static-planet-generation-export"]
        );
        assert_eq!(result.export.body_id, result.body_id);
        assert_eq!(result.export.structure.as_ref().unwrap(), &result.structure);
        assert!(result.export.atmosphere_profile.is_none());
        assert!(result.export.thermal_column.is_none());
        assert!(result.caveats.iter().any(|item| item.contains("static planetary passport")));
    }

    #[test]
    fn assembles_explicit_regional_crust_into_static_planet_passport() {
        let mut request = sample();
        request.structure.surface_regions.clear();
        request.structure.crust = Some(PlanetaryCrustInput {
            body_id: "pipeline-world".into(),
            body_mass_kg: 1.0e20,
            body_radius_m: 2.0e5,
            regions: vec![CrustRegionInput {
                id: "global-basaltic-crust".into(),
                surface_coverage_fraction: 1.0,
                layers: vec![CrustLayerInput {
                    id: "basaltic-crust".into(),
                    rock: RockType::Basalt,
                    thickness_m: 1_000.0,
                    porosity: 0.02,
                    top_temperature_k: 200.0,
                    bottom_temperature_k: 400.0,
                }],
            }],
        });

        // Couple a one-layer hydrostatic atmosphere and water-cloud equilibrium
        // to the same body so the static export exercises crust + atmosphere together.
        let body_mass_kg: f64 = 1.0e20;
        let body_radius_m: f64 = 2.0e5;
        let atmosphere_mass_kg: f64 = 1.0e15;
        let gravity = 6.67430e-11 * body_mass_kg / body_radius_m.powi(2);
        let area = 4.0 * std::f64::consts::PI * body_radius_m.powi(2);
        let surface_pressure_pa = atmosphere_mass_kg * gravity / area;
        let top_pressure_pa = surface_pressure_pa * 0.3;
        let hydrostatic_layer_mass = area * (surface_pressure_pa - top_pressure_pa) / gravity;
        let condensable_mass = hydrostatic_layer_mass * 0.1;
        request.atmosphere_clouds = Some(AtmosphericCloudProfileCouplingInput {
            profile: crate::planetary_atmosphere::AtmosphericVerticalProfileInput {
                body_id: "pipeline-world".into(),
                body_mass_kg,
                body_radius_m,
                atmosphere_mass_kg,
                surface_temperature_k: 200.0,
                layers: vec![crate::planetary_atmosphere::AtmosphericVerticalLayerInput {
                    id: "lower-atmosphere".into(),
                    top_pressure_pa,
                    bottom_pressure_pa: surface_pressure_pa,
                    top_temperature_k: 180.0,
                    bottom_temperature_k: 200.0,
                    composition: vec![
                        crate::planetary_atmosphere::AtmosphericConstituentFraction {
                            constituent: crate::planetary_atmosphere::AtmosphericConstituent::Nitrogen,
                            mass_fraction: 0.8,
                        },
                        crate::planetary_atmosphere::AtmosphericConstituentFraction {
                            constituent: crate::planetary_atmosphere::AtmosphericConstituent::WaterVapour,
                            mass_fraction: 0.2,
                        },
                    ],
                    cloud_condensate_mass_fraction: 0.0,
                }],
            },
            condensation: crate::planetary_atmosphere::AtmosphericCondensationInput {
                body_id: "pipeline-world".into(),
                layers: vec![crate::planetary_atmosphere::AtmosphericCondensationLayerInput {
                    id: "lower-atmosphere".into(),
                    pressure_pa: (top_pressure_pa * surface_pressure_pa).sqrt(),
                    temperature_k: 190.0,
                    dry_gas_mass_kg: hydrostatic_layer_mass - condensable_mass,
                    dry_gas_mean_molecular_mass_kg_per_mol: 0.029,
                    condensables: vec![crate::planetary_atmosphere::CondensableInventoryInput {
                        species: crate::planetary_atmosphere::CondensableSpecies::Water,
                        total_mass_kg: condensable_mass,
                        initial_vapour_mass_kg: condensable_mass * 0.5,
                    }],
                }],
            },
        });

        let result = run_planetary_generation_pipeline(&request).unwrap();
        let crust = result.structure.crust.as_ref().expect("explicit crust must be assembled");
        assert_eq!(crust.body_id, result.body_id);
        assert_eq!(crust.regions.len(), 1);
        assert_eq!(crust.regions[0].layers.len(), 1);
        assert!(crust.crust_mass_kg > 0.0);
        assert!(crust.crust_mass_kg < result.structure.body_mass_kg);
        assert!(result.structure.unassigned_mass_kg > 0.0);
        let exported = result.export.structure.as_ref().expect("static export must include the assembled structure");
        assert_eq!(exported.crust.as_ref(), Some(crust));
        assert!((exported.accounted_solid_mass_kg + exported.unassigned_mass_kg
            - exported.body_mass_kg).abs() <= exported.body_mass_kg * 1.0e-10);
        let atmosphere = result.atmosphere_clouds.as_ref().expect("atmosphere/cloud coupling must be resolved");
        assert_eq!(atmosphere.profile.body_id, result.body_id);
        assert_eq!(atmosphere.profile.layers.len(), 1);
        assert_eq!(atmosphere.condensation.layers.len(), 1);
        assert!(atmosphere.profile.surface_pressure_pa > 0.0);
        assert!(result.export.atmosphere_profile.is_some());
        assert!(result.export.cloud_condensation.is_some());
    }

    #[test]
    fn rejects_atmosphere_that_does_not_match_assembled_body() {
        let mut request = sample();
        request.atmosphere_clouds = Some(AtmosphericCloudProfileCouplingInput {
            profile: crate::planetary_atmosphere::AtmosphericVerticalProfileInput {
                body_id: "other-body".into(),
                body_mass_kg: 1.0e20,
                body_radius_m: 2.0e5,
                atmosphere_mass_kg: 0.0,
                surface_temperature_k: 200.0,
                layers: vec![],
            },
            condensation: crate::planetary_atmosphere::AtmosphericCondensationInput {
                body_id: "other-body".into(),
                layers: vec![],
            },
        });
        assert!(run_planetary_generation_pipeline(&request).is_err());
    }

    #[test]
    fn rejects_double_thermal_column_supply() {
        let mut request = sample();
        request.thermal_column = Some(PlanetaryThermalCouplingInput {
            body_id: "pipeline-world".into(),
            timestep_seconds: 1.0,
            surface_net_heat_flux_w_m2: 0.0,
            basal_internal_heat_flux_w_m2: 0.0,
            layers: vec![],
        });
        let mut geology = crate::planetary_volatile_geology_coupling::PlanetaryVolatileGeologyBatchInput {
            structure: run_planetary_generation_pipeline(&sample()).unwrap().structure,
            surface_area_m2: 1.0,
            surface_gravity_m_per_s2: 1.0,
            surface_temperature_k: 200.0,
            atmospheric_mass_kg: 0.0,
            timestep_seconds: 1.0,
            mantle_to_crust_fraction_per_step: 0.0,
            crust_to_surface_fraction_per_step: 0.0,
            inventories: vec![],
            thermal_column: Some(PlanetaryThermalCouplingInput {
                body_id: "pipeline-world".into(),
                timestep_seconds: 1.0,
                surface_net_heat_flux_w_m2: 0.0,
                basal_internal_heat_flux_w_m2: 0.0,
                layers: vec![],
            }),
        };
        geology.structure.body_id = "pipeline-world".into();
        request.volatile_geology = Some(geology);
        assert!(run_planetary_generation_pipeline(&request).is_err());
    }
}
