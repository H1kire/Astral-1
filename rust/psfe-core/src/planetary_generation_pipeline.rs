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
use crate::planetary_atmosphere_calibration::{calibrate_atmosphere, AtmosphericCalibrationInput, AtmosphericCalibrationSnapshot};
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
const SATELLITE_ATMOSPHERE_PROFILE_LAYER_COUNT: usize = 16;

fn satellite_atmospheric_layer_composition(
    hydrogen_helium_mass_kg: f64,
    water_mass_kg: f64,
    carbon_dioxide_mass_kg: f64,
    nitrogen_mass_kg: f64,
) -> Vec<crate::planetary_atmosphere::AtmosphericConstituentFraction> {
    use crate::planetary_atmosphere::{AtmosphericConstituent, AtmosphericConstituentFraction};
    let total_mass_kg = hydrogen_helium_mass_kg + water_mass_kg
        + carbon_dioxide_mass_kg + nitrogen_mass_kg;
    if !total_mass_kg.is_finite() || total_mass_kg <= 0.0 {
        return Vec::new();
    }
    let mut composition = Vec::with_capacity(5);
    if hydrogen_helium_mass_kg > 0.0 {
        let fraction = hydrogen_helium_mass_kg / total_mass_kg;
        composition.push(AtmosphericConstituentFraction {
            constituent: AtmosphericConstituent::Hydrogen,
            mass_fraction: 0.75 * fraction,
        });
        composition.push(AtmosphericConstituentFraction {
            constituent: AtmosphericConstituent::Helium,
            mass_fraction: 0.25 * fraction,
        });
    }
    for (constituent, mass_kg) in [
        (AtmosphericConstituent::WaterVapour, water_mass_kg),
        (AtmosphericConstituent::CarbonDioxide, carbon_dioxide_mass_kg),
        (AtmosphericConstituent::Nitrogen, nitrogen_mass_kg),
    ] {
        if mass_kg > 0.0 {
            composition.push(AtmosphericConstituentFraction {
                constituent,
                mass_fraction: mass_kg / total_mass_kg,
            });
        }
    }
    composition
}
const SATELLITE_CRUST_SILICATE_MASS_FRACTION: f64 = 0.01;
const SATELLITE_CRUST_REFERENCE_DENSITY_KG_M3: f64 = 3_600.0;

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
    pub atmosphere_calibration: Option<AtmosphericCalibrationSnapshot>,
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
    let mut atmosphere_calibration = None;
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
        let mut result = build_atmospheric_cloud_profile_coupling(atmosphere_input)?;
        if let Some(reference_layer) = result.profile.layers.first() {
            let composition = reference_layer.composition.clone();
            let cloud_fraction =
                crate::planetary_atmosphere::mass_weighted_cloud_condensate_fraction(&result.profile)?;
            let calibration = calibrate_atmosphere(&AtmosphericCalibrationInput {
                body_id: body_id.clone(), body_mass_kg, body_radius_m,
                atmosphere_mass_kg: result.profile.atmospheric_mass_kg,
                equilibrium_temperature_k: atmosphere_input.profile.surface_temperature_k,
                surface_boundary_available: true, composition,
                cloud_condensate_mass_fraction: Some(cloud_fraction),
                cloud_particle_radius_m: Some(crate::planetary_atmosphere::EFFECTIVE_CLOUD_PARTICLE_RADIUS_M),
                cloud_particle_density_kg_m3: Some(crate::planetary_atmosphere::EFFECTIVE_CLOUD_PARTICLE_DENSITY_KG_M3),
                layer_count: Some(result.profile.layers.len().clamp(4, 64)),
            })?;
            for (layer, calibrated) in result.profile.layers.iter_mut().zip(&calibration.layers) {
                layer.top_temperature_k = calibrated.top_temperature_k;
                layer.bottom_temperature_k = calibrated.bottom_temperature_k;
                layer.mean_temperature_k = 0.5 * (calibrated.top_temperature_k + calibrated.bottom_temperature_k);
                layer.top_altitude_m = calibrated.top_altitude_m;
                layer.bottom_altitude_m = calibrated.bottom_altitude_m;
                layer.mean_density_kg_m3 = calibrated.mean_density_kg_m3;
                layer.scale_height_m = calibrated.scale_height_m;
            }
            atmosphere_calibration = Some(calibration);
            completed_stages.push("composition-calibrated-grey-atmosphere-and-dry-adiabat".into());
        }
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
    let mut export = build_planetary_generation_export(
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
    export.atmosphere_calibration = atmosphere_calibration.clone();
    if let Some(calibration) = &atmosphere_calibration {
        export.caveats.extend(calibration.caveats.clone());
    }
    completed_stages.push("static-planet-generation-export".into());

    let mut caveats = structure.caveats.clone();
    if let Some(value) = &volatile_geology { caveats.extend(value.caveats.clone()); }
    if let Some(value) = &atmosphere_clouds { caveats.extend(value.caveats.clone()); }
    if let Some(value) = &atmosphere_radiative { caveats.extend(value.caveats.clone()); }
    if let Some(value) = &atmosphere_calibration { caveats.extend(value.caveats.clone()); }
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
        atmosphere_calibration,
        thermal_column,
        export,
        caveats,
    })
}

