//! Integrated Stage 10C planetary post-processing.
//! Composes the migrated finite gas allocation, atmosphere, interior, thermal,
//! material-ledger, universal-structure and classification models.
//! The disk's condensed-solid composition is supplied per embryo by the caller;
//! this keeps the Rust boundary independent of the TypeScript disk object graph.
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use crate::gas_reservoir_allocation::{
    allocate_nebular_gas, GasReservoirAllocationInput, GasReservoirAllocationSnapshot,
    GasReservoirBody,
};
use crate::planetary_atmosphere::{
    evolve_planetary_atmosphere, AtmosphereEvolutionInput, AtmosphereEvolutionSnapshot,
    AtmosphericSpeciesFractions, VolatileSpeciesFractions,
};
use crate::planetary_physics::{
    build_celestial_body_structure, create_body_material_inventory,
    model_planetary_interior, BodyMaterialInventory, BodyMaterialInventoryInput,
    MaterialComponentMass, MaterialPhase, MaterialReservoirInput, MaterialReservoirKind,
    CelestialBodyKind, CelestialBodyStructureInput, CelestialBodyStructureSnapshot,
    CelestialMaterialFraction, CelestialStructureLayerInput, InteriorLayerKind,
    InteriorModelInput, InteriorModelSnapshot, PlanetaryThermalEvolutionInput,
    PlanetaryThermalEvolutionSnapshot, SolidCompositionFractions,
};
use crate::planetary_material_composition::{
    resolve_planetary_layered_material_composition, resolve_atmospheric_elemental_inventory,
    AtmosphericElementalInventoryInput, AtmosphericElementalInventorySnapshot,
    PlanetaryLayeredMaterialCompositionSnapshot, PlanetaryMaterialCompositionInput,
    SolidMaterialMassFractions,
};
use crate::planet_classification::{
    classify_planet, PlanetClassificationInput, PlanetClassificationResult,
    SolidCompositionFractions as ClassificationComposition,
};

const YEAR_SECONDS: f64 = 365.25 * 24.0 * 60.0 * 60.0;
const EARTH_MASS_KG: f64 = 5.9722e24;
const STEFAN_BOLTZMANN: f64 = 5.670374419e-8;
const RUNAWAY_CROSSOVER_ENVELOPE_TO_CORE_MASS_RATIO: f64 = 0.1;
const GRAVITATIONAL_CONSTANT: f64 = 6.67430e-11;

