//! Unified game-scale assembly of crust, lithosphere, mantle and surface deposits.
//!
//! This module connects independently validated physical models without inventing
//! missing layers. Gas/ice giants remain outside the silicate-crust assembly path.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::f64::consts::PI;

use crate::planetary_crust::{build_planetary_crust_with_surface_offsets, PlanetaryCrustInput, PlanetaryCrustSnapshot};
use crate::planetary_interior::{build_planetary_interior_with_surface_offset, PlanetaryInteriorInput, PlanetaryInteriorSnapshot};
use crate::planetary_core::{build_planetary_core, PlanetaryCoreInput, PlanetaryCoreSnapshot};
use crate::planetary_surface_materials::{surface_material_catalog, SurfaceMaterialKind};

const FOUR_PI: f64 = 4.0 * PI;

fn positive(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value > 0.0 { Ok(()) }
    else { Err(format!("{name} must be finite and positive.")) }
}

fn close(a: f64, b: f64, relative_tolerance: f64) -> bool {
    (a - b).abs() <= relative_tolerance * a.abs().max(b.abs()).max(1.0)
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PlanetaryBodyArchetype {
    Terrestrial,
    Icy,
    DwarfPlanet,
    SmallBody,
    GasGiant,
    IceGiant,
    Unresolved,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceDepositLayerInput {
    pub id: String,
    pub material: SurfaceMaterialKind,
    pub thickness_m: f64,
    pub bulk_density_kg_m3: f64,
    pub porosity: f64,
    pub characteristic_grain_size_m: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceDepositRegionInput {
    pub id: String,
    pub surface_coverage_fraction: f64,
    pub layers: Vec<SurfaceDepositLayerInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryStructureAssemblyInput {
    pub body_id: String,
    pub archetype: PlanetaryBodyArchetype,
    pub body_mass_kg: f64,
    pub body_radius_m: f64,
    pub crust: Option<PlanetaryCrustInput>,
    pub interior: Option<PlanetaryInteriorInput>,
    pub core: Option<PlanetaryCoreInput>,
    pub surface_regions: Vec<SurfaceDepositRegionInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceDepositLayerSnapshot {
    pub id: String,
    pub material: SurfaceMaterialKind,
    pub thickness_m: f64,
    pub outer_radius_m: f64,
    pub inner_radius_m: f64,
    pub bulk_density_kg_m3: f64,
    pub porosity: f64,
    pub characteristic_grain_size_m: f64,
    pub mass_kg: f64,
    pub reference_volatile_mass_fraction: f64,
    pub composition_basis: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceDepositRegionSnapshot {
    pub id: String,
    pub surface_coverage_fraction: f64,
    pub total_thickness_m: f64,
    pub mass_kg: f64,
    pub layers: Vec<SurfaceDepositLayerSnapshot>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryStructureAssemblySnapshot {
    pub body_id: String,
    pub archetype: PlanetaryBodyArchetype,
    pub body_mass_kg: f64,
    pub body_radius_m: f64,
    pub crust: Option<PlanetaryCrustSnapshot>,
    pub interior: Option<PlanetaryInteriorSnapshot>,
    pub core: Option<PlanetaryCoreSnapshot>,
    pub core_mass_kg: f64,
    pub surface_regions: Vec<SurfaceDepositRegionSnapshot>,
    pub surface_deposit_mass_kg: f64,
    pub crust_mass_kg: f64,
    pub mantle_mass_kg: f64,
    pub accounted_solid_mass_kg: f64,
    pub unassigned_mass_kg: f64,
    pub caveats: Vec<String>,
}

/// Assemble validated submodels and enforce shared body identity and mass closure.
pub fn assemble_planetary_structure(
    input: &PlanetaryStructureAssemblyInput,
) -> Result<PlanetaryStructureAssemblySnapshot, String> {
    if input.body_id.trim().is_empty() { return Err("bodyId must not be empty.".into()); }
    positive(input.body_mass_kg, "bodyMassKg")?;
    positive(input.body_radius_m, "bodyRadiusM")?;

    if matches!(input.archetype, PlanetaryBodyArchetype::GasGiant | PlanetaryBodyArchetype::IceGiant)
        && (input.crust.is_some() || input.interior.is_some() || !input.surface_regions.is_empty()) {
        return Err("Gas and ice giants cannot be forced through the silicate crust/mantle assembly; use an envelope/interior model.".into());
    }
    if input.crust.is_none() && input.interior.is_none() && input.surface_regions.is_empty() {
        return Err("At least one explicit crust, interior or surface-deposit model is required.".into());
    }

    let surface_offset_for_region = |region_id: &str, coverage_fraction: f64| -> Result<f64, String> {
        if input.surface_regions.is_empty() { return Ok(0.0); }
        let region = input.surface_regions.iter().find(|item| item.id == region_id)
            .ok_or_else(|| format!("Surface deposits are missing for crust region {region_id}."))?;
        if !close(region.surface_coverage_fraction, coverage_fraction, 1.0e-8) {
            return Err(format!("Surface and crust coverage differ for region {region_id}."));
        }
        Ok(region.layers.iter().map(|layer| layer.thickness_m).sum())
    };

    let crust = if let Some(crust_input) = &input.crust {
        if crust_input.body_id != input.body_id
            || !close(crust_input.body_mass_kg, input.body_mass_kg, 1.0e-10)
            || !close(crust_input.body_radius_m, input.body_radius_m, 1.0e-10) {
            return Err("Crust input body identity, mass and radius must match the assembly.".into());
        }
        if !input.surface_regions.is_empty() && input.surface_regions.len() != crust_input.regions.len() {
            return Err("When crust and surface deposits are combined, their regional partitions must match.".into());
        }
        let offsets = crust_input.regions.iter()
            .map(|region| surface_offset_for_region(&region.id, region.surface_coverage_fraction))
            .collect::<Result<Vec<_>, _>>()?;
        Some(build_planetary_crust_with_surface_offsets(crust_input, &offsets)?)
    } else { None };

    let interior = if let Some(interior_input) = &input.interior {
        if interior_input.body_id != input.body_id
            || !close(interior_input.body_mass_kg, input.body_mass_kg, 1.0e-10)
            || !close(interior_input.body_radius_m, input.body_radius_m, 1.0e-10) {
            return Err("Interior input body identity, mass and radius must match the assembly.".into());
        }
        if let Some(crust_snapshot) = &crust {
            let mean_crust_thickness: f64 = crust_snapshot.regions.iter()
                .map(|region| region.total_thickness_m * region.surface_coverage_fraction).sum();
            if !close(interior_input.crust_thickness_m, mean_crust_thickness, 1.0e-6) {
                return Err("Interior crustThicknessM must match the coverage-weighted mean thickness of the regional crust model.".into());
            }
        } else if interior_input.crust_thickness_m > 0.0 {
            return Err("Interior crust thickness was supplied without a corresponding crust model.".into());
        }
        let mean_surface_offset = input.surface_regions.iter()
            .map(|region| region.layers.iter().map(|layer| layer.thickness_m).sum::<f64>() * region.surface_coverage_fraction)
            .sum::<f64>();
        Some(build_planetary_interior_with_surface_offset(interior_input, mean_surface_offset)?)
    } else { None };

    let core = if let Some(core_input) = &input.core {
        if core_input.body_id != input.body_id
            || !close(core_input.body_mass_kg, input.body_mass_kg, 1.0e-10)
            || !close(core_input.body_radius_m, input.body_radius_m, 1.0e-10) {
            return Err("Core input body identity, mass and radius must match the assembly.".into());
        }
        let interior_snapshot = interior.as_ref()
            .ok_or_else(|| "A core attached to the unified solid-body assembly requires an explicit mantle/interior boundary.".to_string())?;
        let core_outer_radius = interior_snapshot.mantle.last()
            .map(|shell| shell.bottom_radius_m)
            .ok_or_else(|| "A core requires at least one mantle shell to define its outer boundary.".to_string())?;
        Some(build_planetary_core(core_input, core_outer_radius)?)
    } else { None };

    let catalog = surface_material_catalog();
    let mut region_ids = BTreeSet::new();
    let mut coverage = 0.0;
    let mut surface_regions = Vec::with_capacity(input.surface_regions.len());
    let mut surface_mass = 0.0;

    for region in &input.surface_regions {
        if region.id.trim().is_empty() || !region_ids.insert(region.id.clone()) {
            return Err("Surface region IDs must be non-empty and unique.".into());
        }
        if !region.surface_coverage_fraction.is_finite()
            || region.surface_coverage_fraction <= 0.0
            || region.surface_coverage_fraction > 1.0 {
            return Err("Surface region coverage must be finite and in (0, 1].".into());
        }
        if region.layers.is_empty() { return Err(format!("Surface region {} must contain at least one deposit layer.", region.id)); }
        coverage += region.surface_coverage_fraction;
        let mut layer_ids = BTreeSet::new();
        let mut depth = 0.0;
        let mut region_mass = 0.0;
        let mut layers = Vec::with_capacity(region.layers.len());
        for layer in &region.layers {
            if layer.id.trim().is_empty() || !layer_ids.insert(layer.id.clone()) {
                return Err(format!("Surface layer IDs in region {} must be non-empty and unique.", region.id));
            }
            positive(layer.thickness_m, "surfaceLayerThicknessM")?;
            positive(layer.bulk_density_kg_m3, "surfaceBulkDensityKgM3")?;
            positive(layer.characteristic_grain_size_m, "characteristicGrainSizeM")?;
            let definition = catalog.iter().find(|item| item.kind == layer.material)
                .ok_or_else(|| format!("Surface material {:?} is missing from the catalogue.", layer.material))?;
            if !layer.porosity.is_finite()
                || layer.porosity < definition.minimum_porosity
                || layer.porosity > definition.maximum_porosity {
                return Err(format!("Porosity for surface layer {} is outside the selected material's catalogue range.", layer.id));
            }
            if layer.characteristic_grain_size_m < definition.minimum_grain_size_m
                || layer.characteristic_grain_size_m > definition.maximum_grain_size_m {
                return Err(format!("Grain size for surface layer {} is outside the selected material's catalogue range.", layer.id));
            }
            let previous_depth = depth;
            depth += layer.thickness_m;
            if depth >= input.body_radius_m {
                return Err(format!("Surface deposits in region {} extend beyond the body's centre.", region.id));
            }
            let shell_volume = |outer_depth: f64| {
                FOUR_PI / 3.0 * region.surface_coverage_fraction
                    * (input.body_radius_m.powi(3) - (input.body_radius_m - outer_depth).powi(3))
            };
            let layer_volume = shell_volume(depth) - shell_volume(previous_depth);
            let layer_mass = layer_volume * layer.bulk_density_kg_m3;
            region_mass += layer_mass;
            layers.push(SurfaceDepositLayerSnapshot {
                id: layer.id.clone(), material: layer.material, thickness_m: layer.thickness_m,
                outer_radius_m: input.body_radius_m - previous_depth,
                inner_radius_m: input.body_radius_m - depth,
                bulk_density_kg_m3: layer.bulk_density_kg_m3, porosity: layer.porosity,
                characteristic_grain_size_m: layer.characteristic_grain_size_m,
                mass_kg: layer_mass,
                reference_volatile_mass_fraction: definition.reference_volatile_mass_fraction,
                composition_basis: definition.composition_basis.clone(),
            });
        }
        surface_mass += region_mass;
        surface_regions.push(SurfaceDepositRegionSnapshot {
            id: region.id.clone(), surface_coverage_fraction: region.surface_coverage_fraction,
            total_thickness_m: depth, mass_kg: region_mass, layers,
        });
    }
    if !input.surface_regions.is_empty() && !close(coverage, 1.0, 1.0e-8) {
        return Err("Surface deposit region coverage fractions must sum to one.".into());
    }

    let crust_mass = crust.as_ref().map_or(0.0, |value| value.crust_mass_kg);
    let mantle_mass = interior.as_ref().map_or(0.0, |value| value.mantle_mass_kg);
    let core_mass = core.as_ref().map_or(0.0, |value| value.core_mass_kg);
    let accounted = surface_mass + crust_mass + mantle_mass + core_mass;
    if !accounted.is_finite() || accounted >= input.body_mass_kg {
        return Err("Surface deposits, crust and mantle must have a finite combined mass smaller than the body's total mass.".into());
    }

    let mut caveats = vec![
        "This assembly links supplied submodels; it does not generate missing core, volatile-rich, gas-envelope or phase-transition layers.".into(),
        "Surface deposit bulk density is an explicit input; catalogue values are reference guidance and are not silently substituted.".into(),
        "Surface deposits and crust columns share regional offsets; the mantle/interior uses the coverage-weighted mean deposit thickness, so lateral relief remains a reduced-order approximation.".into(),
        "Surface slopes, topography and lateral transport are unresolved.".into(),
        "Unassigned mass is a bookkeeping remainder, not an inferred iron core or any other specific material reservoir.".into(),
    ];
    if let Some(value) = &crust { caveats.extend(value.caveats.clone()); }
    if let Some(value) = &interior { caveats.extend(value.caveats.clone()); }
    if let Some(value) = &core { caveats.extend(value.caveats.clone()); }

    Ok(PlanetaryStructureAssemblySnapshot {
        body_id: input.body_id.clone(), archetype: input.archetype,
        body_mass_kg: input.body_mass_kg, body_radius_m: input.body_radius_m,
        crust, interior, core, core_mass_kg: core_mass, surface_regions, surface_deposit_mass_kg: surface_mass,
        crust_mass_kg: crust_mass, mantle_mass_kg: mantle_mass,
        accounted_solid_mass_kg: accounted, unassigned_mass_kg: input.body_mass_kg - accounted,
        caveats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PlanetaryStructureAssemblyInput {
        PlanetaryStructureAssemblyInput {
            body_id: "test-world".into(),
            archetype: PlanetaryBodyArchetype::SmallBody,
            body_mass_kg: 1.0e20,
            body_radius_m: 200_000.0,
            crust: None,
            interior: None,
            core: None,
            surface_regions: vec![SurfaceDepositRegionInput {
                id: "global-regolith".into(), surface_coverage_fraction: 1.0,
                layers: vec![SurfaceDepositLayerInput {
                    id: "regolith".into(), material: SurfaceMaterialKind::Regolith,
                    thickness_m: 2.0, bulk_density_kg_m3: 1450.0,
                    porosity: 0.4, characteristic_grain_size_m: 1.0e-3,
                }],
            }],
        }
    }

    #[test]
    fn surface_deposit_mass_and_unassigned_mass_close() {
        let result = assemble_planetary_structure(&sample()).unwrap();
        assert!(result.surface_deposit_mass_kg > 0.0);
        assert!(result.unassigned_mass_kg > 0.0);
        assert!((result.accounted_solid_mass_kg + result.unassigned_mass_kg - result.body_mass_kg).abs() < 1.0e6);
    }

    #[test]
    fn surface_layers_expose_contiguous_radial_boundaries() {
        let result = assemble_planetary_structure(&sample()).unwrap();
        let layer = &result.surface_regions[0].layers[0];
        assert!((layer.outer_radius_m - result.body_radius_m).abs() < 1e-8);
        assert!((layer.outer_radius_m - layer.inner_radius_m - layer.thickness_m).abs() < 1e-8);
    }

    #[test]
    fn surface_region_coverage_must_close() {
        let mut input = sample();
        input.surface_regions[0].surface_coverage_fraction = 0.8;
        assert!(assemble_planetary_structure(&input).is_err());
    }

    #[test]
    fn material_catalog_ranges_are_enforced() {
        let mut input = sample();
        input.surface_regions[0].layers[0].porosity = 0.95;
        assert!(assemble_planetary_structure(&input).is_err());
    }

    #[test]
    fn gas_giant_does_not_receive_a_fabricated_silicate_crust() {
        let mut input = sample();
        input.archetype = PlanetaryBodyArchetype::GasGiant;
        assert!(assemble_planetary_structure(&input).is_err());
    }

    #[test]
    fn unassigned_mass_is_not_relabelled_as_a_core() {
        let result = assemble_planetary_structure(&sample()).unwrap();
        assert!(result.unassigned_mass_kg > result.surface_deposit_mass_kg);
    }
}