fn satellite_surface_deposit_thickness_m(body_radius_m: f64) -> f64 {
    // A thin regolith/ice veneer is capped at 0.1% of radius and 2 m.
    // The caller has already validated a finite positive body radius.
    (body_radius_m * 1.0e-3).min(2.0)
}

/// Run the shared static planetary-generation pipeline for one fully post-processed satellite.
/// The solid interior comes from the same EOS/interior model used for planets; this
/// adapter adds a silicate-inventory-scaled rocky crust or an explicit icy surface
/// deposit and couples the moon's atmosphere to a hydrostatic cloud-condensation model.
pub fn run_satellite_planetary_generation_pipeline(
    body: &crate::planetary_postprocessing::PlanetaryPostProcessedBody,
) -> Result<PlanetaryGenerationPipelineSnapshot, String> {
    use crate::planetary_atmosphere::{
        AtmosphericCondensationInput, AtmosphericCondensationLayerInput,
        AtmosphericVerticalLayerInput, AtmosphericVerticalProfileInput,
        CondensableInventoryInput, CondensableSpecies,
    };
    use crate::planetary_crust::{CrustLayerInput, CrustRegionInput, PlanetaryCrustInput};
    use crate::planetary_materials::RockType;
    use crate::planetary_structure::{
        PlanetaryBodyArchetype, PlanetaryStructureAssemblyInput,
        SurfaceDepositLayerInput, SurfaceDepositRegionInput,
    };
    use crate::planetary_surface_materials::SurfaceMaterialKind;
    use std::f64::consts::PI;

    const G: f64 = 6.67430e-11;
    let body_id = body.id.clone();
    let body_mass_kg = body.final_mass_kg;
    let body_radius_m = body.physical_radius_m;
    if body_id.trim().is_empty() || !body_mass_kg.is_finite() || body_mass_kg <= 0.0
        || !body_radius_m.is_finite() || body_radius_m <= 0.0 {
        return Err("Satellite generation requires a non-empty ID and finite positive final mass/radius.".into());
    }

    let icy = body.solid_composition.water_ice >= 0.05;
    let equilibrium_temperature_k = body.atmosphere.equilibrium_temperature_k.max(10.0);
    let region_id = if icy { "global-ice-surface" } else { "global-rocky-crust" };
    let silicate_inventory_mass_kg = body.solid_mass_kg * body.solid_composition.silicates;
    let target_crust_mass_kg = silicate_inventory_mass_kg * SATELLITE_CRUST_SILICATE_MASS_FRACTION;
    let available_crust_radius_m = (body_radius_m - 2.0).max(body_radius_m * 0.95);
    let maximum_crust_volume_m3 = (4.0 * PI / 3.0)
        * available_crust_radius_m.powi(3) * 0.05;
    let target_crust_volume_m3 = (target_crust_mass_kg
        / SATELLITE_CRUST_REFERENCE_DENSITY_KG_M3).min(maximum_crust_volume_m3);
    let crust_inner_radius_m = (available_crust_radius_m.powi(3)
        - 3.0 * target_crust_volume_m3 / (4.0 * PI)).max(0.0).cbrt();
    let crust_thickness_m = available_crust_radius_m - crust_inner_radius_m;
    let crust = if icy || target_crust_mass_kg <= 0.0 {
        None
    } else {
        Some(PlanetaryCrustInput {
            body_id: body_id.clone(),
            body_mass_kg,
            body_radius_m,
            regions: vec![CrustRegionInput {
                id: region_id.into(),
                surface_coverage_fraction: 1.0,
                layers: vec![CrustLayerInput {
                    id: "silicate-inventory-basaltic-crust".into(),
                    rock: RockType::Basalt,
                    thickness_m: crust_thickness_m,
                    porosity: 0.02,
                    top_temperature_k: equilibrium_temperature_k,
                    bottom_temperature_k: equilibrium_temperature_k + (5.0e-4 * crust_thickness_m).max(1.0),
                }],
            }],
        })
    };
    let surface_material = if icy {
        SurfaceMaterialKind::WaterIceDeposit
    } else {
        SurfaceMaterialKind::Regolith
    };
    let surface_density = if icy { 650.0 } else { 1450.0 };
    let surface_porosity = if icy { 0.20 } else { 0.40 };
    // Keep the deposit geometrically valid for sub-metre and kilometre-scale
    // satellites while retaining the 2 m reference layer on larger bodies.
    let surface_deposit_thickness_m = satellite_surface_deposit_thickness_m(body_radius_m);
    let structure = PlanetaryStructureAssemblyInput {
        body_id: body_id.clone(),
        archetype: if icy { PlanetaryBodyArchetype::Icy } else { PlanetaryBodyArchetype::Terrestrial },
        body_mass_kg,
        body_radius_m,
        crust,
        // The EOS interior (iron core, silicate mantle and any volatile-rich layer)
        // is already generated by planetary_postprocessing and is retained in the
        // satellite passport. This assembly adds the distinct crust/surface column.
        interior: None,
        core: None,
        surface_regions: vec![SurfaceDepositRegionInput {
            id: region_id.into(),
            surface_coverage_fraction: 1.0,
            layers: vec![SurfaceDepositLayerInput {
                id: if icy { "surface-water-ice-deposit".into() } else { "surface-regolith".into() },
                material: surface_material,
                thickness_m: surface_deposit_thickness_m,
                bulk_density_kg_m3: surface_density,
                porosity: surface_porosity,
                characteristic_grain_size_m: 1.0e-3,
            }],
        }],
    };

    let atmosphere_mass_kg = body.atmosphere.atmospheric_mass_kg;
    let atmosphere_clouds = if atmosphere_mass_kg > 0.0 {
        let species = &body.atmosphere.species_mass_kg;
        let species_total = species.hydrogen_helium_kg + species.water_vapour_kg
            + species.carbon_dioxide_kg + species.nitrogen_kg;
        if !species_total.is_finite() || species_total <= 0.0 {
            return Err(format!("Satellite '{}' has a positive atmosphere mass but an empty species inventory.", body_id));
        }
        let gravity = G * body_mass_kg / body_radius_m.powi(2);
        let area = 4.0 * PI * body_radius_m.powi(2);
        let surface_pressure_pa = atmosphere_mass_kg * gravity / area;
        let inventory_scale = atmosphere_mass_kg / species_total;
        // Sixteen logarithmic pressure layers span the lower atmosphere through
        // a thin upper-atmosphere tail while preserving hydrostatic column mass.
        let pressure_fractions = (0..SATELLITE_ATMOSPHERE_PROFILE_LAYER_COUNT)
            .map(|index| {
                let bottom_fraction = 10.0_f64.powf(
                    -6.0 * index as f64 / SATELLITE_ATMOSPHERE_PROFILE_LAYER_COUNT as f64,
                );
                let top_fraction = 10.0_f64.powf(
                    -6.0 * (index + 1) as f64 / SATELLITE_ATMOSPHERE_PROFILE_LAYER_COUNT as f64,
                );
                (top_fraction, bottom_fraction)
            })
            .collect::<Vec<_>>();
        let mut profile_layers = Vec::with_capacity(pressure_fractions.len());
        let mut condensation_layers = Vec::with_capacity(pressure_fractions.len());
        let temperature_at_pressure_fraction = |fraction: f64| {
            let temperature = if fraction >= 0.1 {
                equilibrium_temperature_k * fraction.powf(0.20)
            } else {
                equilibrium_temperature_k * 0.1_f64.powf(0.20)
                    * (fraction / 0.1).powf(0.03)
            };
            temperature.max(10.0)
        };

        for (index, (top_fraction, bottom_fraction)) in pressure_fractions.into_iter().enumerate() {
            let top_pressure_pa = surface_pressure_pa * top_fraction;
            let bottom_pressure_pa = surface_pressure_pa * bottom_fraction;
            let hydrostatic_mass_kg = area * (bottom_pressure_pa - top_pressure_pa) / gravity;
            let layer_share = hydrostatic_mass_kg / atmosphere_mass_kg;
            let hhe_mass = species.hydrogen_helium_kg * inventory_scale * layer_share;
            let water_mass = species.water_vapour_kg * inventory_scale * layer_share;
            let co2_mass = species.carbon_dioxide_kg * inventory_scale * layer_share;
            let nitrogen_mass = species.nitrogen_kg * inventory_scale * layer_share;
            let layer_inventory_mass = hhe_mass + water_mass + co2_mass + nitrogen_mass;
            if !layer_inventory_mass.is_finite() || layer_inventory_mass <= 0.0 {
                return Err(format!("Satellite '{}' atmospheric layer {} has no finite gas inventory.", body_id, index));
            }
            let closure_scale = hydrostatic_mass_kg / layer_inventory_mass;
            let hhe_mass = hhe_mass * closure_scale;
            let water_mass = water_mass * closure_scale;
            let co2_mass = co2_mass * closure_scale;
            let nitrogen_mass = nitrogen_mass * closure_scale;
            let dry_mass = hhe_mass + nitrogen_mass;
            let dry_molecular_mass = if dry_mass > 0.0 {
                dry_mass / (hhe_mass / 2.3e-3 + nitrogen_mass / 28.0134e-3)
            } else {
                2.3e-3
            };
            // Normalize by the actual post-closure species sum, not the target
            // hydrostatic layer mass. The two are equal within rounding, but using
            // the target can make a single dominant constituent exceed 1.0 by one ULP.
            let composition = satellite_atmospheric_layer_composition(
                hhe_mass, water_mass, co2_mass, nitrogen_mass,
            );
            let top_temperature_k = temperature_at_pressure_fraction(top_fraction);
            let bottom_temperature_k = temperature_at_pressure_fraction(bottom_fraction);
            let layer_id = format!("satellite-atmosphere-layer-{index}");
            profile_layers.push(AtmosphericVerticalLayerInput {
                id: layer_id.clone(),
                top_pressure_pa,
                bottom_pressure_pa,
                top_temperature_k,
                bottom_temperature_k,
                composition,
                cloud_condensate_mass_fraction: 0.0,
            });
            condensation_layers.push(AtmosphericCondensationLayerInput {
                id: layer_id,
                pressure_pa: (top_pressure_pa * bottom_pressure_pa).sqrt(),
                temperature_k: 0.5 * (top_temperature_k + bottom_temperature_k),
                dry_gas_mass_kg: dry_mass,
                dry_gas_mean_molecular_mass_kg_per_mol: dry_molecular_mass,
                condensables: vec![
                    CondensableInventoryInput {
                        species: CondensableSpecies::Water,
                        total_mass_kg: water_mass,
                        initial_vapour_mass_kg: water_mass,
                    },
                    CondensableInventoryInput {
                        species: CondensableSpecies::CarbonDioxide,
                        total_mass_kg: co2_mass,
                        initial_vapour_mass_kg: co2_mass,
                    },
                ],
            });
        }
        Some(AtmosphericCloudProfileCouplingInput {
            profile: AtmosphericVerticalProfileInput {
                body_id: body_id.clone(),
                body_mass_kg,
                body_radius_m,
                atmosphere_mass_kg,
                surface_temperature_k: equilibrium_temperature_k,
                layers: profile_layers,
            },
            condensation: AtmosphericCondensationInput {
                body_id: body_id.clone(),
                layers: condensation_layers,
            },
        })
    } else {
        None
    };

    let mut result = run_planetary_generation_pipeline(&PlanetaryGenerationPipelineInput {
        structure,
        volatile_geology: None,
        atmosphere_clouds,
        atmosphere_radiative: None,
        thermal_column: None,
    })?;
    result.caveats.push(
        "Rocky satellite crust mass is closed to 1% of the modeled silicate inventory and converted to shell thickness with a basaltic reference density; melt extraction, tectonics and local impact gardening are not resolved.".into()
    );
    result.caveats.push(
        "For icy bodies, the volatile-rich outer EOS layer is the ice-shell candidate. A subsurface ocean is flagged only as a static pressure-temperature phase-screening candidate; detailed water phase curves and satellite-specific tidal heating are not coupled.".into()
    );
    result.caveats.push(
        "Satellite atmospheres use a composition-weighted grey greenhouse calibration, pressure broadening, hydrostatic layers and a dry-adiabatic temperature envelope. Line-by-line transfer, moist convection, photochemistry, cloud microphysics and precipitation are not resolved.".into()
    );
    Ok(result)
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

    fn post_processed_satellite(icy: bool) -> crate::planetary_postprocessing::PlanetaryPostProcessedBody {
        let composition = if icy {
            crate::planetary_postprocessing::PostProcessingComposition {
                iron: 0.20, silicates: 0.45, water_ice: 0.20, carbonaceous: 0.15,
            }
        } else {
            crate::planetary_postprocessing::PostProcessingComposition {
                iron: 0.25, silicates: 0.5625, water_ice: 0.0, carbonaceous: 0.1875,
            }
        };
        post_processed_satellite_with_composition(
            if icy { "icy-satellite-test" } else { "rocky-satellite-test" },
            1.0e24,
            composition,
        )
    }

    fn post_processed_satellite_with_composition(
        id: &str,
        mass_kg: f64,
        composition: crate::planetary_postprocessing::PostProcessingComposition,
    ) -> crate::planetary_postprocessing::PlanetaryPostProcessedBody {
        let au = 1.495978707e11;
        let input = crate::planetary_postprocessing::PlanetaryPostProcessingInput {
            stellar_mass_kg: 1.98847e30,
            stellar_metallicity_solar: 1.0,
            stellar_luminosity_w: 3.828e26,
            stellar_age_at_start_seconds: 1.0e9 * 31_557_600.0,
            endpoint_age_seconds: 2.0e9 * 31_557_600.0,
            remaining_disk_lifetime_seconds: 1.0e6 * 31_557_600.0,
            disk_alpha_viscosity: 1.0e-3,
            radial_edges_m: (0..=128).map(|i| (0.1 + 9.9 * i as f64 / 128.0) * au).collect(),
            gas_surface_density_kg_m2: vec![0.0; 128],
            temperature_k: vec![200.0; 128],
            embryos: vec![crate::planetary_postprocessing::PostProcessingEmbryo {
                id: id.into(),
                mass_kg,
                semi_major_axis_m: au,
                eccentricity: 0.0,
                inclination_rad: 0.0,
                solid_composition: composition,
            }],
            pre_accreted_envelope_mass_kg_by_body: Some(std::collections::BTreeMap::new()),
        };
        crate::planetary_postprocessing::post_process_planetary_system(&input)
            .unwrap().bodies.into_iter().next().unwrap()
    }

    #[test]
    fn satellite_surface_deposit_scales_down_for_sub_metre_bodies() {
        let thickness = satellite_surface_deposit_thickness_m(0.5);
        assert!(thickness.is_finite() && thickness > 0.0);
        assert!(thickness < 0.5, "surface veneer must remain inside the body's radius");
        assert_eq!(satellite_surface_deposit_thickness_m(10_000.0), 2.0);
    }

    #[test]
    fn satellite_layer_composition_normalizes_single_species_after_rounding() {
        let hydrostatic_mass_kg: f64 = 1.0e12;
        let water_mass_kg = f64::from_bits(hydrostatic_mass_kg.to_bits() + 1);
        assert!(water_mass_kg / hydrostatic_mass_kg > 1.0,
            "fixture must reproduce a one-ULP overshoot against the target layer mass");
        let composition = satellite_atmospheric_layer_composition(
            0.0, water_mass_kg, 0.0, 0.0,
        );
        assert_eq!(composition.len(), 1);
        assert_eq!(composition[0].mass_fraction, 1.0);
        assert!((composition.iter().map(|item| item.mass_fraction).sum::<f64>() - 1.0).abs() < 1.0e-12);
        assert!(composition.iter().all(|item| (0.0..=1.0).contains(&item.mass_fraction)));
    }

    #[test]
    fn satellite_pipeline_builds_icy_surface_and_static_cloud_profile() {
        let body = post_processed_satellite(true);
        assert!(body.atmosphere.atmospheric_mass_kg > 0.0,
            "a massive volatile-rich moon must be able to retain its own secondary atmosphere");
        assert!(body.atmosphere.surface_pressure_pa > 0.0);
        let result = run_satellite_planetary_generation_pipeline(&body).unwrap();
        assert_eq!(result.body_id, body.id);
        assert_eq!(result.structure.archetype, crate::planetary_structure::PlanetaryBodyArchetype::Icy);
        assert!(result.structure.crust.is_none());
        assert!(result.structure.surface_deposit_mass_kg > 0.0);
        assert!(body.interior.layers.iter().any(|layer|
            layer.kind == crate::planetary_physics::InteriorLayerKind::VolatileRichLayer));
        let clouds = result.atmosphere_clouds.as_ref()
            .expect("a retained satellite atmosphere must receive a static cloud profile");
        assert_eq!(clouds.profile.body_id, body.id);
        assert_eq!(clouds.profile.layers.len(), SATELLITE_ATMOSPHERE_PROFILE_LAYER_COUNT);
        assert_eq!(clouds.condensation.layers.len(), SATELLITE_ATMOSPHERE_PROFILE_LAYER_COUNT);
        assert!(result.export.atmosphere_profile.is_some());
        assert!(result.export.cloud_condensation.is_some());
    }

    #[test]
    fn super_earth_mass_moon_gets_rocky_crust_and_its_own_atmosphere() {
        let composition = crate::planetary_postprocessing::PostProcessingComposition {
            iron: 0.32,
            silicates: 0.63,
            water_ice: 0.02,
            carbonaceous: 0.03,
        };
        let body = post_processed_satellite_with_composition(
            "super-earth-moon-test",
            1.5e25,
            composition,
        );
        assert_eq!(
            body.classification.classification,
            crate::planet_classification::PlanetClass::SuperEarth,
        );
        assert!(body.atmosphere.atmospheric_mass_kg > 0.0,
            "a massive rocky moon with an available volatile inventory must be able to retain a secondary atmosphere");
        assert!(body.atmosphere.atmospheric_mass_kg / body.final_mass_kg < 0.01,
            "the test body must remain solid-dominated rather than become a mini-Neptune");

        let result = run_satellite_planetary_generation_pipeline(&body).unwrap();
        assert_eq!(result.structure.archetype, PlanetaryBodyArchetype::Terrestrial);
        assert!(result.structure.crust.is_some());
        assert!(body.interior.layers.iter().any(|layer|
            layer.kind == crate::planetary_physics::InteriorLayerKind::SilicateMantle));
        let clouds = result.atmosphere_clouds.as_ref()
            .expect("a retained super-Earth moon atmosphere must receive a cloud profile");
        assert_eq!(clouds.profile.layers.len(), SATELLITE_ATMOSPHERE_PROFILE_LAYER_COUNT);
        assert!(result.export.atmosphere_profile.is_some());
        assert!(result.export.cloud_condensation.is_some());
    }

    #[test]
    fn satellite_pipeline_builds_profile_and_cloud_export_for_retained_atmosphere() {
        let mut body = post_processed_satellite(true);
        body.atmosphere.atmospheric_mass_kg = 1.0e18;
        body.atmosphere.equilibrium_temperature_k = 140.0;
        body.atmosphere.species_mass_kg = crate::planetary_atmosphere::AtmosphericMassInventory {
            hydrogen_helium_kg: 5.0e17,
            water_vapour_kg: 3.0e17,
            carbon_dioxide_kg: 2.0e17,
            nitrogen_kg: 0.0,
        };

        let result = run_satellite_planetary_generation_pipeline(&body).unwrap();
        let atmosphere = result.atmosphere_clouds.as_ref()
            .expect("a retained satellite atmosphere must be converted into a vertical profile");
        assert_eq!(atmosphere.profile.body_id, body.id);
        assert_eq!(atmosphere.profile.atmospheric_mass_kg, body.atmosphere.atmospheric_mass_kg);
        assert_eq!(atmosphere.profile.layers.len(), SATELLITE_ATMOSPHERE_PROFILE_LAYER_COUNT);
        assert_eq!(atmosphere.condensation.layers.len(), atmosphere.profile.layers.len());
        assert!(result.export.atmosphere_profile.is_some());
        assert!(result.export.cloud_condensation.is_some());
        assert!(result.atmosphere_calibration.as_ref().is_some_and(|calibration|
            calibration.layers.len() == SATELLITE_ATMOSPHERE_PROFILE_LAYER_COUNT));
        assert!(result.export.atmosphere_calibration.as_ref().is_some_and(|calibration|
            calibration.layers.len() == SATELLITE_ATMOSPHERE_PROFILE_LAYER_COUNT),
            "Retained satellite atmosphere calibration must be included in the exported passport.");
        assert_eq!(result.export.body_id, body.id);
        assert!(result.caveats.iter().any(|item| item.contains("static planetary passport")));
    }

    #[test]
    fn satellite_pipeline_builds_rocky_crust_and_static_export() {
        let body = post_processed_satellite(false);
        let result = run_satellite_planetary_generation_pipeline(&body).unwrap();
        let crust = result.structure.crust.as_ref().expect("rocky satellites must receive an explicit crust column");
        assert_eq!(crust.body_id, body.id);
        assert_eq!(crust.regions.len(), 1);
        assert!(crust.crust_mass_kg > 0.0);
        let silicate_inventory_mass_kg = body.solid_mass_kg * body.solid_composition.silicates;
        let crust_inventory_fraction = crust.crust_mass_kg / silicate_inventory_mass_kg;
        assert!((0.008..=0.012).contains(&crust_inventory_fraction),
            "crust mass fraction of silicate inventory was {crust_inventory_fraction:.6}, expected near 1%");
        assert!(result.export.structure.as_ref().unwrap().crust.is_some());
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
