//! Game-scale lithosphere and silicate-mantle structure.
//!
//! This module is deliberately reduced-order: it estimates mechanical layering,
//! hydrostatic pressure, thermal expansion/compression and convective tendency.
//! It is not a full mineral-physics equation-of-state or mantle-flow solver.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::f64::consts::PI;

use crate::planetary_materials::{resolve_rock_recipe, RockType};
use crate::planetary_interior_phases::{evaluate_silicate_mantle_phase, InteriorPhaseKind};

const G: f64 = 6.67430e-11;
const FOUR_PI_OVER_THREE: f64 = 4.0 * PI / 3.0;

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        Err(format!("{name} must be finite and positive."))
    } else { Ok(()) }
}

fn non_negative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        Err(format!("{name} must be finite and non-negative."))
    } else { Ok(()) }
}

/// Mechanical layer in the rigid or slowly deforming lithosphere.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LithosphereLayerInput {
    pub id: String,
    /// Dominant effective rock recipe used to derive thermal mass properties.
    pub rock: RockType,
    /// Connected + isolated pore fraction used by the reduced-order rock mixture model.
    pub porosity: f64,
    pub thickness_m: f64,
    pub temperature_top_k: f64,
    pub temperature_bottom_k: f64,
    /// Effective Young's modulus used by game-scale stress estimates, Pa.
    pub young_modulus_pa: f64,
    /// Effective yield strength, Pa.
    pub yield_strength_pa: f64,
    /// Effective thermal conductivity, W/(m K).
    pub thermal_conductivity_w_mk: f64,
}