/// Диагностический кадр переноса газа из CPD на родительскую планету.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryAccretionHistoryFrame {
    pub elapsed_time_seconds: f64,
    pub cumulative_accreted_mass_kg: f64,
    pub remaining_disk_gas_mass_kg: f64,
    pub instantaneous_accretion_rate_kg_s: f64,
    pub accretion_luminosity_w: f64,
    pub cumulative_gravitational_energy_j: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PostProcessingComposition {
    pub iron: f64,
    pub silicates: f64,
    pub water_ice: f64,
    pub carbonaceous: f64,
}
impl From<&PostProcessingComposition> for SolidCompositionFractions {
    fn from(c: &PostProcessingComposition) -> Self {
        Self { iron: c.iron, silicates: c.silicates, water_ice: c.water_ice, carbonaceous: c.carbonaceous }
    }
}
impl From<&PostProcessingComposition> for ClassificationComposition {
    fn from(c: &PostProcessingComposition) -> Self {
        Self { iron: c.iron, silicates: c.silicates, water_ice: c.water_ice, carbonaceous: c.carbonaceous }
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PlanetAtmospherePressureRegime { Airless, Tenuous, Thin, Moderate, Dense, Extreme }

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum SurfaceWaterPhaseRegime {
    NoWaterInventory,
    NoAccessibleSurface,
    Vapour,
    IceIh,
    Liquid,
    HighPressureIce,
    Supercritical,
    OutsideReferenceRange,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceWaterPhaseAssessmentSnapshot {
    pub phase: SurfaceWaterPhaseRegime,
    pub liquid_phase_stable: bool,
    pub water_ice_mass_fraction: f64,
    pub surface_temperature_k: f64,
    pub surface_pressure_pa: f64,
    pub liquid_pressure_lower_bound_pa: Option<f64>,
    pub liquid_pressure_upper_bound_pa: Option<f64>,
    pub reference_model: String,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WaterLayerAccessibilityAssessmentSnapshot {
    pub has_water_layer: bool,
    pub water_ice_mass_fraction: f64,
    pub water_layer_sample_count: usize,
    pub liquid_water_sample_count: usize,
    pub maximum_contiguous_liquid_samples: usize,
    pub high_pressure_water_ice_vi_sample_count: usize,
    pub high_pressure_water_ice_vii_sample_count: usize,
    pub superionic_water_sample_count: usize,
    pub outermost_water_layer_radius_m: Option<f64>,
    pub estimated_overlying_solid_shell_thickness_m: Option<f64>,
    pub outermost_water_layer_pressure_pa: Option<f64>,
    pub outermost_water_layer_temperature_k: Option<f64>,
    pub outermost_water_layer_phase: Option<crate::planetary_interior_phases::InteriorPhaseKind>,
    pub liquid_water_layer_thickness_m: f64,
    pub liquid_water_layer_mass_kg: f64,
    pub water_inventory_mass_kg: f64,
    pub liquid_water_inventory_mass_fraction: f64,
    pub liquid_water_layer_top_pressure_pa: Option<f64>,
    pub liquid_water_layer_base_pressure_pa: Option<f64>,
    pub liquid_water_layer_top_temperature_k: Option<f64>,
    pub liquid_water_layer_base_temperature_k: Option<f64>,
    pub surface_water_accessible: bool,
    pub subsurface_liquid_water_candidate: bool,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetSurfaceEnvironmentSnapshot {
    pub atmosphere_present: bool,
    pub pressure_boundary_is_reference: bool,
    pub pressure_regime: PlanetAtmospherePressureRegime,
    pub surface_pressure_pa: f64,
    pub surface_pressure_bar: f64,
    pub surface_gravity_m_s2: f64,
    pub equilibrium_temperature_k: f64,
    pub estimated_surface_temperature_k: Option<f64>,
    pub greenhouse_optical_depth: f64,
    pub atmospheric_calibration: crate::planetary_atmosphere_calibration::AtmosphericCalibrationSnapshot,
    pub line_by_line: Option<crate::planetary_line_by_line::LineByLineSummarySnapshot>,
    pub hydrogen_helium_mass_fraction_of_planet: f64,
    pub water_vapour_mass_fraction_of_atmosphere: f64,
    pub carbon_dioxide_mass_fraction_of_atmosphere: f64,
    pub nitrogen_mass_fraction_of_atmosphere: f64,
    pub has_accessible_solid_surface: bool,
    pub temperate_surface_candidate: bool,
    pub surface_liquid_water_compatible: bool,
    pub water_phase_assessment: SurfaceWaterPhaseAssessmentSnapshot,
    pub water_layer_accessibility_assessment: Option<WaterLayerAccessibilityAssessmentSnapshot>,
    pub earth_like_surface_candidate: bool,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PostProcessingEmbryo {
    pub id: String,
    pub mass_kg: f64,
    pub semi_major_axis_m: f64,
    pub eccentricity: f64,
    pub inclination_rad: f64,
    pub solid_composition: PostProcessingComposition,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryPostProcessingInput {
    pub stellar_mass_kg: f64,
    #[serde(default = "default_stellar_metallicity_solar")]
    pub stellar_metallicity_solar: f64,
    pub stellar_luminosity_w: f64,
    pub stellar_age_at_start_seconds: f64,
    pub endpoint_age_seconds: f64,
    pub remaining_disk_lifetime_seconds: f64,
    pub disk_alpha_viscosity: f64,
    pub radial_edges_m: Vec<f64>,
    pub gas_surface_density_kg_m2: Vec<f64>,
    pub temperature_k: Vec<f64>,
    pub embryos: Vec<PostProcessingEmbryo>,
    pub pre_accreted_envelope_mass_kg_by_body: Option<BTreeMap<String, f64>>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryPostProcessedBody {
    pub id: String,
    pub initial_solid_mass_kg: f64,
    pub solid_mass_kg: f64,
    pub final_mass_kg: f64,
    pub gas_envelope_mass_fraction: f64,
    pub semi_major_axis_m: f64,
    pub eccentricity: f64,
    pub inclination_rad: f64,
    pub physical_radius_m: f64,
    pub bulk_density_kg_m3: f64,
    pub gas_available_kg: f64,
    pub nebular_gas_captured_kg: f64,
    pub circumplanetary_gas_accreted_kg: f64,
    pub circumplanetary_accretion_energy_j: f64,
    pub circumplanetary_gas_accretion_history: Vec<CircumplanetaryAccretionHistoryFrame>,
    pub gas_accretion_rate_limit_kg_per_second: f64,
    pub gap_supply_reduction_factor: f64,
    pub solid_composition: PostProcessingComposition,
    pub material_inventory: BodyMaterialInventory,
    pub layered_material_composition: PlanetaryLayeredMaterialCompositionSnapshot,
    pub atmospheric_elemental_inventory: AtmosphericElementalInventorySnapshot,
    pub structure: CelestialBodyStructureSnapshot,
    pub classification: PlanetClassificationResult,
    #[serde(default)]
    pub surface_environment: Option<PlanetSurfaceEnvironmentSnapshot>,
    pub interior: InteriorModelSnapshot,
    pub interior_phase_profile: crate::planetary_interior_phases::PlanetaryInteriorPhaseProfile,
    #[serde(default)]
    pub giant_structure: Option<crate::planetary_giant_eos::UnifiedGiantStructureSnapshot>,
    #[serde(default)]
    pub giant_envelope: Option<crate::planetary_giant_envelope::GiantEnvelopeSnapshot>,
    pub atmosphere: AtmosphereEvolutionSnapshot,
    pub thermal: PlanetaryThermalEvolutionSnapshot,
    pub caveats: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryPostProcessingSnapshot {
    pub gas_allocation: GasReservoirAllocationSnapshot,
    pub bodies: Vec<PlanetaryPostProcessedBody>,
    pub total_solid_mass_kg: f64,
    pub total_final_mass_kg: f64,
    pub total_gas_captured_kg: f64,
    pub total_circumplanetary_gas_accreted_kg: f64,
    pub total_circumplanetary_accretion_energy_j: f64,
    pub total_gas_escaped_kg: f64,
    /// Planetary mass transferred into the stellar reservoir by engulfment.
    #[serde(default)]
    pub mass_transferred_to_star_kg: f64,
    pub unallocated_nebular_gas_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub caveats: Vec<String>,
}

fn estimate_outgassing_fraction(solid_mass_kg: f64, equilibrium_temperature_k: f64) -> f64 {
    let mass_in_earths = (solid_mass_kg / EARTH_MASS_KG).clamp(0.01, 100.0);
    let thermal_ratio = (equilibrium_temperature_k / 255.0).clamp(0.1, 4.0);
    // A small accessible fraction of the bulk volatile reservoir is degassed.
    // Thermal activity raises release; weak gravity strongly limits retained release.
    (1.0e-7 + 1.0e-5 * mass_in_earths.powf(1.2) * thermal_ratio.powi(2))
        .clamp(1.0e-7, 5.0e-4)
}

/// Pure-water equilibrium phase screening based on the IAPWS melting/sublimation
/// curves. This is a phase-boundary test, not a claim that an exposed ocean exists.
fn assess_surface_water_phase(
    water_ice_mass_fraction: f64,
    has_accessible_solid_surface: bool,
    temperature_k: f64,
    pressure_pa: f64,
) -> SurfaceWaterPhaseAssessmentSnapshot {
    let source = "IAPWS R14-08(2011) melting/sublimation curves; IAPWS-95 critical point".to_owned();
    let mut result = SurfaceWaterPhaseAssessmentSnapshot {
        phase: SurfaceWaterPhaseRegime::NoWaterInventory,
        liquid_phase_stable: false,
        water_ice_mass_fraction,
        surface_temperature_k: temperature_k,
        surface_pressure_pa: pressure_pa,
        liquid_pressure_lower_bound_pa: None,
        liquid_pressure_upper_bound_pa: None,
        reference_model: source,
        caveats: vec![
            "Pure-water equilibrium screening only; dissolved salts, antifreeze species, water activity and mixed volatile phases are not resolved.".into(),
            "A liquid-compatible P-T point does not prove an exposed ocean; water-layer depth, crustal sealing, porosity and geochemical accessibility require separate interior evidence.".into(),
            "The surface temperature and pressure are inherited from the current atmospheric model; their uncertainty propagates directly into this phase assessment.".into(),
        ],
    };
    if !water_ice_mass_fraction.is_finite() || water_ice_mass_fraction < 0.01 {
        return result;
    }
    if !has_accessible_solid_surface {
        result.phase = SurfaceWaterPhaseRegime::NoAccessibleSurface;
        return result;
    }
    if !temperature_k.is_finite() || !pressure_pa.is_finite() || temperature_k <= 0.0 || pressure_pa <= 0.0 {
        result.phase = SurfaceWaterPhaseRegime::OutsideReferenceRange;
        return result;
    }
    const TRIPLE_T: f64 = 273.16;
    const TRIPLE_P_PA: f64 = 611.657;
    const CRITICAL_T: f64 = 647.096;
    const CRITICAL_P_PA: f64 = 22.064e6;
    if temperature_k > 715.0 || temperature_k < 130.0 {
        result.phase = SurfaceWaterPhaseRegime::OutsideReferenceRange;
        return result;
    }
    if temperature_k >= CRITICAL_T {
        result.phase = if pressure_pa >= CRITICAL_P_PA {
            SurfaceWaterPhaseRegime::Supercritical
        } else {
            SurfaceWaterPhaseRegime::Vapour
        };
        return result;
    }

    // IAPWS saturation pressure for ordinary liquid water, 273.16 K to Tc.
    let saturation_pressure = if temperature_k >= TRIPLE_T {
        let theta = 1.0 - temperature_k / CRITICAL_T;
        let ln_ratio = CRITICAL_T / temperature_k * (
            -7.85951783 * theta
            + 1.84408259 * theta.powf(1.5)
            - 11.7866497 * theta.powi(3)
            + 22.6807411 * theta.powf(3.5)
            - 15.9618719 * theta.powi(4)
            + 1.80122502 * theta.powf(7.5)
        );
        CRITICAL_P_PA * ln_ratio.exp()
    } else {
        let theta = temperature_k / TRIPLE_T;
        TRIPLE_P_PA * (
            -13.928169 * (1.0 - theta.powf(-1.5))
            + 34.7078238 * (1.0 - theta.powf(-1.25))
        ).exp()
    };

    // Reference-quality IAPWS melting-pressure equations. For 251.165–273.16 K,
    // liquid water occupies the high-pressure interval between the ice-Ih lower
    // boundary and the ice-III/V upper boundary.
    let (lower, upper) = if (251.165..TRIPLE_T).contains(&temperature_k) {
        let theta_i = temperature_k / TRIPLE_T;
        let p_ice_i_mpa = 0.000611657 * (
            1.0
            - 0.626e6 * (1.0 - theta_i.powf(-3.0))
            + 0.197135e6 * (1.0 - theta_i.powf(21.2))
        );
        let p_upper_mpa = if temperature_k <= 256.164 {
            let theta = temperature_k / 251.165;
            209.9 * (1.0 - 0.295252 * (1.0 - theta.powf(60.0)))
        } else {
            let theta = temperature_k / 256.164;
            350.1 * (1.0 - 1.18721 * (1.0 - theta.powf(8.0)))
        };
        (p_ice_i_mpa * 1.0e6, p_upper_mpa * 1.0e6)
    } else if temperature_k < 273.31 {
        let theta = temperature_k / 256.164;
        (saturation_pressure, 350.1 * (1.0 - 1.18721 * (1.0 - theta.powf(8.0))) * 1.0e6)
    } else if temperature_k < 355.0 {
        let theta = temperature_k / 273.31;
        (saturation_pressure, 632.4 * (1.0 - 1.07476 * (1.0 - theta.powf(4.6))) * 1.0e6)
    } else {
        let theta = temperature_k / 355.0;
        let ln_ratio = 1.73683 * (1.0 - theta.powf(-1.0))
            - 0.0544606 * (1.0 - theta.powf(5.0))
            + 0.806106e-7 * (1.0 - theta.powf(22.0));
        (saturation_pressure, 2216.0e6 * ln_ratio.exp())
    };
    result.liquid_pressure_lower_bound_pa = Some(lower);
    result.liquid_pressure_upper_bound_pa = Some(upper);

    result.phase = if pressure_pa < saturation_pressure {
        SurfaceWaterPhaseRegime::Vapour
    } else if temperature_k < 251.165 {
        SurfaceWaterPhaseRegime::IceIh
    } else if temperature_k < TRIPLE_T && pressure_pa < lower {
        SurfaceWaterPhaseRegime::IceIh
    } else if pressure_pa <= upper && pressure_pa >= lower {
        SurfaceWaterPhaseRegime::Liquid
    } else if pressure_pa > upper {
        SurfaceWaterPhaseRegime::HighPressureIce
    } else {
        SurfaceWaterPhaseRegime::Vapour
    };
    result.liquid_phase_stable = result.phase == SurfaceWaterPhaseRegime::Liquid;
    result
}

/// Only a small fraction of equilibrium condensate remains suspended after
/// sedimentation; the rest is treated as rainout in this reduced-order closure.
/// Estimate the mass-weighted equilibrium cloud condensate fraction in the
/// calibrated pressure-coordinate column. This connects the retained volatile
/// inventory to the existing saturation model instead of silently assuming a
/// permanently cloud-free atmosphere.
fn estimate_equilibrium_cloud_condensate_fraction(
    atmosphere: &AtmosphereEvolutionSnapshot,
    calibration: &crate::planetary_atmosphere_calibration::AtmosphericCalibrationSnapshot,
    body_mass_kg: f64,
    body_radius_m: f64,
) -> Result<f64, String> {
    if atmosphere.atmospheric_mass_kg <= 0.0 || calibration.layers.is_empty() {
        return Ok(0.0);
    }
    let inventory = &atmosphere.species_mass_kg;
    let species_total = inventory.hydrogen_helium_kg
        + inventory.water_vapour_kg
        + inventory.carbon_dioxide_kg
        + inventory.nitrogen_kg;
    if !species_total.is_finite() || species_total <= 0.0 {
        return Ok(0.0);
    }

    let water_fraction = (inventory.water_vapour_kg / species_total).clamp(0.0, 1.0);
    let co2_fraction = (inventory.carbon_dioxide_kg / species_total).clamp(0.0, 1.0);
    if water_fraction + co2_fraction <= 0.0 {
        return Ok(0.0);
    }
    let hhe_fraction = (inventory.hydrogen_helium_kg / species_total).clamp(0.0, 1.0);
    let nitrogen_fraction = (inventory.nitrogen_kg / species_total).clamp(0.0, 1.0);
    let gravity = GRAVITATIONAL_CONSTANT * body_mass_kg / body_radius_m.powi(2);
    let area = 4.0 * std::f64::consts::PI * body_radius_m.powi(2);
    if !gravity.is_finite() || gravity <= 0.0 || !area.is_finite() || area <= 0.0 {
        return Err("Cloud calibration requires finite positive gravity and surface area.".into());
    }

    let mut condensation_layers = Vec::with_capacity(calibration.layers.len());
    let mut total_column_mass = 0.0;
    for layer in &calibration.layers {
        let layer_mass = area * (layer.bottom_pressure_pa - layer.top_pressure_pa) / gravity;
        if !layer_mass.is_finite() || layer_mass <= 0.0 {
            return Err(format!("Cloud calibration produced an invalid pressure-column mass in layer {}.", layer.index));
        }
        let water_mass = layer_mass * water_fraction;
        let co2_mass = layer_mass * co2_fraction;
        let dry_mass = (layer_mass - water_mass - co2_mass).max(0.0);
        let dry_moles = layer_mass * (
            0.75 * hhe_fraction / 2.016e-3
                + 0.25 * hhe_fraction / 4.0026e-3
                + nitrogen_fraction / 28.0134e-3
        );
        let dry_mean_molecular_mass = if dry_mass > 0.0 && dry_moles > 0.0 {
            dry_mass / dry_moles
        } else {
            0.029
        };
        condensation_layers.push(crate::planetary_atmosphere::AtmosphericCondensationLayerInput {
            id: format!("cloud-calibration-layer-{}", layer.index),
            pressure_pa: (layer.top_pressure_pa * layer.bottom_pressure_pa).sqrt(),
            temperature_k: 0.5 * (layer.top_temperature_k + layer.bottom_temperature_k),
            dry_gas_mass_kg: dry_mass,
            dry_gas_mean_molecular_mass_kg_per_mol: dry_mean_molecular_mass,
            condensables: vec![
                crate::planetary_atmosphere::CondensableInventoryInput {
                    species: crate::planetary_atmosphere::CondensableSpecies::Water,
                    total_mass_kg: water_mass,
                    initial_vapour_mass_kg: water_mass,
                },
                crate::planetary_atmosphere::CondensableInventoryInput {
                    species: crate::planetary_atmosphere::CondensableSpecies::CarbonDioxide,
                    total_mass_kg: co2_mass,
                    initial_vapour_mass_kg: co2_mass,
                },
            ],
        });
        total_column_mass += layer_mass;
    }

    let condensation = crate::planetary_atmosphere::evaluate_atmospheric_condensation(
        &crate::planetary_atmosphere::AtmosphericCondensationInput {
            body_id: atmosphere.id.clone(),
            layers: condensation_layers,
        },
    )?;
    let condensed_mass = condensation.total_condensate_mass_kg;
    if !condensed_mass.is_finite() || condensed_mass < 0.0 || total_column_mass <= 0.0 {
        return Err("Cloud calibration produced an invalid condensate mass ledger.".into());
    }
    Ok((condensed_mass / total_column_mass * crate::planetary_atmosphere::CLOUD_SUSPENDED_CONDENSATE_FRACTION).clamp(0.0, 1.0))
}

fn assess_surface_environment(
    classification: &PlanetClassificationResult,
    atmosphere: &AtmosphereEvolutionSnapshot,
    total_mass_kg: f64,
    radius_m: f64,
    composition: &PostProcessingComposition,
) -> Result<PlanetSurfaceEnvironmentSnapshot, String> {
    positive(total_mass_kg, "surfaceEnvironment.totalMassKg")?;
    positive(radius_m, "surfaceEnvironment.radiusM")?;
    let gravity = GRAVITATIONAL_CONSTANT * total_mass_kg / radius_m.powi(2);
    let area = 4.0 * std::f64::consts::PI * radius_m.powi(2);
    let atmosphere_mass = atmosphere.atmospheric_mass_kg;
    use crate::planet_classification::PlanetClass;
    let has_solid_surface = !matches!(&classification.classification,
        PlanetClass::MiniNeptune | PlanetClass::IceGiant | PlanetClass::GasGiant);
    let pressure_boundary_is_reference = !has_solid_surface && atmosphere_mass > 0.0;
    let pressure = if atmosphere_mass > 0.0 {
        if pressure_boundary_is_reference { 1.0e5 } else { atmosphere_mass * gravity / area }
    } else { 0.0 };
    let species = &atmosphere.species_mass_kg;
    let fraction = |mass: f64| if atmosphere_mass > 0.0 { (mass / atmosphere_mass).clamp(0.0, 1.0) } else { 0.0 };
    let hhe = fraction(species.hydrogen_helium_kg);
    let water = fraction(species.water_vapour_kg);
    let co2 = fraction(species.carbon_dioxide_kg);
    let nitrogen = fraction(species.nitrogen_kg);
    // Below 1 Pa the residual gas column is treated as effectively airless.
    let has_atmosphere = atmosphere_mass > 0.0 && pressure >= 1.0;
    let pressure_regime = if !has_atmosphere { PlanetAtmospherePressureRegime::Airless }
        else if pressure < 1.0 { PlanetAtmospherePressureRegime::Tenuous }
        else if pressure < 1.0e4 { PlanetAtmospherePressureRegime::Thin }
        else if pressure < 1.0e6 { PlanetAtmospherePressureRegime::Moderate }
        else if pressure < 1.0e8 { PlanetAtmospherePressureRegime::Dense }
        else { PlanetAtmospherePressureRegime::Extreme };
    use crate::planetary_atmosphere::{AtmosphericConstituent, AtmosphericConstituentFraction};
    let mut calibrated_composition = Vec::new();
    if hhe > 0.0 {
        calibrated_composition.push(AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Hydrogen, mass_fraction: 0.75 * hhe });
        calibrated_composition.push(AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Helium, mass_fraction: 0.25 * hhe });
    }
    for (constituent, mass_fraction) in [
        (AtmosphericConstituent::WaterVapour, water),
        (AtmosphericConstituent::CarbonDioxide, co2),
        (AtmosphericConstituent::Nitrogen, nitrogen),
    ] {
        if mass_fraction > 0.0 { calibrated_composition.push(AtmosphericConstituentFraction { constituent, mass_fraction }); }
    }
    let calibration_input = crate::planetary_atmosphere_calibration::AtmosphericCalibrationInput {
        body_id: classification.id.clone(), body_mass_kg: total_mass_kg, body_radius_m: radius_m,
        atmosphere_mass_kg: atmosphere_mass, equilibrium_temperature_k: atmosphere.equilibrium_temperature_k,
        surface_boundary_available: has_solid_surface, composition: calibrated_composition,
        cloud_condensate_mass_fraction: Some(0.0),
        cloud_particle_radius_m: Some(crate::planetary_atmosphere::EFFECTIVE_CLOUD_PARTICLE_RADIUS_M),
        cloud_particle_density_kg_m3: Some(crate::planetary_atmosphere::EFFECTIVE_CLOUD_PARTICLE_DENSITY_KG_M3), layer_count: Some(16),
    };
    // First resolve the gas-only thermal profile, then evaluate water/CO2 saturation
    // against its actual pressure and temperature layers. Recalibrate once with the
    // resulting column-mean condensate fraction so cloud extinction affects the
    // greenhouse estimate without inventing cloud mass.
    let clear_sky_calibration =
        crate::planetary_atmosphere_calibration::calibrate_atmosphere(&calibration_input)?;
    let cloud_fraction = estimate_equilibrium_cloud_condensate_fraction(
        atmosphere, &clear_sky_calibration, total_mass_kg, radius_m,
    )?;
    let mut cloudy_input = calibration_input;
    cloudy_input.cloud_condensate_mass_fraction = Some(cloud_fraction);
    let atmospheric_calibration =
        crate::planetary_atmosphere_calibration::calibrate_atmosphere(&cloudy_input)?;
    let optical_depth = atmospheric_calibration.total_optical_depth;
    let surface_temperature = atmospheric_calibration.estimated_surface_temperature_k;
    let temperature = surface_temperature.unwrap_or(atmosphere.equilibrium_temperature_k);
    let mass_earth = total_mass_kg / EARTH_MASS_KG;
    let radius_earth = radius_m / 6.371e6;
    let temperate = has_solid_surface && has_atmosphere && pressure >= 1.0e4
        && (250.0..=340.0).contains(&temperature);
    let water_phase_assessment = assess_surface_water_phase(
        composition.water_ice, has_solid_surface, temperature, pressure,
    );
    // Surface P-T alone is only a hypothetical pure-water screen. Actual accessibility
    // is resolved later against the differentiated interior's outermost water layer.
    let water_compatible = false;
    let earth_like = has_solid_surface && (0.5..=2.0).contains(&mass_earth)
        && (0.8..=1.25).contains(&radius_earth)
        && (3.0e4..=3.0e5).contains(&pressure)
        && (250.0..=320.0).contains(&temperature)
        && atmosphere.gas_envelope_mass_kg / total_mass_kg < 0.01
        && composition.water_ice >= 0.01;
    Ok(PlanetSurfaceEnvironmentSnapshot {
        atmosphere_present: has_atmosphere,
        pressure_boundary_is_reference,
        pressure_regime,
        surface_pressure_pa: pressure,
        surface_pressure_bar: pressure / 1.0e5,
        surface_gravity_m_s2: gravity,
        equilibrium_temperature_k: atmosphere.equilibrium_temperature_k,
        estimated_surface_temperature_k: surface_temperature,
        greenhouse_optical_depth: optical_depth,
        atmospheric_calibration: atmospheric_calibration.clone(),
        line_by_line: None,
        hydrogen_helium_mass_fraction_of_planet: atmosphere.gas_envelope_mass_kg / total_mass_kg,
        water_vapour_mass_fraction_of_atmosphere: water,
        carbon_dioxide_mass_fraction_of_atmosphere: co2,
        nitrogen_mass_fraction_of_atmosphere: nitrogen,
        has_accessible_solid_surface: has_solid_surface,
        temperate_surface_candidate: temperate,
        surface_liquid_water_compatible: water_compatible,
        water_phase_assessment,
        water_layer_accessibility_assessment: None,
        earth_like_surface_candidate: earth_like,
        caveats: vec![
            "Planet class is based on bulk composition and H/He envelope; atmosphere presence and pressure are independent properties.".into(),
            if pressure_boundary_is_reference { "Gas and ice giants report pressure at a 1-bar reference level because they have no solid surface; total envelope mass is not treated as a surface column.".into() } else { "Solid-surface pressure is derived hydrostatically from retained atmospheric mass and surface gravity.".into() },
            "Surface temperature uses composition-weighted grey opacity, pressure broadening, equilibrium water/CO2 cloud condensate and a dry-adiabatic vertical closure; line-by-line transfer and moist convection remain outside this model.".into(),
            if atmospheric_calibration.cloud_optical_depth > 0.0 {
                "Cloud optical depth is derived from equilibrium water/CO2 condensate; only 0.1% is retained in the optically active suspended column as a provisional sedimentation/rainout closure, while particle-size distributions and cloud coverage remain unresolved.".into()
            } else {
                "The supplied retained volatile inventory and resolved temperature profile produced no equilibrium water/CO2 condensate; cloud optical depth is therefore zero rather than synthetically populated.".into()
            },
            "Liquid-water compatibility uses pure-water IAPWS P-T phase boundaries; it indicates thermodynamic compatibility, not proof of an exposed ocean or habitable conditions.".into(),
            "Water-layer depth, crustal sealing, salinity, water activity, high-pressure fluid mixtures and geochemical accessibility are not resolved.".into(),
            if has_solid_surface { "A solid surface is treated as accessible for this bulk class; topography, pressure-dependent phase changes and local surface weather are not resolved.".into() }
            else { "A deep volatile/H/He envelope has no accessible solid surface in this assessment; equilibrium temperature is reported instead of a solid-surface temperature.".into() },
        ],
    })
}

#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct LineByLineBatchDiagnostics {
    pub body_count:usize,
    pub resolved_atmosphere_count:usize,
    pub trace_atmosphere_count:usize,
    pub airless_count:usize,
    pub total_catalogue_line_count:usize,
    pub total_applied_line_count:usize,
    pub total_incident_band_flux_w_m2:f64,
    pub total_absorbed_band_flux_w_m2:f64,
    pub total_outgoing_thermal_band_flux_w_m2:f64,
    pub total_downward_thermal_band_flux_w_m2:f64,
}

/// Apply the same real spectroscopic catalogue to every body in a post-processing
/// snapshot. Callers provide each body's stellar orbital distance (satellites use
/// their parent system's star distance, not their local satellite orbit).
pub fn apply_line_by_line_spectroscopy_to_snapshot(
    snapshot:&mut PlanetaryPostProcessingSnapshot,
    stellar:crate::planetary_line_by_line::StellarBlackbodyBoundary,
    orbital_distances_m_by_body_id:&std::collections::BTreeMap<String,f64>,
    catalogue:&crate::planetary_line_by_line::SpectroscopicLineCatalog,
    grid:crate::planetary_line_by_line::LineByLineSpectralGridSpec,
)->Result<LineByLineBatchDiagnostics,String>{
    apply_line_by_line_spectroscopy_to_snapshot_internal(snapshot,stellar,orbital_distances_m_by_body_id,catalogue,None,grid)
}

pub fn apply_line_by_line_spectroscopy_to_snapshot_with_cia(
    snapshot:&mut PlanetaryPostProcessingSnapshot,
    stellar:crate::planetary_line_by_line::StellarBlackbodyBoundary,
    orbital_distances_m_by_body_id:&std::collections::BTreeMap<String,f64>,
    catalogue:&crate::planetary_line_by_line::SpectroscopicLineCatalog,
    cia_catalogue:&crate::planetary_line_by_line::CollisionInducedAbsorptionCatalog,
    grid:crate::planetary_line_by_line::LineByLineSpectralGridSpec,
)->Result<LineByLineBatchDiagnostics,String>{
    apply_line_by_line_spectroscopy_to_snapshot_internal(snapshot,stellar,orbital_distances_m_by_body_id,catalogue,Some(cia_catalogue),grid)
}

fn apply_line_by_line_spectroscopy_to_snapshot_internal(
    snapshot:&mut PlanetaryPostProcessingSnapshot,
    stellar:crate::planetary_line_by_line::StellarBlackbodyBoundary,
    orbital_distances_m_by_body_id:&std::collections::BTreeMap<String,f64>,
    catalogue:&crate::planetary_line_by_line::SpectroscopicLineCatalog,
    cia_catalogue:Option<&crate::planetary_line_by_line::CollisionInducedAbsorptionCatalog>,
    grid:crate::planetary_line_by_line::LineByLineSpectralGridSpec,
)->Result<LineByLineBatchDiagnostics,String>{
    let mut diagnostics=LineByLineBatchDiagnostics{
        body_count:0,resolved_atmosphere_count:0,trace_atmosphere_count:0,airless_count:0,
        total_catalogue_line_count:0,total_applied_line_count:0,total_incident_band_flux_w_m2:0.0,
        total_absorbed_band_flux_w_m2:0.0,total_outgoing_thermal_band_flux_w_m2:0.0,
        total_downward_thermal_band_flux_w_m2:0.0,
    };
    for body in &mut snapshot.bodies {
        diagnostics.body_count+=1;
        let Some(surface)=body.surface_environment.as_mut() else {
            diagnostics.airless_count+=1;
            continue;
        };
        let orbital_distance=orbital_distances_m_by_body_id.get(&body.id)
            .copied().unwrap_or(body.semi_major_axis_m);
        let surface_temperature=surface.estimated_surface_temperature_k
            .unwrap_or(body.atmosphere.equilibrium_temperature_k);
        let input=if let Some(cia)=cia_catalogue {
            crate::planetary_line_by_line::build_line_by_line_input_from_calibration_with_cia(
                &body.id,&surface.atmospheric_calibration,&body.atmosphere,surface_temperature,
                stellar,orbital_distance,catalogue,cia,grid,
            )?
        }else{
            crate::planetary_line_by_line::build_line_by_line_input_from_calibration(
                &body.id,&surface.atmospheric_calibration,&body.atmosphere,surface_temperature,
                stellar,orbital_distance,catalogue,grid,
            )?
        };
        let result=crate::planetary_line_by_line::solve_line_by_line_transmission(&input)?;
        if surface.atmospheric_calibration.atmosphere_present {
            diagnostics.resolved_atmosphere_count+=1;
        } else if body.atmosphere.atmospheric_mass_kg>0.0 {
            diagnostics.trace_atmosphere_count+=1;
        } else {
            diagnostics.airless_count+=1;
        }
        diagnostics.total_catalogue_line_count+=result.line_count;
        diagnostics.total_applied_line_count+=result.applied_line_count;
        diagnostics.total_incident_band_flux_w_m2+=result.incident_band_flux_w_m2;
        diagnostics.total_absorbed_band_flux_w_m2+=result.absorbed_band_flux_w_m2;
        diagnostics.total_outgoing_thermal_band_flux_w_m2+=result.outgoing_thermal_band_flux_w_m2;
        diagnostics.total_downward_thermal_band_flux_w_m2+=result.downward_thermal_band_flux_w_m2;
        surface.line_by_line=Some(result.summary());
    }
    Ok(diagnostics)
}

/// Attach the resolved interior water-layer geometry and phase state to the
/// surface assessment. Bulk water inventory alone must never imply an exposed ocean.
fn apply_water_layer_accessibility_assessment(
    surface: &mut PlanetSurfaceEnvironmentSnapshot,
    interior_profile: &crate::planetary_interior_phases::PlanetaryInteriorPhaseProfile,
    solid_surface_radius_m: f64,
    solid_mass_kg: f64,
    water_ice_mass_fraction: f64,
) {
    use crate::planetary_interior_phases::InteriorPhaseKind;
    use crate::planetary_physics::InteriorLayerKind;
    let mut water_samples = interior_profile.samples.iter()
        .enumerate()
        .filter(|(_, sample)| sample.layer == InteriorLayerKind::VolatileRichLayer)
        .collect::<Vec<_>>();
    water_samples.sort_by(|(_,a),(_,b)|a.radius_m.total_cmp(&b.radius_m));
    let mut liquid_count = 0usize;
    let mut max_contiguous_liquid = 0usize;
    let mut current_contiguous_liquid = 0usize;
    let mut ice_vi_count = 0usize;
    let mut ice_vii_count = 0usize;
    let mut superionic_count = 0usize;
    for (_, sample) in &water_samples {
        match sample.dominant_phase {
            InteriorPhaseKind::LiquidWater => {
                liquid_count += 1;
                current_contiguous_liquid += 1;
                max_contiguous_liquid = max_contiguous_liquid.max(current_contiguous_liquid);
            }
            InteriorPhaseKind::HighPressureWaterIceVi => {
                ice_vi_count += 1;
                current_contiguous_liquid = 0;
            }
            InteriorPhaseKind::HighPressureWaterIceVii => {
                ice_vii_count += 1;
                current_contiguous_liquid = 0;
            }
            InteriorPhaseKind::SuperionicWater => {
                superionic_count += 1;
                current_contiguous_liquid = 0;
            }
            _ => current_contiguous_liquid = 0,
        }
    }
    let outermost = water_samples.last();
    let (outer_radius, outer_pressure, outer_temperature, outer_phase, shell_thickness, water_layer_outer_boundary_radius) =
        if let Some((outer_index, sample)) = outermost {
            let next_non_water = interior_profile.samples.iter()
                .filter(|candidate| candidate.radius_m > sample.radius_m
                    && candidate.layer != InteriorLayerKind::VolatileRichLayer)
                .min_by(|a,b|a.radius_m.total_cmp(&b.radius_m));
            let boundary_radius = if let Some(next_sample)=next_non_water {
                0.5*(sample.radius_m+next_sample.radius_m)
            } else { solid_surface_radius_m };
            let thickness=(solid_surface_radius_m-boundary_radius).max(0.0);
            (Some(sample.radius_m),Some(sample.pressure_pa),Some(sample.temperature_k),
                Some(sample.dominant_phase),Some(thickness),Some(boundary_radius))
        } else {
            (None,None,None,None,None,None)
        };
    let mut liquid_segment: Vec<(usize,&crate::planetary_interior_phases::InteriorPhaseSample)> = Vec::new();
    let mut segments: Vec<Vec<(usize,&crate::planetary_interior_phases::InteriorPhaseSample)>> = Vec::new();
    for (index,(_,sample)) in water_samples.iter().enumerate() {
        if sample.dominant_phase==InteriorPhaseKind::LiquidWater {
            liquid_segment.push((index,*sample));
        } else if !liquid_segment.is_empty() {
            segments.push(std::mem::take(&mut liquid_segment));
        }
    }
    if !liquid_segment.is_empty() { segments.push(liquid_segment); }
    let outer_liquid_segment=segments.into_iter().max_by(|a,b|
        a.last().unwrap().1.radius_m.total_cmp(&b.last().unwrap().1.radius_m));
    let mut liquid_thickness=0.0;
    let mut liquid_mass=0.0;
    let mut liquid_top_pressure=None;
    let mut liquid_base_pressure=None;
    let mut liquid_top_temperature=None;
    let mut liquid_base_temperature=None;
    if let Some(segment)=outer_liquid_segment {
        let first_index=segment.first().unwrap().0;
        let last_index=segment.last().unwrap().0;
        let first_sample=segment.first().unwrap().1;
        let last_sample=segment.last().unwrap().1;
        let inner_boundary=if first_index>0 {
            0.5*(water_samples[first_index-1].1.radius_m+first_sample.radius_m)
        } else { first_sample.radius_m };
        let outer_boundary=if last_index+1<water_samples.len() {
            0.5*(last_sample.radius_m+water_samples[last_index+1].1.radius_m)
        } else { water_layer_outer_boundary_radius.unwrap_or(solid_surface_radius_m) };
        liquid_thickness=(outer_boundary-inner_boundary).max(0.0);
        liquid_top_pressure=Some(last_sample.pressure_pa);
        liquid_base_pressure=Some(first_sample.pressure_pa);
        liquid_top_temperature=Some(last_sample.temperature_k);
        liquid_base_temperature=Some(first_sample.temperature_k);
        for (index,sample) in segment {
            let inner=if index>0 {
                0.5*(water_samples[index-1].1.radius_m+sample.radius_m)
            } else { inner_boundary };
            let outer=if index+1<water_samples.len() {
                0.5*(sample.radius_m+water_samples[index+1].1.radius_m)
            } else { water_layer_outer_boundary_radius.unwrap_or(solid_surface_radius_m) };
            let shell_volume=(4.0/3.0)*std::f64::consts::PI*(outer.powi(3)-inner.powi(3)).max(0.0);
            liquid_mass+=shell_volume*sample.phase_adjusted_density_kg_m3;
        }
    }
    let water_inventory_mass=solid_mass_kg*water_ice_mass_fraction.max(0.0);
    let liquid_inventory_fraction=if water_inventory_mass>0.0 {
        (liquid_mass/water_inventory_mass).clamp(0.0,1.0)
    } else {0.0};
    let has_water_layer = !water_samples.is_empty() && water_ice_mass_fraction >= 0.01;
    let subsurface_liquid_candidate = has_water_layer && max_contiguous_liquid >= 2;
    let surface_water_accessible = has_water_layer
        && outer_phase == Some(InteriorPhaseKind::LiquidWater)
        && shell_thickness.map(|thickness|thickness<=1_000.0).unwrap_or(false);
    surface.surface_liquid_water_compatible = surface_water_accessible;
    surface.earth_like_surface_candidate = surface.earth_like_surface_candidate && surface_water_accessible;
    surface.water_layer_accessibility_assessment = Some(WaterLayerAccessibilityAssessmentSnapshot {
        has_water_layer,
        water_ice_mass_fraction,
        water_layer_sample_count:water_samples.len(),
        liquid_water_sample_count:liquid_count,
        maximum_contiguous_liquid_samples:max_contiguous_liquid,
        high_pressure_water_ice_vi_sample_count:ice_vi_count,
        high_pressure_water_ice_vii_sample_count:ice_vii_count,
        superionic_water_sample_count:superionic_count,
        outermost_water_layer_radius_m:outer_radius,
        estimated_overlying_solid_shell_thickness_m:shell_thickness,
        outermost_water_layer_pressure_pa:outer_pressure,
        outermost_water_layer_temperature_k:outer_temperature,
        outermost_water_layer_phase:outer_phase,
        liquid_water_layer_thickness_m:liquid_thickness,
        liquid_water_layer_mass_kg:liquid_mass,
        water_inventory_mass_kg:water_inventory_mass,
        liquid_water_inventory_mass_fraction:liquid_inventory_fraction,
        liquid_water_layer_top_pressure_pa:liquid_top_pressure,
        liquid_water_layer_base_pressure_pa:liquid_base_pressure,
        liquid_water_layer_top_temperature_k:liquid_top_temperature,
        liquid_water_layer_base_temperature_k:liquid_base_temperature,
        surface_water_accessible,
        subsurface_liquid_water_candidate:subsurface_liquid_candidate,
        caveats:vec![
            "Water-layer accessibility is inferred from the radial interior samples; shell thickness is an approximate cell-centre boundary estimate.".into(),
            "A subsurface liquid candidate requires at least two contiguous liquid-water samples; this is not an ocean-dynamics or habitability model.".into(),
            "Surface water is marked accessible only when the outermost resolved water layer is liquid and the overlying solid shell is no thicker than 1 km.".into(),
        ],
    });
}

fn default_stellar_metallicity_solar() -> f64 { 1.0 }

fn positive(v: f64, name: &str) -> Result<(), String> {
    if !v.is_finite() || v <= 0.0 { Err(format!("{name} must be finite and positive.")) } else { Ok(()) }
}
fn non_negative(v: f64, name: &str) -> Result<(), String> {
    if !v.is_finite() || v < 0.0 { Err(format!("{name} must be finite and non-negative.")) } else { Ok(()) }
}
fn equilibrium_temperature_k(luminosity_w: f64, semi_major_axis_m: f64) -> f64 {
    (luminosity_w * 0.7 / (16.0 * std::f64::consts::PI * STEFAN_BOLTZMANN * semi_major_axis_m.powi(2))).powf(0.25)
}

/// Estimate a static bulk radius from separately accounted solid and envelope volumes.
/// The envelope mean density is a game-scale closure, not a resolved H/He EOS.
fn estimate_bulk_density_and_radius(
    total_mass_kg: f64,
    solid_mass_kg: f64,
    envelope_mass_kg: f64,
    solid_density_kg_m3: f64,
    equilibrium_temperature_k: f64,
) -> Result<(f64, f64), String> {
    positive(total_mass_kg, "totalMassKg")?;
    positive(solid_mass_kg, "solidMassKg")?;
    non_negative(envelope_mass_kg, "envelopeMassKg")?;
    positive(solid_density_kg_m3, "solidDensityKgM3")?;
    positive(equilibrium_temperature_k, "equilibriumTemperatureK")?;
    if (solid_mass_kg + envelope_mass_kg - total_mass_kg).abs() > total_mass_kg.max(1.0) * 1.0e-8 {
        return Err("Solid and envelope masses must close before radius estimation.".into());
    }
    let mass_earth = total_mass_kg / EARTH_MASS_KG;
    let envelope_reference_density = if mass_earth >= 50.0 { 700.0 }
        else if mass_earth >= 10.0 { 450.0 }
        else if mass_earth >= 2.0 { 300.0 }
        else { 180.0 };
    let temperature_expansion = (equilibrium_temperature_k / 300.0).powf(0.15).clamp(0.75, 2.0);
    let envelope_mean_density = envelope_reference_density / temperature_expansion;
    let solid_volume = solid_mass_kg / solid_density_kg_m3;
    let envelope_volume = if envelope_mass_kg > 0.0 { envelope_mass_kg / envelope_mean_density } else { 0.0 };
    let total_volume = solid_volume + envelope_volume;
    positive(total_volume, "planetaryTotalVolumeM3")?;
    let density = total_mass_kg / total_volume;
    let radius = (3.0 * total_volume / (4.0 * std::f64::consts::PI)).cbrt();
    Ok((density, radius))
}
fn validate_composition(c: &PostProcessingComposition, id: &str) -> Result<(), String> {
    let v = [c.iron, c.silicates, c.water_ice, c.carbonaceous];
    if v.iter().any(|x| !x.is_finite() || *x < 0.0 || *x > 1.0) || (v.iter().sum::<f64>() - 1.0).abs() > 1e-6 {
        return Err(format!("Embryo {id} solidComposition fractions must be in [0,1] and sum to 1."));
    }
    Ok(())
}
fn gas_supply_at(
    input: &PlanetaryPostProcessingInput,
    body: &PostProcessingEmbryo,
    gas_available_kg: f64,
    disk_gas_lifetime_seconds: f64,
) -> Result<(f64, f64), String> {
    let mut cell = input.radial_edges_m.len() - 2;
    for index in 0..input.radial_edges_m.len() - 1 {
        if body.semi_major_axis_m >= input.radial_edges_m[index] && body.semi_major_axis_m < input.radial_edges_m[index + 1] {
            cell = index;
            break;
        }
    }
    let temperature = input.temperature_k[cell];
    let sigma = input.gas_surface_density_kg_m2[cell];
    positive(temperature, &format!("temperatureK[{cell}]"))?;
    non_negative(sigma, &format!("gasSurfaceDensityKgM2[{cell}]"))?;
    let sound_speed = (1.380649e-23 * temperature / (2.34 * 1.67262192369e-27)).sqrt();
    let omega = (6.6743e-11 * input.stellar_mass_kg / body.semi_major_axis_m.powi(3)).sqrt();
    let scale_height = sound_speed / omega;
    let aspect_ratio = scale_height / body.semi_major_axis_m;
    let viscosity = input.disk_alpha_viscosity * sound_speed * scale_height;
    let unperturbed = 3.0 * std::f64::consts::PI * viscosity * sigma;
    let mass_ratio = body.mass_kg / input.stellar_mass_kg;
    let gap_parameter = mass_ratio.powi(2) /
        (input.disk_alpha_viscosity * aspect_ratio.max(1e-6).powi(5));
    let gap_reduction = 1.0 / (1.0 + 0.04 * gap_parameter);
    let local_supply = unperturbed * gap_reduction;
    let finite_rate = if disk_gas_lifetime_seconds > 0.0 { gas_available_kg / disk_gas_lifetime_seconds } else { 0.0 };
    Ok((local_supply.min(finite_rate), gap_reduction))
}
fn build_structure(
    body_id: &str,
    interior: &InteriorModelSnapshot,
    atmosphere: &AtmosphereEvolutionSnapshot,
    composition: &PostProcessingComposition,
) -> Result<CelestialBodyStructureSnapshot, String> {
    let mut layers = Vec::new();
    for layer in &interior.layers {
        let samples: Vec<_> = interior.radial_profile.iter().filter(|s| s.layer == layer.kind).collect();
        let mean_temperature = if samples.is_empty() { None } else {
            Some(samples.iter().map(|s| s.temperature_k).sum::<f64>() / samples.len() as f64)
        };
        let mean_pressure = if samples.is_empty() { None } else {
            Some(samples.iter().map(|s| s.pressure_pa).sum::<f64>() / samples.len() as f64)
        };
        let composition_fractions = match &layer.kind {
            InteriorLayerKind::IronCore => vec![CelestialMaterialFraction { material_id: "iron".into(), mass_fraction: 1.0 }],
            InteriorLayerKind::SilicateMantle => vec![CelestialMaterialFraction { material_id: "silicates".into(), mass_fraction: 1.0 }],
            InteriorLayerKind::VolatileRichLayer => {
                let total = composition.water_ice + composition.carbonaceous;
                if total <= 0.0 { return Err(format!("Body {body_id} has an empty volatile layer.")); }
                vec![
                    CelestialMaterialFraction { material_id: "water-ice".into(), mass_fraction: composition.water_ice / total },
                    CelestialMaterialFraction { material_id: "carbonaceous".into(), mass_fraction: composition.carbonaceous / total },
                ]
            }
        };
        layers.push(CelestialStructureLayerInput {
            id: match &layer.kind { InteriorLayerKind::IronCore => "iron-core", InteriorLayerKind::SilicateMantle => "silicate-mantle", InteriorLayerKind::VolatileRichLayer => "volatile-rich-layer" }.into(),
            mass_kg: layer.mass_kg,
            phase: if layer.kind == InteriorLayerKind::VolatileRichLayer { MaterialPhase::Mixed } else { MaterialPhase::Solid },
            bulk_density_kg_m3: Some(layer.mean_density_kg_m3),
            temperature_k: mean_temperature,
            pressure_pa: mean_pressure,
            composition: composition_fractions,
        });
    }
    if atmosphere.atmospheric_mass_kg > 0.0 {
        let a = atmosphere.atmospheric_mass_kg;
        let s = &atmosphere.species_mass_kg;
        layers.push(CelestialStructureLayerInput {
            id: "atmosphere".into(), mass_kg: a, phase: MaterialPhase::Gas,
            bulk_density_kg_m3: None, temperature_k: Some(atmosphere.equilibrium_temperature_k), pressure_pa: None,
            composition: vec![
                CelestialMaterialFraction { material_id: "hydrogen-helium".into(), mass_fraction: s.hydrogen_helium_kg / a },
                CelestialMaterialFraction { material_id: "water-vapour".into(), mass_fraction: s.water_vapour_kg / a },
                CelestialMaterialFraction { material_id: "carbon-dioxide".into(), mass_fraction: s.carbon_dioxide_kg / a },
                CelestialMaterialFraction { material_id: "nitrogen".into(), mass_fraction: s.nitrogen_kg / a },
            ],
        });
    }
    build_celestial_body_structure(&CelestialBodyStructureInput {
        body_id: body_id.into(), body_kind: CelestialBodyKind::Planet,
        geometry: if atmosphere.atmospheric_mass_kg > 0.0 { crate::planetary_physics::StructureGeometry::Unresolved } else { crate::planetary_physics::StructureGeometry::Spherical },
        total_mass_kg: atmosphere.final_planet_mass_kg, layers, relative_mass_tolerance: None,
    })
}
fn build_giant_envelope_snapshot(
    body_id: &str,
    classification: &PlanetClassificationResult,
    total_mass_kg: f64,
    physical_radius_m: f64,
    solid_mass_kg: f64,
    composition: &PostProcessingComposition,
    atmosphere: &AtmosphereEvolutionSnapshot,
) -> Result<Option<crate::planetary_giant_envelope::GiantEnvelopeSnapshot>, String> {
    use crate::planet_classification::PlanetClass;
    use crate::planetary_giant_envelope::{build_giant_planet_envelope, GiantEnvelopeInput, GiantEnvelopeRegime};

    let regime = match &classification.classification {
        PlanetClass::GasGiant => GiantEnvelopeRegime::GasGiant,
        PlanetClass::IceGiant => GiantEnvelopeRegime::IceGiant,
        PlanetClass::MiniNeptune => GiantEnvelopeRegime::MiniNeptune,
        _ => return Ok(None),
    };
    let species = &atmosphere.species_mass_kg;
    let snapshot = build_giant_planet_envelope(&GiantEnvelopeInput {
        body_id: body_id.into(),
        regime,
        total_mass_kg,
        radius_m: physical_radius_m,
        solid_mass_kg,
        iron_mass_kg: solid_mass_kg * composition.iron,
        silicate_mass_kg: solid_mass_kg * composition.silicates,
        water_ice_mass_kg: solid_mass_kg * composition.water_ice,
        carbonaceous_mass_kg: solid_mass_kg * composition.carbonaceous,
        envelope_mass_kg: atmosphere.atmospheric_mass_kg,
        equilibrium_temperature_k: atmosphere.equilibrium_temperature_k,
        intrinsic_temperature_k: None,
        hydrogen_helium_mass_kg: species.hydrogen_helium_kg,
        water_vapour_mass_kg: species.water_vapour_kg,
        carbon_dioxide_mass_kg: species.carbon_dioxide_kg,
        nitrogen_mass_kg: species.nitrogen_kg,
    })?;
    Ok(Some(snapshot))
}

/// Build the unified hydrostatic solid-interior/H-He structure for classified gas and ice giants.
fn build_unified_giant_structure_snapshot(
    body_id: &str,
    classification: &PlanetClassificationResult,
    total_mass_kg: f64,
    solid_mass_kg: f64,
    composition: &PostProcessingComposition,
    atmosphere: &AtmosphereEvolutionSnapshot,
) -> Result<Option<crate::planetary_giant_eos::UnifiedGiantStructureSnapshot>, String> {
    use crate::planet_classification::PlanetClass;
    use crate::planetary_giant_eos::{
        model_unified_giant_structure, HydrogenHeliumComposition, UnifiedGiantStructureInput,
    };
    if !matches!(
        &classification.classification,
        PlanetClass::GasGiant | PlanetClass::IceGiant
    ) {
        return Ok(None);
    }
    let envelope_mass = atmosphere.atmospheric_mass_kg;
    positive(total_mass_kg, "giantTotalMassKg")?;
    positive(solid_mass_kg, "giantSolidMassKg")?;
    positive(envelope_mass, "giantEnvelopeMassKg")?;
    if (solid_mass_kg + envelope_mass - total_mass_kg).abs()
        > total_mass_kg.max(1.0) * 1.0e-8
    {
        return Err("Unified giant solid and atmospheric envelope masses must close to total mass.".into());
    }
    let hhe_mass = atmosphere.species_mass_kg.hydrogen_helium_kg;
    if !hhe_mass.is_finite() || hhe_mass <= 0.0 || hhe_mass > envelope_mass {
        return Err("A gas/ice giant requires a positive, bounded H/He envelope inventory.".into());
    }
    // Preserve the evolved H/He mass while using a solar-like H:He split for the
    // unresolved bulk H/He species. Water/CO2/N2 and the remaining H/He metals
    // are carried by the heavy-element fraction.
    let hydrogen = 0.71 * hhe_mass / envelope_mass;
    let helium = 0.27 * hhe_mass / envelope_mass;
    let heavy = 1.0 - hydrogen - helium;
    let input = UnifiedGiantStructureInput {
        body_id: body_id.into(),
        total_mass_kg,
        solid_composition: SolidCompositionFractions::from(composition),
        envelope_mass_fraction: envelope_mass / total_mass_kg,
        envelope_composition: HydrogenHeliumComposition {
            hydrogen_mass_fraction: hydrogen,
            helium_mass_fraction: helium,
            heavy_element_mass_fraction: heavy,
        },
        equilibrium_temperature_k: atmosphere.equilibrium_temperature_k,
        intrinsic_temperature_k: None,
        photospheric_pressure_pa: None,
        gas_adiabatic_gradient: None,
        solid_geothermal_gradient_k_per_m: None,
        radial_shell_count_per_layer: Some(12),
        maximum_iterations: Some(60),
    };
    let result = model_unified_giant_structure(&input)?;
    if !result.converged {
        return Err(format!(
            "Unified giant hydrostatic structure did not converge for {body_id}; density residual {:.3e}.",
            result.maximum_relative_density_residual,
        ));
    }
    Ok(Some(result))
}

fn material_composition_input(
    body_id: &str,
    solid_mass_kg: f64,
    composition: &PostProcessingComposition,
) -> PlanetaryMaterialCompositionInput {
    PlanetaryMaterialCompositionInput {
        body_id: body_id.into(),
        solid_mass_kg,
        solid_composition: SolidMaterialMassFractions {
            iron: composition.iron,
            silicates: composition.silicates,
            water_ice: composition.water_ice,
            carbonaceous: composition.carbonaceous,
        },
    }
}

fn atmospheric_elemental_inventory(
    body_id: &str,
    atmosphere: &AtmosphereEvolutionSnapshot,
) -> Result<AtmosphericElementalInventorySnapshot, String> {
    resolve_atmospheric_elemental_inventory(&AtmosphericElementalInventoryInput {
        body_id: body_id.into(),
        hydrogen_helium_mass_kg: atmosphere.species_mass_kg.hydrogen_helium_kg,
        water_vapour_mass_kg: atmosphere.species_mass_kg.water_vapour_kg,
        carbon_dioxide_mass_kg: atmosphere.species_mass_kg.carbon_dioxide_kg,
        nitrogen_mass_kg: atmosphere.species_mass_kg.nitrogen_kg,
    })
}

fn material_inventory(
    body_id: &str,
    atmosphere: &AtmosphereEvolutionSnapshot,
    composition: &PostProcessingComposition,
) -> Result<BodyMaterialInventory, String> {
    let mut reservoirs = Vec::new();
    let solid = atmosphere.solid_mass_kg;
    if solid > 0.0 {
        reservoirs.push(MaterialReservoirInput {
            id: "solid-interior".into(), kind: MaterialReservoirKind::SolidInterior, mass_kg: solid,
            components: vec![
                MaterialComponentMass { id: "iron".into(), mass_kg: solid * composition.iron, phase: MaterialPhase::Solid },
                MaterialComponentMass { id: "silicates".into(), mass_kg: solid * composition.silicates, phase: MaterialPhase::Solid },
                MaterialComponentMass { id: "water-ice".into(), mass_kg: solid * composition.water_ice, phase: MaterialPhase::Mixed },
                MaterialComponentMass { id: "carbonaceous".into(), mass_kg: solid * composition.carbonaceous, phase: MaterialPhase::Solid },
            ],
        });
    }
    if atmosphere.atmospheric_mass_kg > 0.0 {
        let s = &atmosphere.species_mass_kg;
        reservoirs.push(MaterialReservoirInput {
            id: "atmosphere".into(), kind: MaterialReservoirKind::Atmosphere, mass_kg: atmosphere.atmospheric_mass_kg,
            components: vec![
                MaterialComponentMass { id: "hydrogen-helium".into(), mass_kg: s.hydrogen_helium_kg, phase: MaterialPhase::Gas },
                MaterialComponentMass { id: "water-vapour".into(), mass_kg: s.water_vapour_kg, phase: MaterialPhase::Gas },
                MaterialComponentMass { id: "carbon-dioxide".into(), mass_kg: s.carbon_dioxide_kg, phase: MaterialPhase::Gas },
                MaterialComponentMass { id: "nitrogen".into(), mass_kg: s.nitrogen_kg, phase: MaterialPhase::Gas },
            ],
        });
    }
    create_body_material_inventory(&BodyMaterialInventoryInput {
        body_id: body_id.into(), total_mass_kg: atmosphere.final_planet_mass_kg, reservoirs, relative_mass_tolerance: None,
    })
}

const CPD_ACCRETION_INTERIOR_RETENTION_FRACTION: f64 = 0.10;
const PLANETARY_THERMAL_RELAXATION_SECONDS: f64 = 1.0e9 * YEAR_SECONDS;

/// Deposits the retained fraction of CPD accretion energy at its actual epoch,
/// then lets the existing one-zone thermal reservoir radiate that energy away.
fn apply_cpd_accretion_heating(
    thermal: &mut crate::planetary_physics::PlanetaryThermalEvolutionSnapshot,
    solid_mass_kg: f64,
    physical_radius_m: f64,
    accretion_history: &[CircumplanetaryAccretionHistoryFrame],
) -> Result<(), String> {
    if accretion_history.is_empty() { return Ok(()); }
    positive(solid_mass_kg, "cpdThermalSolidMassKg")?;
    positive(physical_radius_m, "cpdThermalPhysicalRadiusM")?;
    let heat_capacity = solid_mass_kg * 1_000.0;
    let surface_area = 4.0 * std::f64::consts::PI * physical_radius_m.powi(2);
    let duration = thermal.final_age_interval_seconds;
    positive(duration, "thermalEvolutionDurationSeconds")?;
    if thermal.history.len() < 2 {
        return Err("Thermal history must contain at least two frames for CPD heating.".into());
    }
    let total_energy = accretion_history.last()
        .map(|frame| frame.cumulative_gravitational_energy_j)
        .unwrap_or(0.0);
    non_negative(total_energy, "cpdAccretionEnergyJ")?;
    let mut previous_time = -1.0_f64;
    let mut previous_energy = 0.0_f64;
    for (index, frame) in accretion_history.iter().enumerate() {
        non_negative(frame.elapsed_time_seconds, &format!("cpdThermalHistory[{index}].elapsedTimeSeconds"))?;
        non_negative(frame.cumulative_gravitational_energy_j, &format!("cpdThermalHistory[{index}].cumulativeEnergyJ"))?;
        if frame.elapsed_time_seconds <= previous_time
            || frame.elapsed_time_seconds > duration * (1.0 + 1.0e-9)
            || frame.cumulative_gravitational_energy_j + 1.0e-10 * previous_energy.max(1.0) < previous_energy {
            return Err(format!("CPD thermal history is non-monotonic or outside the thermal interval at frame {index}."));
        }
        previous_time = frame.elapsed_time_seconds;
        previous_energy = frame.cumulative_gravitational_energy_j;
    }

    let retention = CPD_ACCRETION_INTERIOR_RETENTION_FRACTION;
    let mut deposited_energy_final = 0.0_f64;
    for thermal_frame in &mut thermal.history {
        let mut temperature_increment = 0.0_f64;
        let elapsed = thermal_frame.elapsed_time_seconds;
        for (index, frame) in accretion_history.iter().enumerate() {
            if frame.elapsed_time_seconds > elapsed { break; }
            let energy_before = if index == 0 { 0.0 }
                else { accretion_history[index - 1].cumulative_gravitational_energy_j };
            let delta_energy = (frame.cumulative_gravitational_energy_j - energy_before).max(0.0);
            let retained = delta_energy * retention;
            let decay = (-(elapsed - frame.elapsed_time_seconds)
                / PLANETARY_THERMAL_RELAXATION_SECONDS).exp();
            temperature_increment += retained * decay / heat_capacity;
        }
        thermal_frame.interior_temperature_k += temperature_increment;
        thermal_frame.cooling_power_w = heat_capacity
            * (thermal_frame.interior_temperature_k - thermal.equilibrium_temperature_k)
            / PLANETARY_THERMAL_RELAXATION_SECONDS;
        thermal_frame.surface_heat_flux_wm2 = thermal_frame.cooling_power_w.max(0.0)
            / surface_area;
    }
    let final_elapsed = thermal.history.last().unwrap().elapsed_time_seconds;
    for (index, frame) in accretion_history.iter().enumerate() {
        let energy_before = if index == 0 { 0.0 }
            else { accretion_history[index - 1].cumulative_gravitational_energy_j };
        let delta_energy = (frame.cumulative_gravitational_energy_j - energy_before).max(0.0);
        deposited_energy_final += delta_energy * retention
            * (-(final_elapsed - frame.elapsed_time_seconds)
                / PLANETARY_THERMAL_RELAXATION_SECONDS).exp();
    }
    let shock_radiated = total_energy * (1.0 - retention);
    let cooled_retained = (total_energy * retention - deposited_energy_final).max(0.0);
    thermal.accretion_energy_added_j += total_energy;
    thermal.accretion_energy_radiated_j += shock_radiated;
    thermal.energy_radiated_j += shock_radiated + cooled_retained;
    thermal.thermal_energy_change_j += deposited_energy_final;
    thermal.energy_conservation_error_j = thermal.radiogenic_energy_added_j
        + thermal.accretion_energy_added_j - thermal.energy_radiated_j
        - thermal.thermal_energy_change_j;
    thermal.final_interior_temperature_k = thermal.history.last().unwrap().interior_temperature_k;
    let last = thermal.history.last().unwrap();
    thermal.final_surface_heat_flux_wm2 = last.cooling_power_w.max(0.0) / surface_area;
    thermal.caveats.push(format!(
        "CPD accretion heating was coupled chronologically using a {:.0}% interior-retention / {:.0}% prompt-shock-radiation closure; retained energy subsequently cools with the one-zone thermal relaxation time. This is a reduced-order cold-accretion boundary condition.",
        retention * 100.0, (1.0 - retention) * 100.0
    ));
    Ok(())
}

/// Применяет массу газа, прошедшую через внутреннюю границу CPD, к атмосфере родительской планеты.
/// Сохраняет временной профиль CPD-притока, рассчитывает гравитационную
/// энергию и передаёт её в тепловой резервуар по явно заданному cold-accretion
/// retention/radiation closure. Прямой CPD-driven hydrodynamic escape не моделируется.
pub fn apply_circumplanetary_gas_accretion_history(
    snapshot: &mut PlanetaryPostProcessingSnapshot,
    history_by_body: &BTreeMap<String, Vec<crate::circumplanetary_hydrodynamics_2d::CircumplanetaryGasAccretionFrame>>,
    expected_accreted_by_body: &BTreeMap<String, f64>,
) -> Result<(), String> {
    for (id, history) in history_by_body {
        if !snapshot.bodies.iter().any(|body| &body.id == id) {
            return Err(format!("Circumplanetary gas history references unknown planet '{id}'."));
        }
        if history.is_empty() {
            return Err(format!("Circumplanetary gas history for '{id}' is empty."));
        }
        let mut previous_time = -1.0;
        let mut previous_mass: f64 = 0.0;
        let mut previous_remaining: f64 = f64::INFINITY;
        for (index, frame) in history.iter().enumerate() {
            for (value, name) in [
                (frame.elapsed_time_seconds, "elapsedTimeSeconds"),
                (frame.cumulative_accreted_by_planet_kg, "cumulativeAccretedByPlanetKg"),
                (frame.remaining_disk_gas_mass_kg, "remainingDiskGasMassKg"),
                (frame.instantaneous_accretion_rate_kg_s, "instantaneousAccretionRateKgS"),
            ] {
                non_negative(value, &format!("circumplanetaryGasHistory.{id}[{index}].{name}"))?;
            }
            if frame.elapsed_time_seconds <= previous_time
                || frame.cumulative_accreted_by_planet_kg + 1e-10 * previous_mass.max(1.0) < previous_mass
                || frame.remaining_disk_gas_mass_kg > previous_remaining + 1e-10 * previous_remaining.max(1.0)
            {
                return Err(format!("Circumplanetary gas history for '{id}' is not monotonic at frame {index}."));
            }
            previous_time = frame.elapsed_time_seconds;
            previous_mass = frame.cumulative_accreted_by_planet_kg;
            previous_remaining = frame.remaining_disk_gas_mass_kg;
        }
        let expected = expected_accreted_by_body.get(id).copied().unwrap_or(0.0);
        non_negative(expected, &format!("circumplanetaryGasAccretedKg.{id}"))?;
        let mismatch = (previous_mass - expected).abs();
        if mismatch > 1e-8 * expected.max(1.0) {
            return Err(format!(
                "Circumplanetary gas history for '{id}' ends at {:.9e} kg, but the CPD ledger reports {:.9e} kg.",
                previous_mass, expected
            ));
        }
    }
    for (id, expected) in expected_accreted_by_body {
        if *expected > 0.0 && !history_by_body.contains_key(id) {
            return Err(format!("Circumplanetary gas accretion for '{id}' has no time history."));
        }
    }

    for body in &mut snapshot.bodies {
        let Some(history) = history_by_body.get(&body.id) else { continue; };
        let initial_mass = body.final_mass_kg;
        let initial_radius = body.physical_radius_m;
        positive(initial_mass, &format!("{}.initialPlanetMassKg", body.id))?;
        positive(initial_radius, &format!("{}.initialPlanetRadiusM", body.id))?;
        let mut previous_cumulative = 0.0;
        let mut cumulative_energy = 0.0;
        let mut converted = Vec::with_capacity(history.len());
        for frame in history {
            let delta_mass = (frame.cumulative_accreted_by_planet_kg - previous_cumulative).max(0.0);
            let midpoint_mass = initial_mass + previous_cumulative + 0.5 * delta_mass;
            cumulative_energy += GRAVITATIONAL_CONSTANT * midpoint_mass / initial_radius * delta_mass;
            let current_mass = initial_mass + frame.cumulative_accreted_by_planet_kg;
            let luminosity = GRAVITATIONAL_CONSTANT * current_mass
                * frame.instantaneous_accretion_rate_kg_s / initial_radius;
            converted.push(CircumplanetaryAccretionHistoryFrame {
                elapsed_time_seconds: frame.elapsed_time_seconds,
                cumulative_accreted_mass_kg: frame.cumulative_accreted_by_planet_kg,
                remaining_disk_gas_mass_kg: frame.remaining_disk_gas_mass_kg,
                instantaneous_accretion_rate_kg_s: frame.instantaneous_accretion_rate_kg_s,
                accretion_luminosity_w: luminosity,
                cumulative_gravitational_energy_j: cumulative_energy,
            });
            previous_cumulative = frame.cumulative_accreted_by_planet_kg;
        }
        body.circumplanetary_accretion_energy_j = cumulative_energy;
        body.circumplanetary_gas_accretion_history = converted;
        apply_cpd_accretion_heating(
            &mut body.thermal, body.solid_mass_kg, body.physical_radius_m,
            &body.circumplanetary_gas_accretion_history,
        )?;
        body.caveats.push(
            "The CPD inflow time series drives a chronological one-zone interior heating response; atmospheric escape still uses the independently resolved stellar XUV/wind energy budget, so direct CPD-heating-driven hydrodynamic escape is not claimed.".into()
        );
    }
    snapshot.total_circumplanetary_accretion_energy_j = snapshot.bodies.iter()
        .map(|body| body.circumplanetary_accretion_energy_j).sum();
    Ok(())
}

/// Применяет массу газа, прошедшую через внутреннюю границу CPD, к атмосфере родительской планеты.
fn cpd_gas_survival_fraction(
    history: &[crate::planetary_atmosphere::AtmosphericHistoryFrame],
    accretion_time_seconds: f64,
) -> f64 {
    if history.len() < 2 {
        return 1.0;
    }
    let mut survival = 1.0_f64;
    for pair in history.windows(2) {
        let start = pair[0].elapsed_time_seconds;
        let end = pair[1].elapsed_time_seconds;
        if end <= start || end <= accretion_time_seconds {
            continue;
        }
        let interval_fraction = ((accretion_time_seconds.max(start) - start)
            / (end - start)).clamp(0.0, 1.0);
        let remaining_fraction = 1.0 - interval_fraction;
        let escaped_delta = (pair[1].mass_escaped_kg - pair[0].mass_escaped_kg)
            .max(0.0) * remaining_fraction;
        // Interpolate the atmospheric inventory at the parcel's actual arrival
        // epoch. Using the interval's starting mass overstates escape for parcels
        // arriving part-way through an interval.
        let atmosphere_at_arrival = (pair[0].atmospheric_mass_kg
            + interval_fraction * (pair[1].atmospheric_mass_kg
                - pair[0].atmospheric_mass_kg)).max(1.0);
        let interval_survival = (1.0 - escaped_delta / atmosphere_at_arrival)
            .clamp(0.0, 1.0);
        survival *= interval_survival;
    }
    survival.clamp(0.0, 1.0)
}

#[cfg(test)]
mod cpd_gas_stellar_escape_tests {
    use super::*;
    use crate::planetary_atmosphere::AtmosphericHistoryFrame;

    fn frame(time: f64, mass: f64, escaped: f64) -> AtmosphericHistoryFrame {
        AtmosphericHistoryFrame {
            elapsed_time_seconds: time,
            atmospheric_mass_kg: mass,
            surface_pressure_pa: 1.0e5,
            xuv_luminosity_w: 1.0e20,
            gas_captured_kg: 0.0,
            mass_escaped_kg: escaped,
            mass_stripped_by_impact_kg: 0.0,
            envelope_to_core_mass_ratio: 0.1,
            runaway_active: false,
        }
    }

    #[test]
    fn cpd_parcels_experience_only_escape_after_their_accretion_epoch() {
        let history = vec![frame(0.0, 100.0, 0.0), frame(10.0, 90.0, 10.0), frame(20.0, 80.0, 20.0)];
        let early = cpd_gas_survival_fraction(&history, 0.0);
        let midpoint = cpd_gas_survival_fraction(&history, 5.0);
        let late = cpd_gas_survival_fraction(&history, 10.0);
        let terminal = cpd_gas_survival_fraction(&history, 20.0);
        assert!((early - 0.8).abs() < 1.0e-12);
        assert!((midpoint - (80.0 / 95.0)).abs() < 1.0e-12);
        assert!((late - (8.0 / 9.0)).abs() < 1.0e-12);
        assert_eq!(terminal, 1.0);
        assert!(early < midpoint && midpoint < late && late < terminal);
    }

    #[test]
    fn cpd_accretion_energy_is_deposited_chronologically_and_conserved() {
        use crate::planetary_physics::{PlanetaryThermalEvolutionSnapshot, ThermalHistoryFrame};
        let year = 365.25 * 24.0 * 60.0 * 60.0;
        let mut thermal = PlanetaryThermalEvolutionSnapshot {
            id: "thermal-cpd-test".into(),
            final_age_interval_seconds: 2.0e9 * year,
            initial_interior_temperature_k: 1000.0,
            final_interior_temperature_k: 800.0,
            equilibrium_temperature_k: 300.0,
            initial_radiogenic_power_w: 1.0,
            final_radiogenic_power_w: 0.5,
            radiogenic_energy_added_j: 100.0,
            accretion_energy_added_j: 0.0,
            accretion_energy_radiated_j: 0.0,
            energy_radiated_j: 80.0,
            thermal_energy_change_j: 20.0,
            energy_conservation_error_j: 0.0,
            final_surface_heat_flux_wm2: 1.0,
            history: vec![
                ThermalHistoryFrame { elapsed_time_seconds: 0.0, interior_temperature_k: 1000.0, radiogenic_power_w: 1.0, cooling_power_w: 1.0, surface_heat_flux_wm2: 1.0 },
                ThermalHistoryFrame { elapsed_time_seconds: 1.0e9 * year, interior_temperature_k: 900.0, radiogenic_power_w: 0.7, cooling_power_w: 1.0, surface_heat_flux_wm2: 1.0 },
                ThermalHistoryFrame { elapsed_time_seconds: 2.0e9 * year, interior_temperature_k: 800.0, radiogenic_power_w: 0.5, cooling_power_w: 1.0, surface_heat_flux_wm2: 1.0 },
            ],
            integration_step_count: 2,
            caveats: Vec::new(),
        };
        let history = vec![
            CircumplanetaryAccretionHistoryFrame {
                elapsed_time_seconds: 0.5e9 * year,
                cumulative_accreted_mass_kg: 1.0,
                remaining_disk_gas_mass_kg: 9.0,
                instantaneous_accretion_rate_kg_s: 0.0,
                accretion_luminosity_w: 0.0,
                cumulative_gravitational_energy_j: 100.0,
            },
            CircumplanetaryAccretionHistoryFrame {
                elapsed_time_seconds: 1.5e9 * year,
                cumulative_accreted_mass_kg: 2.0,
                remaining_disk_gas_mass_kg: 8.0,
                instantaneous_accretion_rate_kg_s: 0.0,
                accretion_luminosity_w: 0.0,
                cumulative_gravitational_energy_j: 200.0,
            },
        ];
        apply_cpd_accretion_heating(&mut thermal, 1.0, 1.0, &history).unwrap();
        assert!((thermal.accretion_energy_added_j - 200.0).abs() < 1.0e-12);
        assert!((thermal.accretion_energy_radiated_j - 180.0).abs() < 1.0e-12);
        assert!(thermal.history[1].interior_temperature_k > 900.0);
        assert!(thermal.history[2].interior_temperature_k > 800.0);
        assert!(thermal.history[2].interior_temperature_k.is_finite());
        assert!(thermal.final_surface_heat_flux_wm2 > 0.0);
        assert!(thermal.energy_conservation_error_j.abs() < 1.0e-9);
    }
}

pub fn apply_circumplanetary_gas_accretion(
    snapshot: &mut PlanetaryPostProcessingSnapshot,
    accreted_by_body: &BTreeMap<String, f64>,
) -> Result<(), String> {
    for (id, mass) in accreted_by_body {
        non_negative(*mass, &format!("circumplanetaryGasAccretedKg.{id}"))?;
        if !snapshot.bodies.iter().any(|body| &body.id == id) {
            return Err(format!("Circumplanetary gas accretion references unknown planet '{id}'."));
        }
    }
    for body in &mut snapshot.bodies {
        let Some(&added) = accreted_by_body.get(&body.id) else { continue; };
        if added == 0.0 { continue; }
        // CPD-приток не обходить атмосферну ерозію: кожна порція газу проходить
        // через залишкову частину вже розрахованої історії XUV-втечі.
        let mut retained_cpd_mass = 0.0_f64;
        let mut previous_cumulative = 0.0_f64;
        let mut last_accretion_time = 0.0_f64;
        for frame in &body.circumplanetary_gas_accretion_history {
            let cumulative = frame.cumulative_accreted_mass_kg.min(added);
            let parcel = (cumulative - previous_cumulative).max(0.0);
            retained_cpd_mass += parcel * cpd_gas_survival_fraction(
                &body.atmosphere.history, frame.elapsed_time_seconds,
            );
            previous_cumulative = cumulative;
            last_accretion_time = frame.elapsed_time_seconds;
        }
        if body.circumplanetary_gas_accretion_history.is_empty() {
            retained_cpd_mass = added * cpd_gas_survival_fraction(&body.atmosphere.history, 0.0);
        } else if previous_cumulative < added {
            let remainder = added - previous_cumulative;
            retained_cpd_mass += remainder * cpd_gas_survival_fraction(
                &body.atmosphere.history, last_accretion_time,
            );
        }
        retained_cpd_mass = retained_cpd_mass.clamp(0.0, added);
        let escaped_cpd_mass = added - retained_cpd_mass;
        let atmosphere = &mut body.atmosphere;
        let old_atmosphere_mass = atmosphere.atmospheric_mass_kg;
        let old_planet_mass = atmosphere.final_planet_mass_kg;
        let old_mean_molecular_mass = atmosphere.mean_molecular_mass_kg;
        atmosphere.atmospheric_mass_kg += retained_cpd_mass;
        atmosphere.gas_envelope_mass_kg += retained_cpd_mass;
        atmosphere.species_mass_kg.hydrogen_helium_kg += retained_cpd_mass;
        atmosphere.final_planet_mass_kg += retained_cpd_mass;
        // Повний CPD-притік є джерелом маси; втрачена після акреції частина
        // записується окремо, тому баланс не приховує повторну ерозію.
        atmosphere.gas_captured_kg += added;
        atmosphere.mass_escaped_kg += escaped_cpd_mass;
        atmosphere.mass_conservation_error_kg += added - retained_cpd_mass - escaped_cpd_mass;
        let total_atmosphere = atmosphere.atmospheric_mass_kg;
        let total_mass = atmosphere.solid_mass_kg + total_atmosphere;
        if old_atmosphere_mass > 0.0 && old_planet_mass > 0.0 {
            atmosphere.surface_pressure_pa *= (total_atmosphere / old_atmosphere_mass)
                * (total_mass / old_planet_mass);
        } else {
            let core_radius = body.interior.physical_radius_m.max(1.0);
            let gravity = 6.67430e-11 * total_mass / core_radius.powi(2);
            let area = 4.0 * std::f64::consts::PI * core_radius.powi(2);
            atmosphere.surface_pressure_pa = total_atmosphere * gravity / area;
        }
        let species = &atmosphere.species_mass_kg;
        let proton_mass = 1.67262192369e-27;
        let particles = species.hydrogen_helium_kg / (2.3 * proton_mass)
            + species.water_vapour_kg / (18.0 * proton_mass)
            + species.carbon_dioxide_kg / (44.0 * proton_mass)
            + species.nitrogen_kg / (28.0 * proton_mass);
        atmosphere.mean_molecular_mass_kg = if particles > 0.0 { total_atmosphere / particles } else { 0.0 };
        atmosphere.atmospheric_scale_height_m = if atmosphere.mean_molecular_mass_kg > 0.0
            && old_mean_molecular_mass > 0.0 && old_planet_mass > 0.0 {
            atmosphere.atmospheric_scale_height_m * old_mean_molecular_mass
                / atmosphere.mean_molecular_mass_kg * old_planet_mass / total_mass
        } else { atmosphere.atmospheric_scale_height_m };
        if old_planet_mass > 0.0 {
            let ratio = total_mass / old_planet_mass;
            atmosphere.jeans_parameter.hydrogen_helium *= ratio;
            atmosphere.jeans_parameter.water_vapour *= ratio;
            atmosphere.jeans_parameter.carbon_dioxide *= ratio;
            atmosphere.jeans_parameter.nitrogen *= ratio;
        }
        if let Some(last) = atmosphere.history.last_mut() {
            last.atmospheric_mass_kg = total_atmosphere;
            last.surface_pressure_pa = atmosphere.surface_pressure_pa;
            last.gas_captured_kg += added;
            last.mass_escaped_kg += escaped_cpd_mass;
        }
        body.final_mass_kg = total_mass;
        body.gas_envelope_mass_fraction = atmosphere.gas_envelope_mass_kg / total_mass;
        body.circumplanetary_gas_accreted_kg += added;
        if escaped_cpd_mass > 0.0 {
            atmosphere.caveats.push(format!(
                "CPD gas accretion: {:.6e} kg retained and {:.6e} kg escaped under the remaining stellar-XUV history.",
                retained_cpd_mass, escaped_cpd_mass
            ));
        }
        body.material_inventory = material_inventory(&body.id, atmosphere, &body.solid_composition)?;
        body.atmospheric_elemental_inventory = atmospheric_elemental_inventory(&body.id, atmosphere)?;
        let interior_input=InteriorModelInput{
            id:body.id.clone(),total_mass_kg:total_mass,
            gas_envelope_mass_fraction:total_atmosphere/total_mass,
            solid_composition:SolidCompositionFractions::from(&body.solid_composition),
            surface_temperature_k:atmosphere.equilibrium_temperature_k,
            mean_geothermal_gradient_k_per_m:None,radial_shell_count_per_layer:None,
            maximum_compression_iterations:None,
        };
        let mut interior=model_planetary_interior(&interior_input)?;
        let mut interior_phase_profile=crate::planetary_interior_phases::resolve_planetary_interior_phase_profile(&interior)?;
        let mut structure=build_structure(&body.id,&interior,atmosphere,&body.solid_composition)?;
        let (mut density,mut radius)=estimate_bulk_density_and_radius(
            total_mass,atmosphere.solid_mass_kg,atmosphere.atmospheric_mass_kg,
            interior.bulk_density_kg_m3,atmosphere.equilibrium_temperature_k,
        )?;
        let mut classification=classify_planet(&PlanetClassificationInput{
            id:body.id.clone(),mass_kg:total_mass,physical_radius_m:radius,
            semi_major_axis_m:body.semi_major_axis_m,equilibrium_temperature_k:atmosphere.equilibrium_temperature_k,
            gas_envelope_mass_fraction:atmosphere.gas_envelope_mass_kg/total_mass,
            solid_composition:ClassificationComposition::from(&body.solid_composition),
            hydrostatic_equilibrium_likely:None,
        })?;
        let mut giant_structure=build_unified_giant_structure_snapshot(
            &body.id,&classification,total_mass,atmosphere.solid_mass_kg,&body.solid_composition,atmosphere,
        )?;
        if let Some(giant)=&giant_structure {
            density=giant.bulk_density_kg_m3;radius=giant.physical_radius_m;
            classification=classify_planet(&PlanetClassificationInput{
                id:body.id.clone(),mass_kg:total_mass,physical_radius_m:radius,
                semi_major_axis_m:body.semi_major_axis_m,equilibrium_temperature_k:atmosphere.equilibrium_temperature_k,
                gas_envelope_mass_fraction:atmosphere.gas_envelope_mass_kg/total_mass,
                solid_composition:ClassificationComposition::from(&body.solid_composition),
                hydrostatic_equilibrium_likely:None,
            })?;
        }
        let mut surface_environment=assess_surface_environment(
            &classification,atmosphere,total_mass,interior.physical_radius_m,&body.solid_composition,
        )?;
        for _ in 0..4 {
            let boundary_pressure=if surface_environment.has_accessible_solid_surface
                && !surface_environment.pressure_boundary_is_reference {
                surface_environment.surface_pressure_pa.max(0.0)
            } else {0.0};
            let boundary_temperature=if surface_environment.has_accessible_solid_surface {
                surface_environment.estimated_surface_temperature_k.unwrap_or(atmosphere.equilibrium_temperature_k)
            } else {atmosphere.equilibrium_temperature_k};
            let coupled_input=InteriorModelInput{surface_temperature_k:boundary_temperature,..interior_input.clone()};
            let next_interior=crate::planetary_physics::model_planetary_interior_with_surface_pressure(&coupled_input,boundary_pressure)?;
            let next_profile=crate::planetary_interior_phases::resolve_planetary_interior_phase_profile(&next_interior)?;
            let next_structure=build_structure(&body.id,&next_interior,atmosphere,&body.solid_composition)?;
            let (mut next_density,mut next_radius)=estimate_bulk_density_and_radius(
                total_mass,atmosphere.solid_mass_kg,atmosphere.atmospheric_mass_kg,
                next_interior.bulk_density_kg_m3,atmosphere.equilibrium_temperature_k,
            )?;
            let mut next_classification=classify_planet(&PlanetClassificationInput{
                id:body.id.clone(),mass_kg:total_mass,physical_radius_m:next_radius,
                semi_major_axis_m:body.semi_major_axis_m,equilibrium_temperature_k:atmosphere.equilibrium_temperature_k,
                gas_envelope_mass_fraction:atmosphere.gas_envelope_mass_kg/total_mass,
                solid_composition:ClassificationComposition::from(&body.solid_composition),
                hydrostatic_equilibrium_likely:None,
            })?;
            let next_giant_structure=build_unified_giant_structure_snapshot(
                &body.id,&next_classification,total_mass,atmosphere.solid_mass_kg,&body.solid_composition,atmosphere,
            )?;
            if let Some(giant)=&next_giant_structure {
                next_density=giant.bulk_density_kg_m3;next_radius=giant.physical_radius_m;
                next_classification=classify_planet(&PlanetClassificationInput{
                    id:body.id.clone(),mass_kg:total_mass,physical_radius_m:next_radius,
                    semi_major_axis_m:body.semi_major_axis_m,equilibrium_temperature_k:atmosphere.equilibrium_temperature_k,
                    gas_envelope_mass_fraction:atmosphere.gas_envelope_mass_kg/total_mass,
                    solid_composition:ClassificationComposition::from(&body.solid_composition),
                    hydrostatic_equilibrium_likely:None,
                })?;
            }
            let next_surface=assess_surface_environment(
                &next_classification,atmosphere,total_mass,next_interior.physical_radius_m,&body.solid_composition,
            )?;
            let pressure_delta=(next_surface.surface_pressure_pa-surface_environment.surface_pressure_pa).abs()
                /surface_environment.surface_pressure_pa.abs().max(1.0e5);
            let old_temp=surface_environment.estimated_surface_temperature_k.unwrap_or(atmosphere.equilibrium_temperature_k);
            let next_temp=next_surface.estimated_surface_temperature_k.unwrap_or(atmosphere.equilibrium_temperature_k);
            let temperature_delta=(next_temp-old_temp).abs();
            interior=next_interior;interior_phase_profile=next_profile;structure=next_structure;
            density=next_density;radius=next_radius;classification=next_classification;
            giant_structure=next_giant_structure;surface_environment=next_surface;
            if pressure_delta<1.0e-3 && temperature_delta<0.5 {break;}
        }
        apply_water_layer_accessibility_assessment(
            &mut surface_environment,&interior_phase_profile,interior.physical_radius_m,
            atmosphere.solid_mass_kg,body.solid_composition.water_ice,
        );
        body.interior=interior;
        body.interior_phase_profile=interior_phase_profile;
        body.structure=structure;
        body.bulk_density_kg_m3=density;
        body.physical_radius_m=radius;
        body.classification=classification;
        body.giant_structure=giant_structure.take();
        body.surface_environment=Some(surface_environment);
        let material_input = material_composition_input(&body.id, atmosphere.solid_mass_kg, &body.solid_composition);
        body.giant_envelope = build_giant_envelope_snapshot(
            &body.id, &body.classification, total_mass, body.physical_radius_m, atmosphere.solid_mass_kg, &body.solid_composition, atmosphere,
        )?;
        body.layered_material_composition = if matches!(
            &body.classification.classification,
            crate::planet_classification::PlanetClass::GasGiant
                | crate::planet_classification::PlanetClass::IceGiant
                | crate::planet_classification::PlanetClass::MiniNeptune
        ) {
            crate::planetary_material_composition::resolve_giant_planet_layered_material_composition(&material_input)?
        } else {
            resolve_planetary_layered_material_composition(&material_input)?
        };
        // Закриваємо гравітаційну енергію CPD як випромінювання холодного акреційного фронту.
        // Енергія не зникає з бюджету і повторний виклик не додає її вдруге.
        let unaccounted_accretion_energy =
            (body.circumplanetary_accretion_energy_j - body.thermal.accretion_energy_added_j).max(0.0);
        if unaccounted_accretion_energy > 0.0 {
            body.thermal.accretion_energy_added_j += unaccounted_accretion_energy;
            body.thermal.accretion_energy_radiated_j += unaccounted_accretion_energy;
            body.thermal.energy_radiated_j += unaccounted_accretion_energy;
            body.thermal.energy_conservation_error_j =
                body.thermal.radiogenic_energy_added_j + body.thermal.accretion_energy_added_j
                - body.thermal.energy_radiated_j - body.thermal.thermal_energy_change_j;
            body.thermal.caveats.push(
                "CPD gravitational energy is closed as prompt accretion-shock radiation (cold-accretion boundary condition); retained interior heat and accretion-radiation feedback on atmospheric escape are not resolved.".into()
            );
        }
        body.caveats.push("CPD gas parcels are exposed to the remaining stellar atmospheric-escape history using a time-stepped survival estimate; this is not a full coupled hydrodynamic atmosphere re-integration.".into());
    }
    snapshot.total_final_mass_kg = snapshot.bodies.iter().map(|body| body.final_mass_kg).sum();
    snapshot.total_gas_captured_kg = snapshot.bodies.iter()
        .map(|body| body.nebular_gas_captured_kg).sum();
    snapshot.total_circumplanetary_gas_accreted_kg =
        snapshot.bodies.iter().map(|body| body.circumplanetary_gas_accreted_kg).sum();
    Ok(())
}

pub fn post_process_planetary_system(input: &PlanetaryPostProcessingInput) -> Result<PlanetaryPostProcessingSnapshot, String> {
    positive(input.stellar_mass_kg, "stellarMassKg")?;
    positive(input.stellar_metallicity_solar, "stellarMetallicitySolar")?;
    if !(0.05..=3.0).contains(&input.stellar_metallicity_solar) {
        return Err("stellarMetallicitySolar must be within 0.05..=3.0.".into());
    }
    positive(input.stellar_luminosity_w, "stellarLuminosityW")?;
    positive(input.endpoint_age_seconds, "endpointAgeSeconds")?;
    positive(input.remaining_disk_lifetime_seconds, "remainingDiskLifetimeSeconds")?;
    positive(input.disk_alpha_viscosity, "diskAlphaViscosity")?;
    non_negative(input.stellar_age_at_start_seconds, "stellarAgeAtStartSeconds")?;
    if input.endpoint_age_seconds <= input.stellar_age_at_start_seconds {
        return Err("endpointAgeSeconds must be later than stellarAgeAtStartSeconds.".into());
    }
    if input.radial_edges_m.len() != 129 || input.gas_surface_density_kg_m2.len() != 128 || input.temperature_k.len() != 128 {
        return Err("Gas snapshot and radial grid must match the 128-cell disk grid.".into());
    }
    for (index, edge) in input.radial_edges_m.iter().enumerate() {
        positive(*edge, &format!("radialEdgesM[{index}]"))?;
        if index > 0 && *edge <= input.radial_edges_m[index - 1] { return Err("radialEdgesM must be strictly increasing.".into()); }
    }
    for (index, sigma) in input.gas_surface_density_kg_m2.iter().enumerate() {
        non_negative(*sigma, &format!("gasSurfaceDensityKgM2[{index}]"))?;
    }
    let mut ids = BTreeSet::new();
    for body in &input.embryos {
        if body.id.trim().is_empty() || !ids.insert(body.id.clone()) { return Err("Embryo IDs must be non-empty and unique.".into()); }
        positive(body.mass_kg, &format!("{}.massKg", body.id))?;
        positive(body.semi_major_axis_m, &format!("{}.semiMajorAxisM", body.id))?;
        if !body.eccentricity.is_finite() || body.eccentricity < 0.0 || body.eccentricity >= 1.0 { return Err(format!("{}.eccentricity must be in [0,1).", body.id)); }
        if !body.inclination_rad.is_finite() || body.inclination_rad < 0.0 { return Err(format!("{}.inclinationRad must be finite and non-negative.", body.id)); }
        validate_composition(&body.solid_composition, &body.id)?;
    }
    if let Some(map) = &input.pre_accreted_envelope_mass_kg_by_body {
        for (id, mass) in map { non_negative(*mass, &format!("preAccretedEnvelopeMassKgByBody.{id}"))?; }
    }
    let duration = input.endpoint_age_seconds - input.stellar_age_at_start_seconds;
    let disk_lifetime = input.remaining_disk_lifetime_seconds.min(duration);
    // Earlier gas-accretion stages have already removed pre-accreted H/He from the disk.
    // The supplied disk snapshot is the residual reservoir, so allocate that remaining gas
    // independently instead of disabling the atmospheric-stage runaway supply.
    let allocation_bodies = input.embryos.iter().map(|b| GasReservoirBody {
        id: b.id.clone(), mass_kg: b.mass_kg, semi_major_axis_m: b.semi_major_axis_m,
    }).collect();
    let gas_allocation = allocate_nebular_gas(&GasReservoirAllocationInput {
        stellar_mass_kg: input.stellar_mass_kg, radial_edges_m: input.radial_edges_m.clone(),
        gas_surface_density_kg_m2: input.gas_surface_density_kg_m2.clone(), bodies: allocation_bodies,
        feeding_zone_hill_radii: None,
    })?;
    let gas_by_body: BTreeMap<String, f64> = gas_allocation.allocations.iter()
        .map(|a| (a.body_id.clone(), a.available_gas_mass_kg)).collect();

    let mut bodies = Vec::with_capacity(input.embryos.len());
    for body in &input.embryos {
        let composition = &body.solid_composition;
        let equilibrium = equilibrium_temperature_k(input.stellar_luminosity_w, body.semi_major_axis_m);
        let solid_composition = SolidCompositionFractions::from(composition);
        let core = model_planetary_interior(&InteriorModelInput {
            id: body.id.clone(), total_mass_kg: body.mass_kg, gas_envelope_mass_fraction: 0.0,
            solid_composition: solid_composition.clone(), surface_temperature_k: equilibrium,
            mean_geothermal_gradient_k_per_m: None, radial_shell_count_per_layer: None, maximum_compression_iterations: None,
        })?;
        let gas_available = *gas_by_body.get(&body.id).unwrap_or(&0.0);
        let pre_accreted = input.pre_accreted_envelope_mass_kg_by_body.as_ref().and_then(|m| m.get(&body.id)).copied().unwrap_or(0.0);
        let (gas_rate, gap_reduction) = gas_supply_at(input, body, gas_available, disk_lifetime)?;
        let volatile_reservoir = body.mass_kg * (composition.water_ice + composition.carbonaceous);
        let outgassed_species = crate::planetary_material_composition::derive_outgassed_volatile_fractions(
            &crate::planetary_material_composition::PlanetaryMaterialCompositionInput {
                body_id: body.id.clone(),
                solid_mass_kg: body.mass_kg,
                solid_composition: crate::planetary_material_composition::SolidMaterialMassFractions {
                    iron: composition.iron,
                    silicates: composition.silicates,
                    water_ice: composition.water_ice,
                    carbonaceous: composition.carbonaceous,
                },
            },
        )?;
        let atmosphere_equilibrium_temperature_k = (
            input.stellar_luminosity_w * 0.7
                / (16.0 * std::f64::consts::PI * STEFAN_BOLTZMANN * body.semi_major_axis_m.powi(2))
        ).powf(0.25);
        let outgassing_fraction = estimate_outgassing_fraction(body.mass_kg, atmosphere_equilibrium_temperature_k);
        let mut atmosphere = evolve_planetary_atmosphere(&AtmosphereEvolutionInput {
            id: body.id.clone(), solid_mass_kg: body.mass_kg, solid_radius_m: core.physical_radius_m,
            semi_major_axis_m: body.semi_major_axis_m, stellar_luminosity_w: input.stellar_luminosity_w,
            stellar_age_at_start_seconds: input.stellar_age_at_start_seconds, evolution_duration_seconds: duration,
            initial_atmosphere_mass_kg: pre_accreted,
            initial_atmosphere_composition: AtmosphericSpeciesFractions { hydrogen_helium: 1.0, water_vapour: 0.0, carbon_dioxide: 0.0, nitrogen: 0.0 },
            disk_gas_available_kg: gas_available, disk_gas_lifetime_seconds: disk_lifetime,
            gas_accretion_rate_limit_kg_per_second: Some(gas_rate), kelvin_helmholtz_timescale_seconds: None,
            maximum_envelope_to_core_mass_ratio: Some(RUNAWAY_CROSSOVER_ENVELOPE_TO_CORE_MASS_RATIO),
            solid_volatile_reservoir_kg: volatile_reservoir, outgassing_fraction,
            outgassed_volatile_composition: VolatileSpeciesFractions { water_vapour: outgassed_species.water_vapour, carbon_dioxide: outgassed_species.carbon_dioxide, nitrogen: outgassed_species.nitrogen },
            xuv_saturated_luminosity_w: 0.0,
            xuv_saturation_duration_seconds: Some(crate::planetary_atmosphere::estimate_xuv_saturation_duration_seconds(input.stellar_mass_kg)), xuv_decay_exponent: None, escape_efficiency: None, xuv_radius_factor: None,
            impact_energy_j: None, impact_elapsed_time_seconds: None, impact_coupling_efficiency: None,
            bond_albedo: None, integration_steps: Some(1024),
        })?;
        crate::planetary_atmosphere::apply_stellar_track_atmospheric_evolution(
            &mut atmosphere, input.stellar_mass_kg, input.stellar_luminosity_w,
            body.semi_major_axis_m, core.physical_radius_m, input.stellar_age_at_start_seconds,
            input.endpoint_age_seconds, input.stellar_metallicity_solar, 256,
        )?;
        let final_mass = atmosphere.final_planet_mass_kg;
        let inventory = material_inventory(&body.id, &atmosphere, composition)?;
        let material_input = material_composition_input(&body.id, atmosphere.solid_mass_kg, composition);
        let atmospheric_elements = atmospheric_elemental_inventory(&body.id, &atmosphere)?;
        let envelope_fraction = atmosphere.atmospheric_mass_kg / final_mass;
        let hhe_envelope_fraction = atmosphere.gas_envelope_mass_kg / final_mass;
        let interior_input = InteriorModelInput {
            id: body.id.clone(), total_mass_kg: final_mass, gas_envelope_mass_fraction: envelope_fraction,
            solid_composition: solid_composition.clone(), surface_temperature_k: atmosphere.equilibrium_temperature_k,
            mean_geothermal_gradient_k_per_m: None, radial_shell_count_per_layer: None, maximum_compression_iterations: None,
        };
        let mut interior = model_planetary_interior(&interior_input)?;
        let mut interior_phase_profile = crate::planetary_interior_phases::resolve_planetary_interior_phase_profile(&interior)?;
        let mut structure = build_structure(&body.id, &interior, &atmosphere, composition)?;
        // Treat the differentiated solid body and atmosphere as separate volume reservoirs,
        // then iterate the atmospheric pressure/temperature boundary back into the solid EOS.
        let (mut density, mut physical_radius) = estimate_bulk_density_and_radius(
            final_mass, atmosphere.solid_mass_kg, atmosphere.atmospheric_mass_kg,
            interior.bulk_density_kg_m3, atmosphere.equilibrium_temperature_k,
        )?;
        let mut classification = classify_planet(&PlanetClassificationInput {
            id: body.id.clone(), mass_kg: final_mass, physical_radius_m: physical_radius,
            semi_major_axis_m: body.semi_major_axis_m, equilibrium_temperature_k: atmosphere.equilibrium_temperature_k,
            gas_envelope_mass_fraction: hhe_envelope_fraction,
            solid_composition: ClassificationComposition::from(composition),
            hydrostatic_equilibrium_likely: None,
        })?;
        let mut giant_structure = build_unified_giant_structure_snapshot(
            &body.id, &classification, final_mass, atmosphere.solid_mass_kg, composition, &atmosphere,
        )?;
        if let Some(giant) = &giant_structure {
            density = giant.bulk_density_kg_m3;
            physical_radius = giant.physical_radius_m;
            classification = classify_planet(&PlanetClassificationInput {
                id: body.id.clone(), mass_kg: final_mass, physical_radius_m: physical_radius,
                semi_major_axis_m: body.semi_major_axis_m, equilibrium_temperature_k: atmosphere.equilibrium_temperature_k,
                gas_envelope_mass_fraction: hhe_envelope_fraction,
                solid_composition: ClassificationComposition::from(composition), hydrostatic_equilibrium_likely: None,
            })?;
        }
        let mut surface_environment = assess_surface_environment(
            &classification, &atmosphere, final_mass, interior.physical_radius_m, composition,
        )?;
        for _ in 0..4 {
            let boundary_pressure = if surface_environment.has_accessible_solid_surface
                && !surface_environment.pressure_boundary_is_reference {
                surface_environment.surface_pressure_pa.max(0.0)
            } else { 0.0 };
            let boundary_temperature = if surface_environment.has_accessible_solid_surface {
                surface_environment.estimated_surface_temperature_k.unwrap_or(atmosphere.equilibrium_temperature_k)
            } else { atmosphere.equilibrium_temperature_k };
            let coupled_input = InteriorModelInput {
                surface_temperature_k: boundary_temperature,
                ..interior_input.clone()
            };
            let next_interior = crate::planetary_physics::model_planetary_interior_with_surface_pressure(
                &coupled_input, boundary_pressure,
            )?;
            let next_profile = crate::planetary_interior_phases::resolve_planetary_interior_phase_profile(&next_interior)?;
            let next_structure = build_structure(&body.id, &next_interior, &atmosphere, composition)?;
            let (mut next_density, mut next_radius) = estimate_bulk_density_and_radius(
                final_mass, atmosphere.solid_mass_kg, atmosphere.atmospheric_mass_kg,
                next_interior.bulk_density_kg_m3, atmosphere.equilibrium_temperature_k,
            )?;
            let mut next_classification = classify_planet(&PlanetClassificationInput {
                id: body.id.clone(), mass_kg: final_mass, physical_radius_m: next_radius,
                semi_major_axis_m: body.semi_major_axis_m, equilibrium_temperature_k: atmosphere.equilibrium_temperature_k,
                gas_envelope_mass_fraction: hhe_envelope_fraction,
                solid_composition: ClassificationComposition::from(composition), hydrostatic_equilibrium_likely: None,
            })?;
            let next_giant_structure = build_unified_giant_structure_snapshot(
                &body.id, &next_classification, final_mass, atmosphere.solid_mass_kg, composition, &atmosphere,
            )?;
            if let Some(giant) = &next_giant_structure {
                next_density = giant.bulk_density_kg_m3;
                next_radius = giant.physical_radius_m;
                next_classification = classify_planet(&PlanetClassificationInput {
                    id: body.id.clone(), mass_kg: final_mass, physical_radius_m: next_radius,
                    semi_major_axis_m: body.semi_major_axis_m, equilibrium_temperature_k: atmosphere.equilibrium_temperature_k,
                    gas_envelope_mass_fraction: hhe_envelope_fraction,
                    solid_composition: ClassificationComposition::from(composition), hydrostatic_equilibrium_likely: None,
                })?;
            }
            let next_surface_environment = assess_surface_environment(
                &next_classification, &atmosphere, final_mass, next_interior.physical_radius_m, composition,
            )?;
            let pressure_delta = (next_surface_environment.surface_pressure_pa-surface_environment.surface_pressure_pa).abs()
                / surface_environment.surface_pressure_pa.abs().max(1.0e5);
            let old_temperature = surface_environment.estimated_surface_temperature_k.unwrap_or(atmosphere.equilibrium_temperature_k);
            let next_temperature = next_surface_environment.estimated_surface_temperature_k.unwrap_or(atmosphere.equilibrium_temperature_k);
            let temperature_delta = (next_temperature-old_temperature).abs();
            interior = next_interior;
            interior_phase_profile = next_profile;
            structure = next_structure;
            density = next_density;
            physical_radius = next_radius;
            classification = next_classification;
            giant_structure = next_giant_structure;
            surface_environment = next_surface_environment;
            if pressure_delta < 1.0e-3 && temperature_delta < 0.5 { break; }
        }
        apply_water_layer_accessibility_assessment(
            &mut surface_environment, &interior_phase_profile, interior.physical_radius_m,
            atmosphere.solid_mass_kg, composition.water_ice,
        );
        let giant_architecture = matches!(
            &classification.classification,
            crate::planet_classification::PlanetClass::GasGiant
                | crate::planet_classification::PlanetClass::IceGiant
                | crate::planet_classification::PlanetClass::MiniNeptune
        );
        let layered_material_composition = if giant_architecture {
            crate::planetary_material_composition::resolve_giant_planet_layered_material_composition(&material_input)?
        } else {
            resolve_planetary_layered_material_composition(&material_input)?
        };
        let giant_envelope = build_giant_envelope_snapshot(
            &body.id, &classification, final_mass, physical_radius, atmosphere.solid_mass_kg, composition, &atmosphere,
        )?;
        let thermal = crate::planetary_physics::evolve_planetary_thermal_state(&PlanetaryThermalEvolutionInput {
            id: body.id.clone(), solid_mass_kg: atmosphere.solid_mass_kg, physical_radius_m: interior.physical_radius_m,
            initial_interior_temperature_k: 1500.0_f64.max(atmosphere.equilibrium_temperature_k + 100.0),
            equilibrium_temperature_k: atmosphere.equilibrium_temperature_k,
            initial_radiogenic_power_w: interior.solid_mass_kg * 1e-11,
            radiogenic_half_life_seconds: 2e9 * YEAR_SECONDS, thermal_relaxation_time_seconds: 1e9 * YEAR_SECONDS,
            evolution_duration_seconds: duration, specific_heat_capacity_j_per_kg_k: None, integration_steps: Some(256),
        })?;
        bodies.push(PlanetaryPostProcessedBody {
            id: body.id.clone(), initial_solid_mass_kg: body.mass_kg, solid_mass_kg: atmosphere.solid_mass_kg,
            final_mass_kg: final_mass, gas_envelope_mass_fraction: hhe_envelope_fraction,
            semi_major_axis_m: body.semi_major_axis_m, eccentricity: body.eccentricity, inclination_rad: body.inclination_rad,
            physical_radius_m: physical_radius, bulk_density_kg_m3: density, gas_available_kg: gas_available,
            nebular_gas_captured_kg: pre_accreted + atmosphere.gas_captured_kg,
            circumplanetary_gas_accreted_kg: 0.0,
            circumplanetary_accretion_energy_j: 0.0,
            circumplanetary_gas_accretion_history: Vec::new(),
            gas_accretion_rate_limit_kg_per_second: gas_rate, gap_supply_reduction_factor: gap_reduction,
            solid_composition: composition.clone(), material_inventory: inventory,
            layered_material_composition, atmospheric_elemental_inventory: atmospheric_elements,
            structure, classification, surface_environment: Some(surface_environment), interior, interior_phase_profile, giant_structure, giant_envelope, atmosphere, thermal,
            caveats: vec![
                "The solid composition is sampled from the disk condensation zones at the embryo's formation radius.".into(),
                "Atmospheric capture uses the Stage 7B Kelvin–Helmholtz parameterization and an explicitly allocated finite gas reservoir.".into(),
                "Gas/ice giants use the unified reduced-order hydrostatic solid-interior/H-He EOS; bodies without that giant solution retain the two-component bulk-volume radius closure.".into(),
                "Outgassed H2O/CO2/N2 proportions are derived from the modelled H/C/O/N inventory with bounded accessible fractions; atmospheric chemical equilibrium and photochemistry are not solved.".into(),
                "The universal material ledger remains mass-closed; gas/ice giants additionally carry a resolved reduced-order radial hydrostatic profile, while other atmospheric bodies retain unresolved geometry.".into(),
            ],
        });
    }
    let total_solid = bodies.iter().map(|b| b.solid_mass_kg).sum();
    let total_final = bodies.iter().map(|b| b.final_mass_kg).sum();
    let total_captured = bodies.iter().map(|b| b.nebular_gas_captured_kg).sum();
    let total_escaped = bodies.iter().map(|b| b.atmosphere.mass_escaped_kg).sum();
    let mass_error = bodies.iter().map(|b| b.atmosphere.mass_conservation_error_kg).sum();
    Ok(PlanetaryPostProcessingSnapshot {
        gas_allocation: gas_allocation.clone(), bodies, total_solid_mass_kg: total_solid,
        total_final_mass_kg: total_final, total_gas_captured_kg: total_captured,
        total_circumplanetary_gas_accreted_kg: 0.0,
        total_circumplanetary_accretion_energy_j: 0.0,
        total_gas_escaped_kg: total_escaped, mass_transferred_to_star_kg: 0.0,
        unallocated_nebular_gas_kg: gas_allocation.unallocated_gas_mass_kg,
        mass_conservation_error_kg: mass_error,
        caveats: vec![
            "This post-processing couples the existing interior, atmosphere, thermal and classification modules; it is not a time-resolved simultaneous gas-hydrodynamic and N-body solver.".into(),
            "Gas is allocated once across overlapping feeding zones, preventing duplicated nebular supply.".into(),
            "Each body's capture is additionally capped by local 3πνΣ viscous supply, reduced with a Kanagawa-style gap parameter and capped by its finite allocated reservoir over the remaining disk lifetime. This local closure does not yet solve global gas-flow competition between planets.".into(),
            "The H/He envelope radius is resolved with the unified hydrostatic EOS for gas/ice giants; other envelope-bearing classes retain a first-order bulk-density closure.".into(),
            "Atmospheric evolution applies time-dependent stellar-track luminosity, XUV saturation/decay and stellar-wind energy; escape remains a reduced-order energy-limited/Jeans-selective approximation.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn phase_sample(
        radius_m:f64, layer:crate::planetary_physics::InteriorLayerKind,
        pressure_pa:f64, temperature_k:f64,
        phase:crate::planetary_interior_phases::InteriorPhaseKind,
    )->crate::planetary_interior_phases::InteriorPhaseSample {
        crate::planetary_interior_phases::InteriorPhaseSample {
            radius_m,layer,pressure_pa,temperature_k,reference_density_kg_m3:1000.0,
            phase_density_multiplier:1.0,phase_adjusted_density_kg_m3:1000.0,
            dominant_phase:phase,transition_margin_pa:None,confidence:"unit-test".into(),
        }
    }
    fn phase_profile(
        body_id:&str,
        samples:Vec<crate::planetary_interior_phases::InteriorPhaseSample>,
    )->crate::planetary_interior_phases::PlanetaryInteriorPhaseProfile {
        crate::planetary_interior_phases::PlanetaryInteriorPhaseProfile {
            body_id:body_id.into(),samples,phase_counts:Vec::new(),caveats:Vec::new(),
        }
    }
    fn test_atmosphere(atmosphere_mass:f64,water:f64,co2:f64,nitrogen:f64)->AtmosphereEvolutionSnapshot {
        AtmosphereEvolutionSnapshot {
            id:"surface-test".into(),final_age_seconds:1.0e9,solid_mass_kg:EARTH_MASS_KG,
            final_planet_mass_kg:EARTH_MASS_KG+atmosphere_mass,atmospheric_mass_kg:atmosphere_mass,
            gas_envelope_mass_kg:0.0,secondary_atmosphere_mass_kg:atmosphere_mass,
            species_mass_kg:crate::planetary_atmosphere::AtmosphericMassInventory {
                hydrogen_helium_kg:0.0,water_vapour_kg:water,carbon_dioxide_kg:co2,nitrogen_kg:nitrogen,
            },
            gas_captured_kg:0.0,runaway_gas_captured_kg:0.0,runaway_accretion_started:false,
            critical_core_mass_kg:8.0*EARTH_MASS_KG,runaway_start_time_seconds:None,
            final_envelope_opacity_factor:1.0,outgassing_fraction:0.0,outgassed_volatile_mass_kg:0.0,
            mass_escaped_kg:0.0,mass_stripped_by_impact_kg:0.0,mass_conservation_error_kg:0.0,
            equilibrium_temperature_k:255.0,surface_pressure_pa:0.0,atmospheric_scale_height_m:0.0,
            mean_molecular_mass_kg:0.0,xuv_saturation_duration_seconds:100.0e6*31_557_600.0,jeans_parameter:AtmosphericSpeciesFractions {
                hydrogen_helium:0.0,water_vapour:0.0,carbon_dioxide:0.0,nitrogen:0.0,
            },history:Vec::new(),integration_step_count:1,caveats:Vec::new(),
        }
    }
    fn test_classification(
        atmosphere_mass:f64,composition:&PostProcessingComposition,
    )->PlanetClassificationResult {
        classify_planet(&PlanetClassificationInput {
            id:"surface-test".into(),mass_kg:EARTH_MASS_KG+atmosphere_mass,
            physical_radius_m:6.371e6,semi_major_axis_m:1.495978707e11,
            equilibrium_temperature_k:255.0,gas_envelope_mass_fraction:0.0,
            solid_composition:ClassificationComposition::from(composition),
            hydrostatic_equilibrium_likely:None,
        }).unwrap()
    }
    #[test]
    fn equilibrium_cloud_condensates_contribute_to_atmospheric_optical_depth() {
        let composition = PostProcessingComposition {
            iron: 0.32, silicates: 0.48, water_ice: 0.15, carbonaceous: 0.05,
        };
        let mut atmosphere = test_atmosphere(5.15e18, 5.0e16, 1.0e15, 5.099e18);
        atmosphere.equilibrium_temperature_k = 100.0;
        let classification = test_classification(atmosphere.atmospheric_mass_kg, &composition);
        let result = assess_surface_environment(
            &classification, &atmosphere, EARTH_MASS_KG + atmosphere.atmospheric_mass_kg,
            6.371e6, &composition,
        ).unwrap();
        assert!(result.atmospheric_calibration.cloud_optical_depth > 0.0,
            "a cool water-bearing atmospheric column should form equilibrium condensate");
        assert!(result.atmospheric_calibration.total_optical_depth
            > result.atmospheric_calibration.gas_optical_depth);
        assert!(result.atmospheric_calibration.cloud_optical_depth < 5.0,
            "the provisional rainout closure must prevent the equilibrium condensate inventory from becoming an optically opaque whole-column cloud");
    }

    #[test]
    fn cloud_free_dry_atmosphere_does_not_receive_synthetic_cloud_opacity() {
        let composition = PostProcessingComposition {
            iron: 0.32, silicates: 0.48, water_ice: 0.0, carbonaceous: 0.20,
        };
        let mut atmosphere = test_atmosphere(1.0e18, 0.0, 0.0, 1.0e18);
        atmosphere.equilibrium_temperature_k = 290.0;
        let classification = test_classification(atmosphere.atmospheric_mass_kg, &composition);
        let result = assess_surface_environment(
            &classification, &atmosphere, EARTH_MASS_KG + atmosphere.atmospheric_mass_kg,
            6.371e6, &composition,
        ).unwrap();
        assert_eq!(result.atmospheric_calibration.cloud_optical_depth, 0.0);
    }

    fn sample() -> PlanetaryPostProcessingInput {
        let au = 1.495978707e11;
        let edges = (0..=128).map(|i| (0.1 + 9.9 * i as f64 / 128.0) * au).collect();
        PlanetaryPostProcessingInput {
            stellar_mass_kg: 1.98847e30, stellar_metallicity_solar: 1.0,
            stellar_luminosity_w: 3.828e26,
            stellar_age_at_start_seconds: 1e6, endpoint_age_seconds: 1e9,
            remaining_disk_lifetime_seconds: 1e7, disk_alpha_viscosity: 1e-3,
            radial_edges_m: edges, gas_surface_density_kg_m2: vec![1000.0; 128], temperature_k: vec![200.0; 128],
            embryos: vec![PostProcessingEmbryo {
                id: "embryo-test".into(), mass_kg: 5.0 * EARTH_MASS_KG, semi_major_axis_m: 2.0 * au,
                eccentricity: 0.01, inclination_rad: 0.005,
                solid_composition: PostProcessingComposition { iron: 0.32, silicates: 0.48, water_ice: 0.15, carbonaceous: 0.05 },
            }],
            pre_accreted_envelope_mass_kg_by_body: None,
        }
    }
    #[test]
    fn gas_giant_postprocessing_builds_unified_hydrostatic_structure() {
        let composition = PostProcessingComposition {
            iron: 0.25, silicates: 0.45, water_ice: 0.22, carbonaceous: 0.08,
        };
        let total_mass = 40.0 * EARTH_MASS_KG;
        let envelope_mass = 0.75 * total_mass;
        let solid_mass = total_mass - envelope_mass;
        let classification = classify_planet(&PlanetClassificationInput {
            id: "giant-post-test".into(),
            mass_kg: total_mass,
            physical_radius_m: 7.0e7,
            semi_major_axis_m: 5.0 * 1.495978707e11,
            equilibrium_temperature_k: 150.0,
            gas_envelope_mass_fraction: envelope_mass / total_mass,
            solid_composition: ClassificationComposition::from(&composition),
            hydrostatic_equilibrium_likely: None,
        }).unwrap();
        assert!(matches!(classification.classification, crate::planet_classification::PlanetClass::GasGiant));

        let hhe_mass = 0.98 * envelope_mass;
        let atmosphere = AtmosphereEvolutionSnapshot {
            id: "giant-post-test".into(),
            final_age_seconds: 1.0e9,
            solid_mass_kg: solid_mass,
            final_planet_mass_kg: total_mass,
            atmospheric_mass_kg: envelope_mass,
            gas_envelope_mass_kg: hhe_mass,
            secondary_atmosphere_mass_kg: envelope_mass - hhe_mass,
            species_mass_kg: crate::planetary_atmosphere::AtmosphericMassInventory {
                hydrogen_helium_kg: hhe_mass,
                water_vapour_kg: 0.01 * envelope_mass,
                carbon_dioxide_kg: 0.005 * envelope_mass,
                nitrogen_kg: 0.005 * envelope_mass,
            },
            gas_captured_kg: 0.0,
            runaway_gas_captured_kg: 0.0,
            runaway_accretion_started: false,
            critical_core_mass_kg: 8.0 * EARTH_MASS_KG,
            runaway_start_time_seconds: None,
            final_envelope_opacity_factor: 1.0,
            outgassing_fraction: 0.0,
            outgassed_volatile_mass_kg: 0.0,
            mass_escaped_kg: 0.0,
            mass_stripped_by_impact_kg: 0.0,
            mass_conservation_error_kg: 0.0,
            equilibrium_temperature_k: 150.0,
            surface_pressure_pa: 1.0e5,
            atmospheric_scale_height_m: 1.0e6,
            mean_molecular_mass_kg: 2.3e-3,
            xuv_saturation_duration_seconds: 100.0e6 * 31_557_600.0,
            jeans_parameter: AtmosphericSpeciesFractions {
                hydrogen_helium: 0.0, water_vapour: 0.0, carbon_dioxide: 0.0, nitrogen: 0.0,
            },
            history: Vec::new(),
            integration_step_count: 1,
            caveats: Vec::new(),
        };
        let giant = build_unified_giant_structure_snapshot(
            "giant-post-test", &classification, total_mass, solid_mass, &composition, &atmosphere,
        ).unwrap().unwrap();
        assert!(giant.converged);
        assert!(giant.physical_radius_m.is_finite() && giant.physical_radius_m > 0.0);
        assert!(giant.mass_conservation_error_kg.abs() / giant.total_mass_kg < 1.0e-10);
        assert_eq!(giant.layers.last().unwrap().kind,
            crate::planetary_giant_eos::UnifiedLayerKind::HydrogenHeliumEnvelope);
    }

    #[test]
    fn integrates_all_physical_stages_and_closes_mass_ledgers() {
        let result = post_process_planetary_system(&sample()).unwrap();
        assert_eq!(result.bodies.len(), 1);
        let body = &result.bodies[0];
        assert!(result.gas_allocation.allocated_gas_mass_kg > 0.0);
        assert!(body.gas_available_kg > 0.0);
        assert!(body.final_mass_kg > 0.0 && body.physical_radius_m > 0.0);
        assert!((body.gas_envelope_mass_fraction - body.atmosphere.gas_envelope_mass_kg / body.final_mass_kg).abs() < 1.0e-12);
        assert!((body.structure.total_mass_kg - body.final_mass_kg).abs() / body.final_mass_kg < 1e-10);
        assert!(body.material_inventory.mass_conservation_error_kg.abs() / body.final_mass_kg < 1e-10);
        assert!(body.layered_material_composition.mass_conservation_error_kg.abs() / body.solid_mass_kg < 1e-10);
        assert!(body.layered_material_composition.layers.iter().any(|layer| layer.layer == crate::planetary_material_composition::PlanetaryMaterialLayerKind::Core));
        assert!(body.layered_material_composition.layers.iter().any(|layer| layer.layer == crate::planetary_material_composition::PlanetaryMaterialLayerKind::Mantle));
        assert!(body.layered_material_composition.layers.iter().any(|layer| layer.layer == crate::planetary_material_composition::PlanetaryMaterialLayerKind::Crust));
        assert!((body.atmospheric_elemental_inventory.total_atmospheric_mass_kg - body.atmosphere.atmospheric_mass_kg).abs()
            / body.atmosphere.atmospheric_mass_kg.max(1.0) < 1e-10);
        assert!(body.atmosphere.mass_conservation_error_kg.abs() / body.final_mass_kg < 1e-10);
        assert_eq!(body.thermal.integration_step_count, 256);
        assert_eq!(body.interior_phase_profile.body_id, body.id);
        assert_eq!(body.interior_phase_profile.samples.len(), body.interior.radial_profile.len());
        assert!(body.interior_phase_profile.samples.iter().all(|sample| sample.phase_adjusted_density_kg_m3 > 0.0));
        let is_giant = matches!(
            &body.classification.classification,
            crate::planet_classification::PlanetClass::GasGiant
                | crate::planet_classification::PlanetClass::IceGiant
                | crate::planet_classification::PlanetClass::MiniNeptune
        );
        assert_eq!(body.giant_envelope.is_some(), is_giant);
        let is_hhe_giant = matches!(
            &body.classification.classification,
            crate::planet_classification::PlanetClass::GasGiant
                | crate::planet_classification::PlanetClass::IceGiant
        );
        assert_eq!(body.giant_structure.is_some(), is_hhe_giant);
        if let Some(giant) = &body.giant_structure {
            assert!(giant.converged);
            assert!(giant.mass_conservation_error_kg.abs() / giant.total_mass_kg < 1.0e-10);
            assert!((giant.physical_radius_m - body.physical_radius_m).abs() / body.physical_radius_m < 1.0e-10);
        }
        if let Some(envelope) = &body.giant_envelope {
            assert!((envelope.mass_conservation_error_kg / envelope.envelope_mass_kg.max(1.0)).abs() < 1e-8);
            assert!(!envelope.interior_layers.is_empty());
            assert!(!envelope.layers.is_empty());
        }
        assert_eq!(body.atmosphere.integration_step_count, 1024);
        assert_eq!(body.classification.id, "embryo-test");
        assert!(result.mass_conservation_error_kg.abs() / result.total_final_mass_kg < 1e-10);
    }
    #[test]
    fn volatile_outgassing_scales_with_planet_mass_and_thermal_state() {
        let earth = estimate_outgassing_fraction(EARTH_MASS_KG, 255.0);
        let mars = estimate_outgassing_fraction(0.1 * EARTH_MASS_KG, 210.0);
        let venus = estimate_outgassing_fraction(0.8 * EARTH_MASS_KG, 737.0);
        assert!(mars < earth * 0.1);
        assert!(venus > earth * 3.0);
        assert!((1.0e-7..=5.0e-4).contains(&earth));
    }

    #[test]
    fn surface_environment_separates_rocky_composition_from_dense_atmosphere_and_earth_likeness() {
        let composition = PostProcessingComposition {
            iron: 0.32, silicates: 0.48, water_ice: 0.15, carbonaceous: 0.05,
        };
        let make_atmosphere = |atmosphere_mass: f64, water: f64, co2: f64, nitrogen: f64| {
            AtmosphereEvolutionSnapshot {
                id: "surface-test".into(),
                final_age_seconds: 1.0e9,
                solid_mass_kg: EARTH_MASS_KG,
                final_planet_mass_kg: EARTH_MASS_KG + atmosphere_mass,
                atmospheric_mass_kg: atmosphere_mass,
                gas_envelope_mass_kg: 0.0,
                secondary_atmosphere_mass_kg: atmosphere_mass,
                species_mass_kg: crate::planetary_atmosphere::AtmosphericMassInventory {
                    hydrogen_helium_kg: 0.0,
                    water_vapour_kg: water,
                    carbon_dioxide_kg: co2,
                    nitrogen_kg: nitrogen,
                },
                gas_captured_kg: 0.0,
                runaway_gas_captured_kg: 0.0,
                runaway_accretion_started: false,
                critical_core_mass_kg: 8.0 * EARTH_MASS_KG,
                runaway_start_time_seconds: None,
            final_envelope_opacity_factor: 1.0,
            outgassing_fraction: 0.0,
                outgassed_volatile_mass_kg: 0.0,
                mass_escaped_kg: 0.0,
                mass_stripped_by_impact_kg: 0.0,
                mass_conservation_error_kg: 0.0,
                equilibrium_temperature_k: 255.0,
                surface_pressure_pa: 0.0,
                atmospheric_scale_height_m: 0.0,
                mean_molecular_mass_kg: 0.0,
                xuv_saturation_duration_seconds: 100.0e6 * 31_557_600.0,
                jeans_parameter: AtmosphericSpeciesFractions {
                    hydrogen_helium: 0.0, water_vapour: 0.0,
                    carbon_dioxide: 0.0, nitrogen: 0.0,
                },
                history: Vec::new(),
                integration_step_count: 1,
                caveats: Vec::new(),
            }
        };
        let make_classification = |atmosphere_mass: f64| classify_planet(&PlanetClassificationInput {
            id: "surface-test".into(),
            mass_kg: EARTH_MASS_KG + atmosphere_mass,
            physical_radius_m: 6.371e6,
            semi_major_axis_m: 1.495978707e11,
            equilibrium_temperature_k: 255.0,
            gas_envelope_mass_fraction: 0.0,
            solid_composition: ClassificationComposition::from(&composition),
            hydrostatic_equilibrium_likely: None,
        }).unwrap();

        let earth_atmosphere_mass = 5.15e18;
        let earth_like_atmosphere = make_atmosphere(
            earth_atmosphere_mass,
            0.01 * earth_atmosphere_mass,
            0.0006 * earth_atmosphere_mass,
            0.9894 * earth_atmosphere_mass,
        );
        let earth_like_class = make_classification(earth_atmosphere_mass);
        let mut temperate = assess_surface_environment(
            &earth_like_class, &earth_like_atmosphere,
            earth_like_atmosphere.final_planet_mass_kg, 6.371e6, &composition,
        ).unwrap();
        let exposed_water_profile=phase_profile("earth-reference",vec![
            phase_sample(6.371e6,crate::planetary_physics::InteriorLayerKind::VolatileRichLayer,
                1.0e5,288.0,crate::planetary_interior_phases::InteriorPhaseKind::LiquidWater),
        ]);
        apply_water_layer_accessibility_assessment(&mut temperate,&exposed_water_profile,6.371e6,EARTH_MASS_KG,composition.water_ice);
        assert!(temperate.atmosphere_present);
        assert_eq!(temperate.atmospheric_calibration.layers.len(), 16);
        assert!(temperate.earth_like_surface_candidate);
        assert!(temperate.surface_liquid_water_compatible);
        let surface_k = temperate.estimated_surface_temperature_k.unwrap();
        assert!((280.0..=300.0).contains(&surface_k), "Earth-reference grey greenhouse calibration drifted: {surface_k} K");

        let dense_co2_mass = 6.0e21;
        let dense_co2_atmosphere = make_atmosphere(
            dense_co2_mass, 0.0, dense_co2_mass, 0.0,
        );
        let rocky_class = make_classification(dense_co2_mass);
        let dense = assess_surface_environment(
            &rocky_class, &dense_co2_atmosphere,
            dense_co2_atmosphere.final_planet_mass_kg, 6.371e6, &composition,
        ).unwrap();
        assert_eq!(rocky_class.classification, crate::planet_classification::PlanetClass::Rocky);
        assert_eq!(dense.pressure_regime, PlanetAtmospherePressureRegime::Extreme);
        assert!(!dense.earth_like_surface_candidate);
        assert!(dense.estimated_surface_temperature_k.unwrap() > 320.0);

        let trace_mass = 1.0e12;
        let trace_atmosphere = make_atmosphere(trace_mass, 0.0, trace_mass, 0.0);
        let trace_class = make_classification(trace_mass);
        let effectively_airless = assess_surface_environment(
            &trace_class, &trace_atmosphere, trace_atmosphere.final_planet_mass_kg,
            6.371e6, &composition,
        ).unwrap();
        assert_eq!(effectively_airless.pressure_regime, PlanetAtmospherePressureRegime::Airless);
        assert!(!effectively_airless.atmosphere_present);
        assert!(effectively_airless.atmospheric_calibration.layers.is_empty());
    }

    #[test]
    fn buried_high_pressure_ice_does_not_create_a_surface_ocean() {
        let composition=PostProcessingComposition{iron:0.25,silicates:0.45,water_ice:0.22,carbonaceous:0.08};
        let atmosphere=test_atmosphere(5.0e18,1.0e17,1.0e17,4.8e18);
        let class=test_classification(5.0e18,&composition);
        let mut surface=assess_surface_environment(&class,&atmosphere,
            atmosphere.final_planet_mass_kg,6.371e6,&composition).unwrap();
        let profile=phase_profile("buried-water",vec![
            phase_sample(6.0e6,crate::planetary_physics::InteriorLayerKind::VolatileRichLayer,
                1.146e9,165.6,crate::planetary_interior_phases::InteriorPhaseKind::HighPressureWaterIceVi),
            phase_sample(6.2e6,crate::planetary_physics::InteriorLayerKind::SilicateMantle,
                8.0e8,500.0,crate::planetary_interior_phases::InteriorPhaseKind::OlivinePyroxeneAssemblage),
        ]);
        apply_water_layer_accessibility_assessment(&mut surface,&profile,6.371e6,EARTH_MASS_KG,composition.water_ice);
        let assessment=surface.water_layer_accessibility_assessment.as_ref().unwrap();
        assert!(!surface.surface_liquid_water_compatible);
        assert!(!assessment.surface_water_accessible);
        assert_eq!(assessment.outermost_water_layer_phase,
            Some(crate::planetary_interior_phases::InteriorPhaseKind::HighPressureWaterIceVi));
        assert!(assessment.estimated_overlying_solid_shell_thickness_m.unwrap()>100_000.0);
        assert_eq!(assessment.liquid_water_sample_count,0);
    }

    #[test]
    fn buried_contiguous_liquid_water_is_reported_as_subsurface_not_surface() {
        let composition=PostProcessingComposition{iron:0.25,silicates:0.45,water_ice:0.22,carbonaceous:0.08};
        let atmosphere=test_atmosphere(5.0e18,1.0e17,1.0e17,4.8e18);
        let class=test_classification(5.0e18,&composition);
        let mut surface=assess_surface_environment(&class,&atmosphere,
            atmosphere.final_planet_mass_kg,6.371e6,&composition).unwrap();
        let profile=phase_profile("subsurface-ocean",vec![
            phase_sample(5.9e6,crate::planetary_physics::InteriorLayerKind::VolatileRichLayer,
                2.0e8,280.0,crate::planetary_interior_phases::InteriorPhaseKind::LiquidWater),
            phase_sample(6.0e6,crate::planetary_physics::InteriorLayerKind::VolatileRichLayer,
                1.8e8,285.0,crate::planetary_interior_phases::InteriorPhaseKind::LiquidWater),
            phase_sample(6.2e6,crate::planetary_physics::InteriorLayerKind::SilicateMantle,
                8.0e7,500.0,crate::planetary_interior_phases::InteriorPhaseKind::OlivinePyroxeneAssemblage),
        ]);
        apply_water_layer_accessibility_assessment(&mut surface,&profile,6.371e6,EARTH_MASS_KG,composition.water_ice);
        let assessment=surface.water_layer_accessibility_assessment.as_ref().unwrap();
        assert!(!surface.surface_liquid_water_compatible);
        assert!(assessment.subsurface_liquid_water_candidate);
        assert_eq!(assessment.maximum_contiguous_liquid_samples,2);
    }

    #[test]
    fn high_pressure_super_earth_conditions_can_support_liquid_water() {
        let assessment = assess_surface_water_phase(0.15, true, 493.6566389870146, 1.6567196265e9);
        assert_eq!(assessment.phase, SurfaceWaterPhaseRegime::Liquid);
        assert!(assessment.liquid_phase_stable);
        assert!(assessment.liquid_pressure_lower_bound_pa.unwrap() < 1.6567196265e9);
        assert!(assessment.liquid_pressure_upper_bound_pa.unwrap() > 1.6567196265e9);
        assert!((assessment.liquid_pressure_upper_bound_pa.unwrap() / 1.0e9 - 4.54).abs() < 0.03);
    }

    #[test]
    fn high_pressure_ice_and_supercritical_water_are_not_marked_liquid() {
        let ice = assess_surface_water_phase(0.15, true, 493.6566389870146, 6.0e9);
        assert_eq!(ice.phase, SurfaceWaterPhaseRegime::HighPressureIce);
        assert!(!ice.liquid_phase_stable);
        let supercritical = assess_surface_water_phase(0.15, true, 700.0, 30.0e6);
        assert_eq!(supercritical.phase, SurfaceWaterPhaseRegime::Supercritical);
        assert!(!supercritical.liquid_phase_stable);
    }

    #[test]
    fn water_inventory_and_accessible_surface_are_required() {
        let dry = assess_surface_water_phase(0.001, true, 300.0, 1.0e5);
        assert_eq!(dry.phase, SurfaceWaterPhaseRegime::NoWaterInventory);
        let buried = assess_surface_water_phase(0.15, false, 300.0, 1.0e5);
        assert_eq!(buried.phase, SurfaceWaterPhaseRegime::NoAccessibleSurface);
    }

    #[test]
    fn preaccreted_envelopes_and_residual_disk_gas_are_both_accounted() {
        let mut input = sample();
        input.pre_accreted_envelope_mass_kg_by_body = Some(BTreeMap::from([("embryo-test".into(), 1e20)]));
        let result = post_process_planetary_system(&input).unwrap();
        assert_eq!(result.gas_allocation.allocations.len(), 1);
        assert!(result.bodies[0].gas_available_kg > 0.0);
        assert!(result.bodies[0].nebular_gas_captured_kg >= 1e20);
        assert!(result.bodies[0].atmosphere.gas_captured_kg > 0.0);
    }
    #[test]
    fn circumplanetary_gas_history_closes_mass_and_reports_accretion_energy() {
        let mut result = post_process_planetary_system(&sample()).unwrap();
        let body_id = "embryo-test".to_string();
        let expected_mass = 3.0e20;
        let history = vec![
            crate::circumplanetary_hydrodynamics_2d::CircumplanetaryGasAccretionFrame {
                elapsed_time_seconds: 0.0,
                cumulative_accreted_by_planet_kg: 0.0,
                remaining_disk_gas_mass_kg: 4.0e20,
                instantaneous_accretion_rate_kg_s: 0.0,
            },
            crate::circumplanetary_hydrodynamics_2d::CircumplanetaryGasAccretionFrame {
                elapsed_time_seconds: 10.0,
                cumulative_accreted_by_planet_kg: 1.0e20,
                remaining_disk_gas_mass_kg: 3.0e20,
                instantaneous_accretion_rate_kg_s: 1.0e19,
            },
            crate::circumplanetary_hydrodynamics_2d::CircumplanetaryGasAccretionFrame {
                elapsed_time_seconds: 20.0,
                cumulative_accreted_by_planet_kg: expected_mass,
                remaining_disk_gas_mass_kg: 1.0e20,
                instantaneous_accretion_rate_kg_s: 2.0e19,
            },
        ];
        let histories = BTreeMap::from([(body_id.clone(), history)]);
        let expected = BTreeMap::from([(body_id.clone(), expected_mass)]);
        let temperature_before_cpd = result.bodies[0].thermal.final_interior_temperature_k;
        apply_circumplanetary_gas_accretion_history(&mut result, &histories, &expected).unwrap();
        apply_circumplanetary_gas_accretion(&mut result, &expected).unwrap();

        let body = &result.bodies[0];
        assert_eq!(body.circumplanetary_gas_accretion_history.len(), 3);
        assert_eq!(body.circumplanetary_gas_accretion_history.last().unwrap().cumulative_accreted_mass_kg, expected_mass);
        assert!(body.circumplanetary_accretion_energy_j > 0.0);
        assert!((body.thermal.accretion_energy_added_j - body.circumplanetary_accretion_energy_j).abs()
            / body.circumplanetary_accretion_energy_j < 1.0e-12);
        assert!((body.thermal.accretion_energy_radiated_j
            - body.circumplanetary_accretion_energy_j * (1.0 - CPD_ACCRETION_INTERIOR_RETENTION_FRACTION)).abs()
            / body.circumplanetary_accretion_energy_j < 1.0e-12);
        assert!(body.thermal.thermal_energy_change_j > 0.0);
        assert!(body.thermal.final_interior_temperature_k > temperature_before_cpd);
        assert!(body.thermal.final_interior_temperature_k.is_finite());
        assert!(body.thermal.energy_conservation_error_j.abs()
            / body.thermal.accretion_energy_added_j.max(1.0) < 1.0e-10);
        assert!(body.circumplanetary_gas_accretion_history.iter().all(|frame| frame.accretion_luminosity_w.is_finite()));
        assert_eq!(result.total_circumplanetary_accretion_energy_j, body.circumplanetary_accretion_energy_j);
        assert!((body.final_mass_kg - (body.atmosphere.solid_mass_kg + body.atmosphere.atmospheric_mass_kg)).abs()
            / body.final_mass_kg < 1.0e-12);
        assert!((body.gas_envelope_mass_fraction - body.atmosphere.gas_envelope_mass_kg / body.final_mass_kg).abs() < 1.0e-12);
        assert!((body.structure.total_mass_kg - body.final_mass_kg).abs() / body.final_mass_kg < 1.0e-10);
    }

    #[test]
    fn circumplanetary_gas_history_rejects_non_monotonic_mass() {
        let mut result = post_process_planetary_system(&sample()).unwrap();
        let id = "embryo-test".to_string();
        let history = vec![
            crate::circumplanetary_hydrodynamics_2d::CircumplanetaryGasAccretionFrame {
                elapsed_time_seconds: 0.0, cumulative_accreted_by_planet_kg: 0.0,
                remaining_disk_gas_mass_kg: 2.0e20, instantaneous_accretion_rate_kg_s: 0.0,
            },
            crate::circumplanetary_hydrodynamics_2d::CircumplanetaryGasAccretionFrame {
                elapsed_time_seconds: 1.0, cumulative_accreted_by_planet_kg: 1.0e20,
                remaining_disk_gas_mass_kg: 1.0e20, instantaneous_accretion_rate_kg_s: 1.0e20,
            },
            crate::circumplanetary_hydrodynamics_2d::CircumplanetaryGasAccretionFrame {
                elapsed_time_seconds: 2.0, cumulative_accreted_by_planet_kg: 0.5e20,
                remaining_disk_gas_mass_kg: 0.5e20, instantaneous_accretion_rate_kg_s: 0.0,
            },
        ];
        let histories = BTreeMap::from([(id.clone(), history)]);
        let expected = BTreeMap::from([(id, 0.5e20)]);
        assert!(apply_circumplanetary_gas_accretion_history(&mut result, &histories, &expected).is_err());
    }

    #[test]
    fn circumplanetary_gas_accretion_updates_parent_envelope_and_closes_inventory() {
        let mut result = post_process_planetary_system(&sample()).unwrap();
        let before_mass = result.bodies[0].final_mass_kg;
        let before_atmosphere = result.bodies[0].atmosphere.atmospheric_mass_kg;
        let before_escaped = result.bodies[0].atmosphere.mass_escaped_kg;
        let before_captured = result.bodies[0].atmosphere.gas_captured_kg;
        let before_radius = result.bodies[0].physical_radius_m;
        let added = 2.5e20;
        let survival = cpd_gas_survival_fraction(&result.bodies[0].atmosphere.history, 0.0);
        let retained = added * survival;
        let escaped = added - retained;
        apply_circumplanetary_gas_accretion(
            &mut result,
            &BTreeMap::from([("embryo-test".into(), added)]),
        ).unwrap();
        let body = &result.bodies[0];
        // At planetary mass scales, adding a CPD parcel smaller than ~1e-4
        // of the planet is quantized by f64 spacing. Bound the residual by
        // representational precision of the accumulated mass, not by the
        // parcel alone (which would incorrectly demand sub-ULP accuracy).
        let planet_roundoff = 4.0 * f64::EPSILON * before_mass.max(added);
        let atmosphere_roundoff = 4.0 * f64::EPSILON * before_atmosphere.max(added);
        assert!((body.final_mass_kg - before_mass - retained).abs() <= planet_roundoff);
        assert!((body.atmosphere.atmospheric_mass_kg - before_atmosphere - retained).abs() <= atmosphere_roundoff);
        assert!((body.atmosphere.mass_escaped_kg - before_escaped - escaped).abs() <= atmosphere_roundoff);
        assert!((body.atmosphere.gas_captured_kg - before_captured - added).abs() <= planet_roundoff);
        assert_eq!(body.circumplanetary_gas_accreted_kg, added);
        assert!((body.material_inventory.mass_conservation_error_kg).abs() / body.final_mass_kg < 1e-10);
        assert!((body.atmospheric_elemental_inventory.total_atmospheric_mass_kg - body.atmosphere.atmospheric_mass_kg).abs()
            / body.atmosphere.atmospheric_mass_kg.max(1.0) < 1e-10);
        assert!((body.structure.total_mass_kg - body.final_mass_kg).abs() / body.final_mass_kg < 1e-10);
        assert!(body.physical_radius_m > 0.0);
        assert!(result.total_final_mass_kg > before_mass);
        assert_eq!(result.total_circumplanetary_gas_accreted_kg, added);
        assert!(body.physical_radius_m.is_finite() && before_radius.is_finite());
    }

    #[test]
    fn circumplanetary_gas_accretion_rejects_unknown_parent_and_negative_mass() {
        let mut result = post_process_planetary_system(&sample()).unwrap();
        assert!(apply_circumplanetary_gas_accretion(
            &mut result, &BTreeMap::from([("missing".into(), 1.0)])
        ).is_err());
        assert!(apply_circumplanetary_gas_accretion(
            &mut result, &BTreeMap::from([("embryo-test".into(), -1.0)])
        ).is_err());
    }

    #[test]
    fn empty_embryo_set_returns_finite_unallocated_disk_mass() {
        let mut input = sample();
        input.embryos.clear();
        let result = post_process_planetary_system(&input).unwrap();
        assert!(result.bodies.is_empty());
        assert_eq!(result.total_final_mass_kg, 0.0);
        assert!(result.unallocated_nebular_gas_kg > 0.0);
    }
    #[test]
    fn invalid_composition_and_duplicate_ids_are_rejected() {
        let mut input = sample();
        input.embryos[0].solid_composition.iron = 0.9;
        assert!(post_process_planetary_system(&input).is_err());
        let mut input = sample();
        input.embryos.push(input.embryos[0].clone());
        assert!(post_process_planetary_system(&input).is_err());
    }
}