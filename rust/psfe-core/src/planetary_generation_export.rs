//! Stable, static export package for generated planetary state.
//!
//! The package joins independently generated geology, atmospheric structure and a
//! representative thermal column. It is a generation artifact for the game to read;
//! it does not advance any of these systems during gameplay.

use serde::{Deserialize, Serialize};

use crate::planetary_atmosphere::{AtmosphericCondensationSnapshot, AtmosphericVerticalProfileSnapshot};
use crate::planetary_atmosphere_calibration::AtmosphericCalibrationSnapshot;
use crate::planetary_structure::PlanetaryStructureAssemblySnapshot;
use crate::planetary_giant_eos::UnifiedGiantStructureSnapshot;
use crate::planetary_thermal_coupling::PlanetaryThermalCouplingSnapshot;
use crate::planetary_volatile_cycle::PlanetaryVolatileBatchSnapshot;
use crate::planetary_volatile_geology_coupling::PlanetaryVolatileGeologyBatchSnapshot;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryGenerationExportInput {
    pub body_id: String,
    pub body_mass_kg: f64,
    pub body_radius_m: f64,
    /// At least one of structure or atmosphere_profile must be supplied.
    pub structure: Option<PlanetaryStructureAssemblySnapshot>,
    /// Unified hydrostatic solid-interior plus H/He-envelope structure for gas/ice giants.
    #[serde(default)]
    pub giant_structure: Option<UnifiedGiantStructureSnapshot>,
    pub atmosphere_profile: Option<AtmosphericVerticalProfileSnapshot>,
    /// Per-layer equilibrium cloud condensate phases and masses for static rendering.
    #[serde(default)]
    pub cloud_condensation: Option<AtmosphericCondensationSnapshot>,
    /// Optional representative final thermal-column state, not a runtime simulation.
    pub thermal_column: Option<PlanetaryThermalCouplingSnapshot>,
    /// Final generation-time volatile inventory; never advanced during gameplay.
    #[serde(default)]
    pub volatile_inventory: Option<PlanetaryVolatileBatchSnapshot>,
    /// Final multi-reservoir volatile ledger across mantle, crust, surface and atmosphere.
    #[serde(default)]
    pub volatile_geology: Option<PlanetaryVolatileGeologyBatchSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryGenerationExportSnapshot {
    pub schema_version: u32,
    pub body_id: String,
    pub body_mass_kg: f64,
    pub body_radius_m: f64,
    pub structure: Option<PlanetaryStructureAssemblySnapshot>,
    /// Unified hydrostatic solid-interior plus H/He-envelope structure for gas/ice giants.
    #[serde(default)]
    pub giant_structure: Option<UnifiedGiantStructureSnapshot>,
    pub atmosphere_profile: Option<AtmosphericVerticalProfileSnapshot>,
    /// Composition-calibrated static radiative/hydrostatic atmospheric column.
    #[serde(default)]
    pub atmosphere_calibration: Option<AtmosphericCalibrationSnapshot>,
    pub cloud_condensation: Option<AtmosphericCondensationSnapshot>,
    pub thermal_column: Option<PlanetaryThermalCouplingSnapshot>,
    pub volatile_inventory: Option<PlanetaryVolatileBatchSnapshot>,
    pub volatile_geology: Option<PlanetaryVolatileGeologyBatchSnapshot>,
    pub caveats: Vec<String>,
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1.0e-8 * a.abs().max(b.abs()).max(1.0)
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

/// Assemble final generation-side descriptors into one versioned, game-readable artifact.
///
/// The component solvers remain independent. This adapter checks shared identity and
/// geometry, then preserves their outputs without inventing missing layers or physics.
pub fn build_planetary_generation_export(
    input: &PlanetaryGenerationExportInput,
) -> Result<PlanetaryGenerationExportSnapshot, String> {
    if input.structure.is_none() && input.giant_structure.is_none() && input.atmosphere_profile.is_none() {
        return Err("At least a solid structure or atmospheric profile is required.".into());
    }

    if input.body_id.trim().is_empty() {
        return Err("Export body ID must not be empty.".into());
    }
    positive(input.body_mass_kg, "bodyMassKg")?;
    positive(input.body_radius_m, "bodyRadiusM")?;
    let body_id = input.body_id.clone();
    let body_mass_kg = input.body_mass_kg;
    let body_radius_m = input.body_radius_m;

    if let Some(structure) = &input.structure {
        if structure.body_id != body_id {
            return Err("Structure body ID must match the planetary export.".into());
        }
        positive(structure.body_mass_kg, "structure.bodyMassKg")?;
        positive(structure.body_radius_m, "structure.bodyRadiusM")?;
        if !close(structure.body_mass_kg, body_mass_kg)
            || !close(structure.body_radius_m, body_radius_m)
        {
            return Err("Structure mass/radius must match the planetary export.".into());
        }
        if !structure.accounted_solid_mass_kg.is_finite()
            || structure.accounted_solid_mass_kg < 0.0
            || !structure.unassigned_mass_kg.is_finite()
            || structure.unassigned_mass_kg < 0.0
            || !close(
                structure.accounted_solid_mass_kg + structure.unassigned_mass_kg,
                structure.body_mass_kg,
            )
        {
            return Err("Structure mass ledger must close to its declared body mass.".into());
        }
    }

    if input.structure.is_some() && input.giant_structure.is_some() {
        return Err("A planetary export cannot contain both a terrestrial solid assembly and a unified giant structure.".into());
    }

    if let Some(giant) = &input.giant_structure {
        if giant.body_id != body_id {
            return Err("Unified giant structure body ID must match the planetary export.".into());
        }
        positive(giant.total_mass_kg, "giantStructure.totalMassKg")?;
        positive(giant.physical_radius_m, "giantStructure.physicalRadiusM")?;
        if !close(giant.total_mass_kg, body_mass_kg) || !close(giant.physical_radius_m, body_radius_m) {
            return Err("Unified giant structure mass/radius must match the planetary export.".into());
        }
        if !giant.mass_conservation_error_kg.is_finite()
            || giant.mass_conservation_error_kg.abs() > giant.total_mass_kg.max(1.0) * 1.0e-10
            || !giant.maximum_relative_density_residual.is_finite()
            || !giant.bulk_density_kg_m3.is_finite()
            || giant.bulk_density_kg_m3 <= 0.0
        {
            return Err("Unified giant structure must have finite diagnostics and a closed mass ledger.".into());
        }
        if !giant.converged {
            return Err("A non-converged giant hydrostatic structure cannot be exported as a final planetary passport.".into());
        }
    }

    if let Some(atmosphere) = &input.atmosphere_profile {
        if atmosphere.body_id != body_id {
            return Err("Structure and atmosphere profile body IDs must match.".into());
        }
        if !atmosphere.atmospheric_mass_kg.is_finite()
            || atmosphere.atmospheric_mass_kg < 0.0
            || !atmosphere.surface_pressure_pa.is_finite()
            || atmosphere.surface_pressure_pa < 0.0
        {
            return Err("Atmospheric mass and surface pressure must be finite and non-negative.".into());
        }
    }

    if let Some(clouds) = &input.cloud_condensation {
        if clouds.body_id != body_id {
            return Err("Cloud-condensation body ID must match the planetary export.".into());
        }
        let atmosphere = input.atmosphere_profile.as_ref()
            .ok_or_else(|| "Cloud condensation requires an atmospheric vertical profile in the final export.".to_string())?;
        if clouds.layers.len() != atmosphere.layers.len()
            || clouds.layers.iter().zip(atmosphere.layers.iter()).any(|(cloud, layer)| cloud.id != layer.id)
        {
            return Err("Cloud-condensation layers must match the exported atmospheric profile by count, ID and order.".into());
        }
        if !clouds.total_condensate_mass_kg.is_finite()
            || clouds.total_condensate_mass_kg < 0.0
            || !clouds.total_latent_energy_change_j.is_finite()
            || clouds.layers.iter().any(|layer| {
                !layer.total_condensate_mass_kg.is_finite()
                    || layer.total_condensate_mass_kg < 0.0
                    || layer.species.iter().any(|species| {
                        !species.condensate_mass_kg.is_finite()
                            || species.condensate_mass_kg < 0.0
                            || !species.final_vapour_mass_kg.is_finite()
                            || species.final_vapour_mass_kg < 0.0
                    })
            })
        {
            return Err("Cloud-condensation masses and latent-energy diagnostics must be finite and non-negative where applicable.".into());
        }
    }

    if let Some(thermal) = &input.thermal_column {
        if thermal.body_id != body_id {
            return Err("Thermal column body ID must match the planetary export.".into());
        }
        if !thermal.energy_closure_error_j_m2.is_finite()
            || !thermal.energy_closure_relative_error.is_finite()
            || !thermal.maximum_stability_ratio.is_finite()
            || thermal.maximum_stability_ratio < 0.0
        {
            return Err("Thermal-column diagnostics must be finite and stability ratio non-negative.".into());
        }
    }

    if let Some(volatile) = &input.volatile_inventory {
        if volatile.body_id != body_id {
            return Err("Volatile inventory body ID must match the planetary export.".into());
        }
        if !volatile.atmospheric_mass_after_kg.is_finite()
            || volatile.atmospheric_mass_after_kg < 0.0
            || !volatile.total_volatile_mass_before_kg.is_finite()
            || !volatile.total_volatile_mass_after_kg.is_finite()
            || !volatile.mass_conservation_error_kg.is_finite()
        {
            return Err("Volatile inventory masses and conservation diagnostics must be finite and non-negative where applicable.".into());
        }
        let scale = volatile.total_volatile_mass_before_kg.abs()
            .max(volatile.total_volatile_mass_after_kg.abs()).max(1.0);
        if volatile.mass_conservation_error_kg.abs() > 1.0e-10 * scale {
            return Err("Volatile inventory mass ledger must close before export.".into());
        }
        let atmosphere = input.atmosphere_profile.as_ref()
            .ok_or_else(|| "A volatile inventory requires an atmospheric profile in the final export.".to_string())?;
        if !close(atmosphere.atmospheric_mass_kg, volatile.atmospheric_mass_after_kg) {
            return Err("Atmospheric profile mass must match the final volatile-batch atmospheric mass.".into());
        }
    }

    if let Some(geology) = &input.volatile_geology {
        if geology.body_id != body_id {
            return Err("Geological volatile inventory body ID must match the planetary export.".into());
        }
        if !geology.total_volatile_mass_before_kg.is_finite()
            || !geology.total_volatile_mass_after_kg.is_finite()
            || !geology.mass_conservation_error_kg.is_finite()
            || !geology.mantle_to_crust_total_kg.is_finite()
            || geology.mantle_to_crust_total_kg < 0.0
            || !geology.crust_to_surface_total_kg.is_finite()
            || geology.crust_to_surface_total_kg < 0.0
        {
            return Err("Geological volatile inventory contains invalid mass or transfer diagnostics.".into());
        }
        let scale = geology.total_volatile_mass_before_kg.abs()
            .max(geology.total_volatile_mass_after_kg.abs()).max(1.0);
        if geology.mass_conservation_error_kg.abs() > 1.0e-10 * scale {
            return Err("Geological volatile mass ledger must close before export.".into());
        }
        let atmosphere = input.atmosphere_profile.as_ref()
            .ok_or_else(|| "A geological volatile inventory requires an atmospheric profile in the final export.".to_string())?;
        if !close(atmosphere.atmospheric_mass_kg, geology.surface_atmosphere_exchange.atmospheric_mass_after_kg) {
            return Err("Atmospheric profile mass must match the final geological volatile-batch atmosphere.".into());
        }
        if let (Some(exported_thermal), Some(geology_thermal)) =
            (&input.thermal_column, &geology.thermal_column)
        {
            if exported_thermal.body_id != geology_thermal.body_id
                || !close(exported_thermal.final_column_energy_j_m2, geology_thermal.final_column_energy_j_m2)
            {
                return Err("Exported thermal column must match the final geological volatile-coupled thermal state.".into());
            }
        }
    }

    let mut caveats = vec![
        "This is a static generation/export artifact. Astral-1 may render the supplied state but does not evolve geology, atmosphere or thermal layers at runtime.".into(),
        "Only supplied component snapshots are exported; absent structure, atmosphere or thermal data are not inferred.".into(),
        "The atmospheric vertical profile includes its own cloud-condensate fractions; cloud appearance remains a rendering concern.".into(),
        "The thermal column is a representative reduced-order column and must not be interpreted as a globally resolved temperature map.".into(),
    ];
    if let Some(value) = &input.structure {
        caveats.extend(value.caveats.clone());
    }
    if let Some(value) = &input.giant_structure {
        caveats.extend(value.caveats.clone());
    }
    if let Some(value) = &input.atmosphere_profile {
        caveats.extend(value.caveats.clone());
    }
    if let Some(value) = &input.cloud_condensation {
        caveats.extend(value.caveats.clone());
    }
    if let Some(value) = &input.thermal_column {
        caveats.extend(value.caveats.clone());
    }
    if let Some(value) = &input.volatile_inventory {
        caveats.extend(value.caveats.clone());
    }
    if let Some(value) = &input.volatile_geology {
        caveats.extend(value.caveats.clone());
    }

    Ok(PlanetaryGenerationExportSnapshot {
        schema_version: 1,
        body_id,
        body_mass_kg,
        body_radius_m,
        structure: input.structure.clone(),
        giant_structure: input.giant_structure.clone(),
        atmosphere_profile: input.atmosphere_profile.clone(),
        atmosphere_calibration: None,
        cloud_condensation: input.cloud_condensation.clone(),
        thermal_column: input.thermal_column.clone(),
        volatile_inventory: input.volatile_inventory.clone(),
        volatile_geology: input.volatile_geology.clone(),
        caveats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_structure::PlanetaryBodyArchetype;
    use crate::planetary_thermal_coupling::ThermalLayerDomain;

    fn structure() -> PlanetaryStructureAssemblySnapshot {
        PlanetaryStructureAssemblySnapshot {
            body_id: "world-a".into(),
            archetype: PlanetaryBodyArchetype::Terrestrial,
            body_mass_kg: 1.0e20,
            body_radius_m: 1.0e6,
            crust: None,
            interior: None,
            core: None,
            core_mass_kg: 0.0,
            surface_regions: vec![],
            surface_deposit_mass_kg: 0.0,
            crust_mass_kg: 0.0,
            mantle_mass_kg: 0.0,
            accounted_solid_mass_kg: 6.0e19,
            unassigned_mass_kg: 4.0e19,
            caveats: vec!["test geology".into()],
        }
    }

    fn atmosphere() -> AtmosphericVerticalProfileSnapshot {
        AtmosphericVerticalProfileSnapshot {
            body_id: "world-a".into(),
            atmosphere_regime: "thin".into(),
            surface_pressure_pa: 8.0e4,
            atmospheric_mass_kg: 1.0e16,
            surface_gravity_m_per_s2: 6.67,
            mean_molecular_mass_kg_per_mol: 0.029,
            total_profile_thickness_m: 8.0e4,
            layers: vec![],
            caveats: vec!["test atmosphere".into()],
        }
    }

    fn thermal() -> PlanetaryThermalCouplingSnapshot {
        PlanetaryThermalCouplingSnapshot {
            body_id: "world-a".into(),
            timestep_seconds: 1.0e6,
            layers: vec![crate::planetary_thermal_coupling::PlanetaryThermalLayerSnapshot {
                id: "surface".into(),
                domain: ThermalLayerDomain::Surface,
                areal_heat_capacity_j_m2_k: 1.0e6,
                temperature_before_k: 280.0,
                temperature_after_k: 281.0,
                conductive_energy_change_j_m2: 0.0,
                external_energy_change_j_m2: 1.0e6,
                net_energy_change_j_m2: 1.0e6,
            }],
            surface_energy_input_j_m2: 1.0e6,
            basal_internal_energy_input_j_m2: 0.0,
            total_external_energy_input_j_m2: 1.0e6,
            initial_column_energy_j_m2: 1.0e8,
            final_column_energy_j_m2: 1.01e8,
            energy_closure_error_j_m2: 0.0,
            energy_closure_relative_error: 0.0,
            maximum_stability_ratio: 0.25,
            caveats: vec![],
        }
    }

    #[test]
    fn packages_solid_structure_and_atmosphere_under_one_body_identity() {
        let result = build_planetary_generation_export(&PlanetaryGenerationExportInput {
            body_id: "world-a".into(),
            body_mass_kg: 1.0e20,
            body_radius_m: 1.0e6,
            structure: Some(structure()),
            giant_structure: None,
            atmosphere_profile: Some(atmosphere()),
            cloud_condensation: None,
            thermal_column: Some(thermal()),
            volatile_inventory: None,
            volatile_geology: None,
        }).unwrap();
        assert_eq!(result.schema_version, 1);
        assert_eq!(result.body_id, "world-a");
        assert!(result.structure.is_some());
        assert!(result.atmosphere_profile.is_some());
        assert!(result.thermal_column.is_some());
        assert!(result.volatile_inventory.is_none());
    }

    #[test]
    fn supports_atmosphere_only_giant_body_export() {
        let result = build_planetary_generation_export(&PlanetaryGenerationExportInput {
            body_id: "world-a".into(),
            body_mass_kg: 1.0e20,
            body_radius_m: 1.0e6,
            structure: None,
            giant_structure: None,
            atmosphere_profile: Some(atmosphere()),
            cloud_condensation: None,
            thermal_column: None,
            volatile_inventory: None,
            volatile_geology: None,
        }).unwrap();
        assert!(result.structure.is_none());
        assert_eq!(result.body_mass_kg, 1.0e20);
    }

    #[test]
    fn rejects_missing_components_and_mismatched_body_ids() {
        assert!(build_planetary_generation_export(&PlanetaryGenerationExportInput {
            body_id: "world-a".into(), body_mass_kg: 1.0e20, body_radius_m: 1.0e6,
            structure: None,
            giant_structure: None, atmosphere_profile: None, cloud_condensation: None, thermal_column: None, volatile_inventory: None, volatile_geology: None,
        }).is_err());

        let mut profile = atmosphere();
        profile.body_id = "other".into();
        assert!(build_planetary_generation_export(&PlanetaryGenerationExportInput {
            body_id: "world-a".into(), body_mass_kg: 1.0e20, body_radius_m: 1.0e6,
            structure: Some(structure()),
            giant_structure: None,
            atmosphere_profile: Some(profile),
            cloud_condensation: None,
            thermal_column: None,
            volatile_inventory: None,
            volatile_geology: None,
        }).is_err());
    }

    #[test]
    fn rejects_export_geometry_mismatch_and_open_structure_mass_ledger() {
        assert!(build_planetary_generation_export(&PlanetaryGenerationExportInput {
            body_id: "world-a".into(),
            body_mass_kg: 1.0e20,
            body_radius_m: 2.0e6,
            structure: Some(structure()),
            giant_structure: None,
            atmosphere_profile: None,
            cloud_condensation: None,
            thermal_column: None,
            volatile_inventory: None,
            volatile_geology: None,
        }).is_err());

        let mut solid = structure();
        solid.unassigned_mass_kg = 1.0;
        assert!(build_planetary_generation_export(&PlanetaryGenerationExportInput {
            body_id: "world-a".into(), body_mass_kg: 1.0e20, body_radius_m: 1.0e6,
            structure: Some(solid),
            giant_structure: None,
            atmosphere_profile: None,
            cloud_condensation: None,
            thermal_column: None,
            volatile_inventory: None,
            volatile_geology: None,
        }).is_err());
    }

    #[test]
    fn rejects_thermal_snapshot_for_another_body() {
        let mut column = thermal();
        column.body_id = "other".into();
        assert!(build_planetary_generation_export(&PlanetaryGenerationExportInput {
            body_id: "world-a".into(), body_mass_kg: 1.0e20, body_radius_m: 1.0e6,
            structure: Some(structure()),
            giant_structure: None,
            atmosphere_profile: None,
            cloud_condensation: None,
            thermal_column: Some(column),
            volatile_inventory: None,
            volatile_geology: None,
        }).is_err());
    }
}