/// One silicate mantle shell, ordered from shallow to deep.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MantleShellInput {
    pub id: String,
    pub rock: RockType,
    pub thickness_m: f64,
    pub reference_density_kg_m3: f64,
    pub reference_temperature_k: f64,
    pub mean_temperature_k: f64,
    /// Isothermal bulk modulus, Pa; controls first-order compression.
    pub bulk_modulus_pa: f64,
    /// Volumetric thermal expansivity, 1/K.
    pub thermal_expansivity_per_k: f64,
    /// Dynamic viscosity, Pa s, for a Rayleigh-number estimate.
    pub dynamic_viscosity_pa_s: f64,
    pub heat_capacity_j_kgk: f64,
    pub thermal_conductivity_w_mk: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryInteriorInput {
    pub body_id: String,
    pub body_mass_kg: f64,
    pub body_radius_m: f64,
    /// Crust thickness is supplied by the crust model; no crust mass is added here.
    pub crust_thickness_m: f64,
    pub lithosphere: Vec<LithosphereLayerInput>,
    pub mantle: Vec<MantleShellInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LithosphereLayerSnapshot {
    pub id: String,
    pub rock: RockType,
    pub porosity: f64,
    pub thickness_m: f64,
    pub top_depth_below_surface_m: f64,
    pub bottom_depth_below_surface_m: f64,
    pub top_temperature_k: f64,
    pub bottom_temperature_k: f64,
    pub mean_temperature_k: f64,
    pub young_modulus_pa: f64,
    pub yield_strength_pa: f64,
    pub thermal_conductivity_w_mk: f64,
    pub conductive_heat_flux_w_m2: f64,
    pub elastic_stiffness_per_area_n_m3: f64,
    pub approximate_yield_strain: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MantleShellSnapshot {
    pub id: String,
    pub rock: RockType,
    pub thickness_m: f64,
    pub top_radius_m: f64,
    pub bottom_radius_m: f64,
    pub reference_density_kg_m3: f64,
    pub effective_density_kg_m3: f64,
    pub mean_temperature_k: f64,
    pub pressure_at_top_pa: f64,
    pub pressure_at_bottom_pa: f64,
    pub mass_kg: f64,
    /// Specific heat capacity carried forward from the validated mantle input, J/(kg K).
    pub specific_heat_j_kg_k: f64,
    /// Effective thermal conductivity carried forward from the validated mantle input, W/(m K).
    pub thermal_conductivity_w_mk: f64,
    pub mineral_mixture: crate::planetary_materials::MineralMixtureSnapshot,
    pub elemental_mass_fractions: Vec<crate::planetary_materials::ElementalMassFraction>,
    pub dominant_phase: InteriorPhaseKind,
    pub phase_density_multiplier: f64,
    pub phase_transition_margin_pa: f64,
    pub estimated_thermal_diffusivity_m2_s: f64,
    pub rayleigh_number: f64,
    pub convective_tendency: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryInteriorSnapshot {
    pub body_id: String,
    pub surface_gravity_m_s2: f64,
    pub crust_thickness_m: f64,
    pub lithosphere_thickness_m: f64,
    pub mantle_thickness_m: f64,
    pub lithosphere: Vec<LithosphereLayerSnapshot>,
    pub mantle: Vec<MantleShellSnapshot>,
    pub mantle_mass_kg: f64,
    pub mantle_mass_fraction_of_body: f64,
    pub basal_mantle_pressure_pa: f64,
    pub caveats: Vec<String>,
}

/// Build a layered lithosphere and reduced-order silicate mantle profile.
pub fn build_planetary_interior(input: &PlanetaryInteriorInput) -> Result<PlanetaryInteriorSnapshot, String> {
    build_planetary_interior_with_surface_offset(input, 0.0)
}

/// Build the interior below an explicit surface-deposit stack.
pub fn build_planetary_interior_with_surface_offset(
    input: &PlanetaryInteriorInput,
    surface_deposit_thickness_m: f64,
) -> Result<PlanetaryInteriorSnapshot, String> {
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    positive(input.body_mass_kg, "bodyMassKg")?;
    positive(input.body_radius_m, "bodyRadiusM")?;
    non_negative(input.crust_thickness_m, "crustThicknessM")?;
    non_negative(surface_deposit_thickness_m, "surfaceDepositThicknessM")?;
    if input.crust_thickness_m + surface_deposit_thickness_m >= input.body_radius_m {
        return Err("Crust thickness must be smaller than body radius.".into());
    }
    if input.lithosphere.is_empty() || input.mantle.is_empty() {
        return Err("At least one lithosphere layer and one mantle shell are required.".into());
    }

    let gravity = G * input.body_mass_kg / input.body_radius_m.powi(2);
    let mut layer_ids = BTreeSet::new();
    let mut lithosphere_depth = input.crust_thickness_m + surface_deposit_thickness_m;
    let mut lithosphere = Vec::with_capacity(input.lithosphere.len());

    for layer in &input.lithosphere {
        if layer.id.trim().is_empty() || !layer_ids.insert(layer.id.clone()) {
            return Err("Lithosphere layer IDs must be non-empty and unique.".into());
        }
        positive(layer.thickness_m, "lithosphereThicknessM")?;
        if !layer.porosity.is_finite() || !(0.0..=0.8).contains(&layer.porosity) {
            return Err("Lithosphere porosity must be finite and in [0, 0.8].".into());
        }
        resolve_rock_recipe(layer.rock)?;
        non_negative(layer.temperature_top_k, "temperatureTopK")?;
        non_negative(layer.temperature_bottom_k, "temperatureBottomK")?;
        positive(layer.young_modulus_pa, "youngModulusPa")?;
        positive(layer.yield_strength_pa, "yieldStrengthPa")?;
        positive(layer.thermal_conductivity_w_mk, "lithosphereConductivity")?;
        let delta_t = (layer.temperature_bottom_k - layer.temperature_top_k).abs();
        let heat_flux = layer.thermal_conductivity_w_mk * delta_t / layer.thickness_m;
        let yield_strain = layer.yield_strength_pa / layer.young_modulus_pa;
        let bottom_depth = lithosphere_depth + layer.thickness_m;
        lithosphere.push(LithosphereLayerSnapshot {
            id: layer.id.clone(),
            rock: layer.rock,
            porosity: layer.porosity,
            thickness_m: layer.thickness_m,
            top_depth_below_surface_m: lithosphere_depth,
            bottom_depth_below_surface_m: bottom_depth,
            top_temperature_k: layer.temperature_top_k,
            bottom_temperature_k: layer.temperature_bottom_k,
            mean_temperature_k: 0.5 * (layer.temperature_top_k + layer.temperature_bottom_k),
            young_modulus_pa: layer.young_modulus_pa,
            yield_strength_pa: layer.yield_strength_pa,
            thermal_conductivity_w_mk: layer.thermal_conductivity_w_mk,
            conductive_heat_flux_w_m2: heat_flux,
            elastic_stiffness_per_area_n_m3: layer.young_modulus_pa / layer.thickness_m,
            approximate_yield_strain: yield_strain,
        });
        lithosphere_depth = bottom_depth;
    }

    let mantle_thickness: f64 = input.mantle.iter().map(|shell| shell.thickness_m).sum();
    if !mantle_thickness.is_finite() || lithosphere_depth + mantle_thickness >= input.body_radius_m {
        return Err("Crust, lithosphere and mantle shells must fit inside the body radius.".into());
    }

    let mut mantle_ids = BTreeSet::new();
    let mut top_radius = input.body_radius_m - lithosphere_depth;
    let mut pressure = 0.0;
    let mut mantle_mass = 0.0;
    let mut mantle = Vec::with_capacity(input.mantle.len());

    for shell in &input.mantle {
        if shell.id.trim().is_empty() || !mantle_ids.insert(shell.id.clone()) {
            return Err("Mantle shell IDs must be non-empty and unique.".into());
        }
        positive(shell.thickness_m, "mantleShellThicknessM")?;
        positive(shell.reference_density_kg_m3, "mantleReferenceDensity")?;
        positive(shell.reference_temperature_k, "mantleReferenceTemperature")?;
        positive(shell.mean_temperature_k, "mantleMeanTemperature")?;
        positive(shell.bulk_modulus_pa, "mantleBulkModulus")?;
        positive(shell.thermal_expansivity_per_k, "mantleThermalExpansivity")?;
        positive(shell.dynamic_viscosity_pa_s, "mantleViscosity")?;
        positive(shell.heat_capacity_j_kgk, "mantleHeatCapacity")?;
        positive(shell.thermal_conductivity_w_mk, "mantleConductivity")?;

        let bottom_radius = top_radius - shell.thickness_m;
        if bottom_radius <= 0.0 {
            return Err("Mantle shell extends beyond the body's centre.".into());
        }
        let midpoint_radius = 0.5 * (top_radius + bottom_radius);
        let midpoint_gravity = G * input.body_mass_kg / midpoint_radius.powi(2);
        const PRESSURE_DERIVATIVE: f64 = 4.2;
        let mut effective_density = shell.reference_density_kg_m3;
        let mut dominant_phase = InteriorPhaseKind::OlivinePyroxeneAssemblage;
        let mut phase_density_multiplier = 1.0;
        let mut phase_transition_margin_pa = 0.0;

        // Close the pressure-density feedback with a Murnaghan compression law,
        // pressure-softened thermal expansion and a first-order mantle phase jump.
        for _ in 0..64 {
            let pressure_mid = pressure
                + 0.5 * effective_density * midpoint_gravity * shell.thickness_m;
            let pressure_ratio = PRESSURE_DERIVATIVE * pressure_mid / shell.bulk_modulus_pa;
            let compression_factor = (1.0 + pressure_ratio)
                .powf(1.0 / PRESSURE_DERIVATIVE);
            let alpha_effective = shell.thermal_expansivity_per_k
                / (1.0 + pressure_ratio).sqrt();
            let thermal_density_factor = (-alpha_effective
                * (shell.mean_temperature_k - shell.reference_temperature_k)).exp();
            let (phase, phase_multiplier, margin) =
                evaluate_silicate_mantle_phase(pressure_mid, shell.mean_temperature_k);
            let next_density = shell.reference_density_kg_m3
                * compression_factor * thermal_density_factor * phase_multiplier;
            if !next_density.is_finite() || next_density <= 0.0 {
                return Err(format!("Mantle shell {} produced a non-physical EOS density.", shell.id));
            }
            let relative_change = (next_density - effective_density).abs()
                / effective_density.max(1.0e-12);
            effective_density = 0.5 * effective_density + 0.5 * next_density;
            dominant_phase = phase;
            phase_density_multiplier = phase_multiplier;
            phase_transition_margin_pa = margin;
            if relative_change < 1.0e-10 {
                effective_density = next_density;
                break;
            }
        }
        if !effective_density.is_finite() || effective_density <= 0.0 {
            return Err(format!("Mantle shell {} failed EOS closure.", shell.id));
        }
        let shell_volume = FOUR_PI_OVER_THREE * (top_radius.powi(3) - bottom_radius.powi(3));
        let shell_mass = shell_volume * effective_density;
        let bottom_pressure = pressure + effective_density * midpoint_gravity * shell.thickness_m;
        let diffusivity = shell.thermal_conductivity_w_mk
            / (effective_density * shell.heat_capacity_j_kgk);
        let delta_t = (shell.mean_temperature_k - shell.reference_temperature_k).abs();
        let rayleigh = effective_density * midpoint_gravity
            * shell.thermal_expansivity_per_k * delta_t * shell.thickness_m.powi(3)
            / (diffusivity * shell.dynamic_viscosity_pa_s);
        if !rayleigh.is_finite() || diffusivity <= 0.0 {
            return Err(format!("Mantle shell {} produced invalid thermal transport values.", shell.id));
        }
        let convective_tendency = if rayleigh < 1.0e3 {
            "predominantly-conductive"
        } else if rayleigh < 1.0e6 {
            "weak-or-transitional-convection"
        } else {
            "convection-favoured"
        };
        let (_, minerals) = resolve_rock_recipe(shell.rock)?;
        mantle.push(MantleShellSnapshot {
            id: shell.id.clone(),
            rock: shell.rock,
            thickness_m: shell.thickness_m,
            top_radius_m: top_radius,
            bottom_radius_m: bottom_radius,
            reference_density_kg_m3: shell.reference_density_kg_m3,
            effective_density_kg_m3: effective_density,
            mean_temperature_k: shell.mean_temperature_k,
            pressure_at_top_pa: pressure,
            pressure_at_bottom_pa: bottom_pressure,
            mass_kg: shell_mass,
            specific_heat_j_kg_k: shell.heat_capacity_j_kgk,
            thermal_conductivity_w_mk: shell.thermal_conductivity_w_mk,
            mineral_mixture: minerals.clone(),
            elemental_mass_fractions: minerals.elemental_mass_fractions.clone(),
            dominant_phase,
            phase_density_multiplier,
            phase_transition_margin_pa,
            estimated_thermal_diffusivity_m2_s: diffusivity,
            rayleigh_number: rayleigh,
            convective_tendency: convective_tendency.into(),
        });
        mantle_mass += shell_mass;
        pressure = bottom_pressure;
        top_radius = bottom_radius;
    }

    if mantle_mass >= input.body_mass_kg {
        return Err("Generated mantle mass must be smaller than total body mass.".into());
    }

    Ok(PlanetaryInteriorSnapshot {
        body_id: input.body_id.clone(),
        surface_gravity_m_s2: gravity,
        crust_thickness_m: input.crust_thickness_m,
        lithosphere_thickness_m: lithosphere_depth - input.crust_thickness_m - surface_deposit_thickness_m,
        mantle_thickness_m: mantle_thickness,
        lithosphere,
        mantle,
        mantle_mass_kg: mantle_mass,
        mantle_mass_fraction_of_body: mantle_mass / input.body_mass_kg,
        basal_mantle_pressure_pa: pressure,
        caveats: vec![
            "Lithosphere mechanical properties are effective game-scale inputs, not a plate-fracture solver.".into(),
            "Mantle density uses a reduced-order Murnaghan pressure-temperature EOS with a first-order silicate phase-density correction; it is not a mineral-specific free-energy model.".into(),
            "Lithostatic pressure uses local constant-gravity shell estimates based on total body mass; deep-interior gravity is therefore approximate.".into(),
            "Rayleigh number is a convection-tendency indicator; no fluid velocity field or time-dependent mantle convection is solved.".into(),
            "Mantle phase boundaries are broad Earth-like pressure-temperature proxies; partial melting, latent heat and composition-specific phase diagrams are not solved.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PlanetaryInteriorInput {
        PlanetaryInteriorInput {
            body_id: "test-terrestrial".into(),
            body_mass_kg: 5.9722e24,
            body_radius_m: 6.371e6,
            crust_thickness_m: 35_000.0,
            lithosphere: vec![
                LithosphereLayerInput {
                    id: "crustal-lithosphere".into(), rock: RockType::Basalt, porosity: 0.08, thickness_m: 25_000.0,
                    temperature_top_k: 290.0, temperature_bottom_k: 800.0,
                    young_modulus_pa: 7.0e10, yield_strength_pa: 1.0e8,
                    thermal_conductivity_w_mk: 2.5,
                },
                LithosphereLayerInput {
                    id: "mantle-lithosphere".into(), rock: RockType::Peridotite, porosity: 0.01, thickness_m: 60_000.0,
                    temperature_top_k: 800.0, temperature_bottom_k: 1600.0,
                    young_modulus_pa: 1.5e11, yield_strength_pa: 2.0e8,
                    thermal_conductivity_w_mk: 3.0,
                },
            ],
            mantle: vec![
                MantleShellInput {
                    id: "upper-mantle".into(), rock: RockType::Peridotite,
                    thickness_m: 500_000.0, reference_density_kg_m3: 3300.0,
                    reference_temperature_k: 1400.0, mean_temperature_k: 1700.0,
                    bulk_modulus_pa: 1.3e11, thermal_expansivity_per_k: 3.0e-5,
                    dynamic_viscosity_pa_s: 1.0e21, heat_capacity_j_kgk: 1200.0,
                    thermal_conductivity_w_mk: 4.0,
                },
                MantleShellInput {
                    id: "lower-mantle".into(), rock: RockType::Peridotite,
                    thickness_m: 2_000_000.0, reference_density_kg_m3: 4000.0,
                    reference_temperature_k: 2000.0, mean_temperature_k: 2500.0,
                    bulk_modulus_pa: 2.5e11, thermal_expansivity_per_k: 2.0e-5,
                    dynamic_viscosity_pa_s: 1.0e22, heat_capacity_j_kgk: 1200.0,
                    thermal_conductivity_w_mk: 6.0,
                },
            ],
        }
    }

    #[test]
    fn builds_ordered_lithosphere_and_mantle_with_positive_mass() {
        let result = build_planetary_interior(&sample()).unwrap();
        assert_eq!(result.lithosphere.len(), 2);
        assert_eq!(result.mantle.len(), 2);
        assert!(result.mantle_mass_kg > 0.0);
        assert!(result.mantle_mass_fraction_of_body > 0.0);
        assert!(result.mantle_mass_fraction_of_body < 1.0);
        assert!(result.mantle[1].pressure_at_bottom_pa > result.mantle[0].pressure_at_bottom_pa);
    }

    #[test]
    fn exposes_composition_and_convective_tendency() {
        let result = build_planetary_interior(&sample()).unwrap();
        assert!(!result.mantle[0].elemental_mass_fractions.is_empty());
        assert!(!result.mantle[0].mineral_mixture.mineral_fractions.is_empty());
        assert!(result.mantle[0].rayleigh_number.is_finite());
        assert!(!result.mantle[0].convective_tendency.is_empty());
    }

    #[test]
    fn surface_deposit_offset_moves_interior_inward() {
        let input = sample();
        let result = build_planetary_interior_with_surface_offset(&input, 120.0).unwrap();
        let expected = input.body_radius_m - input.crust_thickness_m - 120.0
            - input.lithosphere.iter().map(|layer| layer.thickness_m).sum::<f64>();
        assert!((result.mantle[0].top_radius_m - expected).abs() < 1e-8);
    }

    #[test]
    fn mantle_eos_and_phase_state_respond_to_pressure_and_temperature() {
        let baseline = build_planetary_interior(&sample()).unwrap();
        assert!(baseline.mantle.iter().all(|shell| shell.phase_density_multiplier >= 1.0));
        assert_ne!(baseline.mantle[0].dominant_phase, baseline.mantle[1].dominant_phase);

        let mut hotter_input = sample();
        hotter_input.mantle[0].mean_temperature_k += 500.0;
        let hotter = build_planetary_interior(&hotter_input).unwrap();
        assert!(hotter.mantle[0].effective_density_kg_m3
            < baseline.mantle[0].effective_density_kg_m3);

        let mut higher_pressure_input = sample();
        higher_pressure_input.body_mass_kg *= 1.25;
        let higher_pressure = build_planetary_interior(&higher_pressure_input).unwrap();
        assert!(higher_pressure.mantle[1].effective_density_kg_m3
            > baseline.mantle[1].effective_density_kg_m3);
    }

    #[test]
    fn rejects_duplicate_layer_ids() {
        let mut input = sample();
        input.lithosphere[1].id = input.lithosphere[0].id.clone();
        assert!(build_planetary_interior(&input).is_err());
    }

    #[test]
    fn rejects_shells_that_exceed_body_radius() {
        let mut input = sample();
        input.mantle[1].thickness_m = 9.0e6;
        assert!(build_planetary_interior(&input).is_err());
    }

    #[test]
    fn rejects_non_physical_density_correction() {
        let mut input = sample();
        input.mantle[0].mean_temperature_k = 1.0e8;
        assert!(build_planetary_interior(&input).is_err());
    }
}
