//! Derive game-scale hydrology parameters from an assembled regional planetary structure.
//!
//! Pore capacity follows represented layer volume and porosity. Hydraulic conductivity
//! uses a bounded Kozeny-Carman-style grain/porosity proxy with material modifiers.
//! These are tunable gameplay estimates, not measured permeability or a soil solver.

use serde::{Deserialize, Serialize};

use crate::planetary_structure::PlanetaryStructureAssemblySnapshot;
use crate::planetary_surface_materials::SurfaceMaterialKind;

const WATER_DENSITY_KG_M3: f64 = 1000.0;
const WATER_DYNAMIC_VISCOSITY_PA_S: f64 = 1.0e-3;
const MIN_CONDUCTIVITY_M_S: f64 = 1.0e-12;
const MAX_CONDUCTIVITY_M_S: f64 = 1.0e-3;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RegionalHydrologyDerivationInput {
    pub body_id: String,
    pub region_id: String,
    /// Total area represented by the region, in m² (before coverage weighting).
    pub represented_surface_area_m2: f64,
    /// Fraction of pore volume treated as hydrologically accessible.
    /// Values below one account for isolated pores and incomplete connectivity.
    pub connected_pore_fraction: f64,
    /// Optional global tuning multiplier for the permeability proxy.
    pub permeability_scale: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RegionalHydrologyParameters {
    pub body_id: String,
    pub region_id: String,
    pub represented_surface_area_m2: f64,
    pub regional_surface_area_m2: f64,
    pub soil_pore_capacity_kg: f64,
    pub infiltration_conductivity_m_s: f64,
    pub groundwater_percolation_conductivity_m_s: f64,
    pub effective_profile_thickness_m: f64,
    pub effective_porosity: f64,
    pub layer_count: usize,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RegionalHydrologyDerivationRequest {
    pub structure: PlanetaryStructureAssemblySnapshot,
    pub parameters: RegionalHydrologyDerivationInput,
}

#[derive(Debug, Clone, Copy)]
struct HydraulicLayer {
    thickness_m: f64,
    porosity: f64,
    grain_size_m: f64,
    material_factor: f64,
    connected_factor: f64,
}

fn validate_positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

fn validate_fraction(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(format!("{name} must be in [0, 1]."));
    }
    Ok(())
}

fn validate_layer_geometry(
    thickness_m: f64,
    porosity: f64,
    grain_size_m: Option<f64>,
    label: &str,
) -> Result<(), String> {
    if !thickness_m.is_finite() || thickness_m <= 0.0 {
        return Err(format!("{label} thickness must be finite and positive."));
    }
    if !porosity.is_finite() || !(0.0..=0.85).contains(&porosity) {
        return Err(format!("{label} porosity must be in [0, 0.85]."));
    }
    if let Some(grain_size) = grain_size_m {
        validate_positive(grain_size, &format!("{label} characteristic grain size"))?;
    }
    Ok(())
}

fn material_factor(kind: SurfaceMaterialKind) -> f64 {
    match kind {
        SurfaceMaterialKind::Regolith => 0.35,
        SurfaceMaterialKind::UnconsolidatedSediment => 1.0,
        SurfaceMaterialKind::MineralDust => 0.12,
        SurfaceMaterialKind::VolcanicAsh => 0.45,
        SurfaceMaterialKind::WaterIceDeposit => 1.0e-7,
        SurfaceMaterialKind::SnowOrFrost => 1.0e-8,
        SurfaceMaterialKind::EvaporiteDeposit => 0.04,
        SurfaceMaterialKind::OrganicRichDeposit => 0.25,
    }
}

/// Kozeny-Carman-inspired proxy, bounded to avoid singular or implausible values.
fn layer_conductivity(layer: HydraulicLayer, scale: f64) -> f64 {
    let phi = layer.porosity.clamp(0.001, 0.85);
    let grain = layer.grain_size_m.clamp(1.0e-7, 1.0);
    let geometric = grain.powi(2) * phi.powi(3) / (180.0 * (1.0 - phi).powi(2));
    let intrinsic_permeability_m2 = geometric * layer.material_factor * layer.connected_factor;
    let hydraulic = intrinsic_permeability_m2 * WATER_DENSITY_KG_M3 * 9.80665
        / WATER_DYNAMIC_VISCOSITY_PA_S;
    (hydraulic * scale).clamp(MIN_CONDUCTIVITY_M_S, MAX_CONDUCTIVITY_M_S)
}

/// Derive soil pore capacity and effective vertical conductivities for one assembled region.
pub fn derive_regional_hydrology_parameters(
    structure: &PlanetaryStructureAssemblySnapshot,
    input: &RegionalHydrologyDerivationInput,
) -> Result<RegionalHydrologyParameters, String> {
    if input.body_id != structure.body_id || input.body_id.trim().is_empty() {
        return Err("Hydrology derivation body ID must match the assembled structure.".into());
    }
    if input.region_id.trim().is_empty() {
        return Err("Hydrology derivation region ID must not be empty.".into());
    }
    validate_positive(input.represented_surface_area_m2, "representedSurfaceAreaM2")?;
    validate_fraction(input.connected_pore_fraction, "connectedPoreFraction")?;
    validate_positive(input.permeability_scale, "permeabilityScale")?;

    let surface = structure.surface_regions.iter().find(|r| r.id == input.region_id);
    let crust = structure.crust.as_ref()
        .and_then(|c| c.regions.iter().find(|r| r.id == input.region_id));
    if surface.is_none() && crust.is_none() {
        return Err(format!("Region {} was not found in surface deposits or crust.", input.region_id));
    }
    let coverage = surface.map(|r| r.surface_coverage_fraction)
        .or_else(|| crust.map(|r| r.surface_coverage_fraction))
        .unwrap();
    if let (Some(s), Some(c)) = (surface, crust) {
        if (s.surface_coverage_fraction - c.surface_coverage_fraction).abs() > 1.0e-8 {
            return Err("Surface-deposit and crust coverage must agree for hydrology derivation.".into());
        }
    }
    validate_fraction(coverage, "surfaceCoverageFraction")?;
    if coverage <= 0.0 {
        return Err("The selected region must have positive surface coverage.".into());
    }
    let regional_area = input.represented_surface_area_m2 * coverage;
    validate_positive(regional_area, "regionalSurfaceAreaM2")?;

    let mut layers = Vec::<HydraulicLayer>::new();
    if let Some(region) = surface {
        for layer in &region.layers {
            validate_layer_geometry(
                layer.thickness_m,
                layer.porosity,
                Some(layer.characteristic_grain_size_m),
                "Surface deposit layer",
            )?;
            layers.push(HydraulicLayer {
                thickness_m: layer.thickness_m,
                porosity: layer.porosity,
                grain_size_m: layer.characteristic_grain_size_m,
                material_factor: material_factor(layer.material),
                connected_factor: input.connected_pore_fraction,
            });
        }
    }
    if let Some(region) = crust {
        if let Some(layer) = region.layers.first() {
            validate_layer_geometry(
                layer.thickness_m,
                layer.porosity,
                None,
                "Crust layer",
            )?;
            // Crust recipes do not resolve grain size or fracture connectivity.
            // A 1 mm effective grain proxy and a strong connectivity penalty are explicit
            // game-scale assumptions, not a claim about the actual rock permeability.
            layers.push(HydraulicLayer {
                thickness_m: layer.thickness_m,
                porosity: layer.porosity,
                grain_size_m: 1.0e-3,
                material_factor: 0.02,
                connected_factor: input.connected_pore_fraction * 0.05,
            });
        }
    }
    if layers.is_empty() {
        return Err("The selected region has no represented hydrological layers.".into());
    }

    let total_thickness: f64 = layers.iter().map(|l| l.thickness_m).sum();
    let pore_volume_m3: f64 = layers.iter()
        .map(|l| l.thickness_m * l.porosity * input.connected_pore_fraction)
        .sum::<f64>() * regional_area;
    let capacity = pore_volume_m3 * WATER_DENSITY_KG_M3;
    if !total_thickness.is_finite() || total_thickness <= 0.0
        || !capacity.is_finite() || capacity < 0.0 {
        return Err("Derived hydrology geometry or pore capacity is invalid.".into());
    }

    // Vertical layers act in series: the thickness-weighted harmonic mean limits flow
    // through the least permeable represented layer.
    let resistance: f64 = layers.iter()
        .map(|layer| layer.thickness_m / layer_conductivity(*layer, input.permeability_scale))
        .sum();
    let effective_k = (total_thickness / resistance)
        .clamp(MIN_CONDUCTIVITY_M_S, MAX_CONDUCTIVITY_M_S);
    let thickness_weighted_porosity = layers.iter()
        .map(|l| l.thickness_m * l.porosity).sum::<f64>() / total_thickness;

    Ok(RegionalHydrologyParameters {
        body_id: structure.body_id.clone(),
        region_id: input.region_id.clone(),
        represented_surface_area_m2: input.represented_surface_area_m2,
        regional_surface_area_m2: regional_area,
        soil_pore_capacity_kg: capacity,
        infiltration_conductivity_m_s: effective_k,
        groundwater_percolation_conductivity_m_s: effective_k,
        effective_profile_thickness_m: total_thickness,
        effective_porosity: thickness_weighted_porosity,
        layer_count: layers.len(),
        caveats: vec![
            "Pore capacity is layer thickness × porosity × connected-pore fraction × regional area × water density; saturation and capillary retention are not separately simulated.".into(),
            "Conductivity is a bounded Kozeny-Carman-inspired grain/porosity proxy with broad material multipliers; it is not laboratory permeability.".into(),
            "Crust grain size is unresolved by the rock catalogue; the 1 mm grain proxy and low fracture-connectivity factor are explicit placeholders.".into(),
            "Vertical layers are combined as hydraulic resistances in series; fractures, macropores, anisotropy, compaction, pressure, temperature and changing saturation are unresolved.".into(),
            "Ice and frost deposits strongly suppress liquid-water transport; active freeze-thaw feedback is handled by separate phase-change modules.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_structure::{
        PlanetaryBodyArchetype, PlanetaryStructureAssemblySnapshot,
        SurfaceDepositLayerSnapshot, SurfaceDepositRegionSnapshot,
    };

    fn structure(material: SurfaceMaterialKind, porosity: f64, grain: f64) -> PlanetaryStructureAssemblySnapshot {
        PlanetaryStructureAssemblySnapshot {
            body_id: "test-world".into(),
            archetype: PlanetaryBodyArchetype::SmallBody,
            body_mass_kg: 1.0e20,
            body_radius_m: 1.0e5,
            crust: None, interior: None, core: None, core_mass_kg: 0.0,
            surface_regions: vec![SurfaceDepositRegionSnapshot {
                id: "region-a".into(), surface_coverage_fraction: 0.5,
                total_thickness_m: 2.0, mass_kg: 1.0e9,
                layers: vec![SurfaceDepositLayerSnapshot {
                    id: "deposit-a".into(), material, thickness_m: 2.0,
                    outer_radius_m: 1.0e5, inner_radius_m: 1.0e5 - 2.0,
                    bulk_density_kg_m3: 1200.0, porosity,
                    characteristic_grain_size_m: grain, mass_kg: 1.0e9,
                    reference_volatile_mass_fraction: 0.0,
                    composition_basis: "test".into(),
                }],
            }],
            surface_deposit_mass_kg: 1.0e9, crust_mass_kg: 0.0,
            mantle_mass_kg: 0.0, accounted_solid_mass_kg: 1.0e9,
            unassigned_mass_kg: 1.0e20 - 1.0e9, caveats: vec![],
        }
    }

    fn request() -> RegionalHydrologyDerivationInput {
        RegionalHydrologyDerivationInput {
            body_id: "test-world".into(), region_id: "region-a".into(),
            represented_surface_area_m2: 1.0e6,
            connected_pore_fraction: 0.7, permeability_scale: 1.0,
        }
    }

    #[test]
    fn pore_capacity_uses_thickness_porosity_area_and_regional_coverage() {
        let result = derive_regional_hydrology_parameters(&structure(
            SurfaceMaterialKind::Regolith, 0.4, 1.0e-3), &request()).unwrap();
        let expected = 2.0 * 0.4 * 0.7 * 0.5 * 1.0e6 * WATER_DENSITY_KG_M3;
        assert!((result.soil_pore_capacity_kg - expected).abs() < expected * 1.0e-12);
        assert_eq!(result.layer_count, 1);
    }

    #[test]
    fn fine_grained_and_ice_materials_reduce_conductivity() {
        let coarse = derive_regional_hydrology_parameters(&structure(
            SurfaceMaterialKind::UnconsolidatedSediment, 0.4, 1.0e-3), &request()).unwrap();
        let fine = derive_regional_hydrology_parameters(&structure(
            SurfaceMaterialKind::UnconsolidatedSediment, 0.4, 1.0e-5), &request()).unwrap();
        let ice = derive_regional_hydrology_parameters(&structure(
            SurfaceMaterialKind::WaterIceDeposit, 0.4, 1.0e-3), &request()).unwrap();
        assert!(coarse.infiltration_conductivity_m_s > fine.infiltration_conductivity_m_s);
        assert!(fine.infiltration_conductivity_m_s > ice.infiltration_conductivity_m_s);
    }

    #[test]
    fn higher_porosity_increases_capacity_and_permeability_proxy() {
        let low = derive_regional_hydrology_parameters(&structure(
            SurfaceMaterialKind::Regolith, 0.2, 1.0e-3), &request()).unwrap();
        let high = derive_regional_hydrology_parameters(&structure(
            SurfaceMaterialKind::Regolith, 0.6, 1.0e-3), &request()).unwrap();
        assert!(high.soil_pore_capacity_kg > low.soil_pore_capacity_kg);
        assert!(high.infiltration_conductivity_m_s > low.infiltration_conductivity_m_s);
    }

    #[test]
    fn conductivity_stays_inside_numerical_bounds() {
        let mut req = request();
        req.permeability_scale = 1.0e20;
        let result = derive_regional_hydrology_parameters(&structure(
            SurfaceMaterialKind::UnconsolidatedSediment, 0.55, 2.0), &req).unwrap();
        assert!(result.infiltration_conductivity_m_s <= MAX_CONDUCTIVITY_M_S);
        assert!(result.infiltration_conductivity_m_s >= MIN_CONDUCTIVITY_M_S);
    }

    #[test]
    fn rejects_invalid_surface_layer_geometry() {
        let mut invalid = structure(SurfaceMaterialKind::Regolith, 0.4, 1.0e-3);
        invalid.surface_regions[0].layers[0].thickness_m = f64::NAN;
        assert!(derive_regional_hydrology_parameters(&invalid, &request()).is_err());

        let mut invalid = structure(SurfaceMaterialKind::Regolith, 0.4, 1.0e-3);
        invalid.surface_regions[0].layers[0].porosity = 0.9;
        assert!(derive_regional_hydrology_parameters(&invalid, &request()).is_err());

        let mut invalid = structure(SurfaceMaterialKind::Regolith, 0.4, 1.0e-3);
        invalid.surface_regions[0].layers[0].characteristic_grain_size_m = 0.0;
        assert!(derive_regional_hydrology_parameters(&invalid, &request()).is_err());
    }

    #[test]
    fn rejects_invalid_region_coverage() {
        let mut invalid = structure(SurfaceMaterialKind::Regolith, 0.4, 1.0e-3);
        invalid.surface_regions[0].surface_coverage_fraction = 1.1;
        assert!(derive_regional_hydrology_parameters(&invalid, &request()).is_err());
    }

    #[test]
    fn rejects_unknown_region_mismatched_body_and_invalid_controls() {
        let base = structure(SurfaceMaterialKind::Regolith, 0.4, 1.0e-3);
        let mut req = request();
        req.region_id = "missing".into();
        assert!(derive_regional_hydrology_parameters(&base, &req).is_err());
        req = request();
        req.body_id = "other".into();
        assert!(derive_regional_hydrology_parameters(&base, &req).is_err());
        req = request();
        req.connected_pore_fraction = 1.1;
        assert!(derive_regional_hydrology_parameters(&base, &req).is_err());
    }
}
