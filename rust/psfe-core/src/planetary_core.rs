//! Reduced-order planetary core composition and layering model.
//!
//! Core shells are ordered from the outside inward. This is a game-scale
//! structural model, not a high-pressure equation-of-state or dynamo solver.

use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;
use std::f64::consts::PI;

const FOUR_PI_OVER_THREE: f64 = 4.0 * PI / 3.0;

fn positive(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value > 0.0 { Ok(()) }
    else { Err(format!("{name} must be finite and positive.")) }
}

fn non_negative(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value >= 0.0 { Ok(()) }
    else { Err(format!("{name} must be finite and non-negative.")) }
}

/// Major mass-bearing constituents used by the reduced core chemistry.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum CoreConstituent {
    Iron,
    Nickel,
    Sulfur,
    Silicon,
    Oxygen,
    Carbon,
    Hydrogen,
    Magnesium,
}

/// Physical phase assigned to a core shell by the caller's thermal/compositional model.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CorePhase {
    Solid,
    Liquid,
    Slushy,
    Supercritical,
}

/// Normalized bulk composition of one core shell.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CoreConstituentFraction {
    pub constituent: CoreConstituent,
    pub mass_fraction: f64,
}

/// One concentric core shell, ordered from outermost to innermost.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryCoreShellInput {
    pub id: String,
    pub thickness_m: f64,
    pub reference_density_kg_m3: f64,
    pub reference_pressure_pa: f64,
    pub bulk_modulus_pa: f64,
    pub temperature_k: f64,
    pub phase: CorePhase,
    pub composition: Vec<CoreConstituentFraction>,
}

/// A core may be absent, compact, differentiated, or compositionally diffuse.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CoreStructureKind {
    Absent,
    Compact,
    Differentiated,
    Diffuse,
    Unresolved,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryCoreInput {
    pub body_id: String,
    pub body_mass_kg: f64,
    pub body_radius_m: f64,
    pub structure_kind: CoreStructureKind,
    /// Ordered from the core-mantle boundary toward the centre.
    pub shells: Vec<PlanetaryCoreShellInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryCoreShellSnapshot {
    pub id: String,
    pub phase: CorePhase,
    pub thickness_m: f64,
    pub outer_radius_m: f64,
    pub inner_radius_m: f64,
    pub reference_density_kg_m3: f64,
    pub effective_density_kg_m3: f64,
    pub reference_pressure_pa: f64,
    pub estimated_pressure_pa: f64,
    pub temperature_k: f64,
    pub mass_kg: f64,
    pub composition: Vec<CoreConstituentFraction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryCoreSnapshot {
    pub body_id: String,
    pub structure_kind: CoreStructureKind,
    pub core_radius_m: f64,
    pub core_mass_kg: f64,
    pub core_mass_fraction_of_body: f64,
    pub solid_mass_fraction_of_core: f64,
    pub liquid_mass_fraction_of_core: f64,
    pub metallic_mass_fraction_of_core: f64,
    /// Qualitative indicator only; it is not a magnetic-field prediction.
    pub dynamo_potential: String,
    pub shells: Vec<PlanetaryCoreShellSnapshot>,
    pub caveats: Vec<String>,
}

fn validate_composition(items: &[CoreConstituentFraction]) -> Result<(), String> {
    if items.is_empty() { return Err("Core shell composition must not be empty.".into()); }
    let mut seen = BTreeSet::new();
    let mut sum = 0.0;
    for item in items {
        if !seen.insert(item.constituent) {
            return Err("Core composition contains duplicate constituents.".into());
        }
        if !item.mass_fraction.is_finite() || item.mass_fraction < 0.0 || item.mass_fraction > 1.0 {
            return Err("Core constituent mass fractions must be finite and in [0, 1].".into());
        }
        sum += item.mass_fraction;
    }
    if (sum - 1.0).abs() > 1.0e-8 {
        return Err("Core constituent mass fractions must sum to one.".into());
    }
    Ok(())
}

/// Build a layered core within an explicitly supplied outer radius.
pub fn build_planetary_core(
    input: &PlanetaryCoreInput,
    outer_radius_m: f64,
) -> Result<PlanetaryCoreSnapshot, String> {
    if input.body_id.trim().is_empty() { return Err("bodyId must not be empty.".into()); }
    positive(input.body_mass_kg, "bodyMassKg")?;
    positive(input.body_radius_m, "bodyRadiusM")?;
    positive(outer_radius_m, "coreOuterRadiusM")?;
    if outer_radius_m > input.body_radius_m {
        return Err("Core outer radius cannot exceed body radius.".into());
    }
    if input.structure_kind == CoreStructureKind::Absent {
        if !input.shells.is_empty() {
            return Err("An absent core must not contain core shells.".into());
        }
        return Ok(PlanetaryCoreSnapshot {
            body_id: input.body_id.clone(), structure_kind: input.structure_kind,
            core_radius_m: 0.0, core_mass_kg: 0.0, core_mass_fraction_of_body: 0.0,
            solid_mass_fraction_of_core: 0.0, liquid_mass_fraction_of_core: 0.0,
            metallic_mass_fraction_of_core: 0.0, dynamo_potential: "none".into(),
            shells: Vec::new(),
            caveats: vec!["Core absence is an explicit model choice, not inferred from unassigned body mass.".into()],
        });
    }
    if input.shells.is_empty() {
        return Err("A non-absent core must contain at least one shell.".into());
    }

    let mut ids = BTreeSet::new();
    let mut radius = outer_radius_m;
    let mut mass = 0.0;
    let mut solid_mass = 0.0;
    let mut liquid_mass = 0.0;
    let mut metallic_mass = 0.0;
    let mut snapshots = Vec::with_capacity(input.shells.len());

    for shell in &input.shells {
        if shell.id.trim().is_empty() || !ids.insert(shell.id.clone()) {
            return Err("Core shell IDs must be non-empty and unique.".into());
        }
        positive(shell.thickness_m, "coreShellThicknessM")?;
        positive(shell.reference_density_kg_m3, "coreReferenceDensity")?;
        non_negative(shell.reference_pressure_pa, "coreReferencePressure")?;
        positive(shell.bulk_modulus_pa, "coreBulkModulus")?;
        positive(shell.temperature_k, "coreTemperatureK")?;
        validate_composition(&shell.composition)?;

        let inner = radius - shell.thickness_m;
        if inner <= 0.0 {
            return Err("Core shells extend beyond the body's centre.".into());
        }
        // Murnaghan compression with a pressure-softened thermal-expansion correction.
        // Fe-Ni reference derivatives are applied to the caller's shell-specific
        // reference density and bulk modulus, preserving the supplied core inventory.
        let pressure_estimate = shell.reference_pressure_pa;
        let iron_parameters = crate::planetary_equation_of_state::reference_parameters(
            crate::planetary_equation_of_state::CondensedEosMaterial::IronNickelAlloy,
        );
        let pressure_ratio = iron_parameters.pressure_derivative
            * pressure_estimate / shell.bulk_modulus_pa;
        let compression_density_factor = (1.0 + pressure_ratio)
            .powf(1.0 / iron_parameters.pressure_derivative);
        let alpha_effective = iron_parameters.thermal_expansivity_per_k
            / (1.0 + pressure_ratio).sqrt();
        let thermal_density_factor = (-alpha_effective
            * (shell.temperature_k - iron_parameters.reference_temperature_k)).exp();
        let density_factor = compression_density_factor * thermal_density_factor;
        if !density_factor.is_finite() || density_factor <= 0.1 || density_factor > 3.0 {
            return Err("Core pressure-temperature EOS correction is outside the supported reduced-order range.".into());
        }
        let density = shell.reference_density_kg_m3 * density_factor;
        let volume = FOUR_PI_OVER_THREE * (radius.powi(3) - inner.powi(3));
        let shell_mass = volume * density;
        if !shell_mass.is_finite() || shell_mass <= 0.0 {
            return Err("Core shell produced an invalid mass.".into());
        }
        let metallic_fraction: f64 = shell.composition.iter().filter(|item| {
            matches!(item.constituent, CoreConstituent::Iron | CoreConstituent::Nickel)
        }).map(|item| item.mass_fraction).sum();
        match shell.phase {
            CorePhase::Solid => solid_mass += shell_mass,
            CorePhase::Liquid | CorePhase::Slushy | CorePhase::Supercritical => liquid_mass += shell_mass,
        }
        metallic_mass += shell_mass * metallic_fraction;
        mass += shell_mass;
        snapshots.push(PlanetaryCoreShellSnapshot {
            id: shell.id.clone(), phase: shell.phase, thickness_m: shell.thickness_m,
            outer_radius_m: radius, inner_radius_m: inner,
            reference_density_kg_m3: shell.reference_density_kg_m3,
            effective_density_kg_m3: density, reference_pressure_pa: shell.reference_pressure_pa,
            estimated_pressure_pa: pressure_estimate, temperature_k: shell.temperature_k,
            mass_kg: shell_mass, composition: shell.composition.clone(),
        });
        radius = inner;
    }
    if mass >= input.body_mass_kg {
        return Err("Core mass must be smaller than total body mass.".into());
    }
    let solid_fraction = solid_mass / mass;
    let liquid_fraction = liquid_mass / mass;
    let metallic_fraction = metallic_mass / mass;
    let dynamo = if liquid_fraction < 0.05 || metallic_fraction < 0.15 {
        "unlikely-from-core-state-alone"
    } else if liquid_fraction > 0.2 && metallic_fraction > 0.5 {
        "dynamo-favoured-if-sustained-convection-exists"
    } else {
        "conditional-or-weak"
    };
    Ok(PlanetaryCoreSnapshot {
        body_id: input.body_id.clone(), structure_kind: input.structure_kind,
        core_radius_m: radius, core_mass_kg: mass,
        core_mass_fraction_of_body: mass / input.body_mass_kg,
        solid_mass_fraction_of_core: solid_fraction,
        liquid_mass_fraction_of_core: liquid_fraction,
        metallic_mass_fraction_of_core: metallic_fraction,
        dynamo_potential: dynamo.into(), shells: snapshots,
        caveats: vec![
            "Core composition is a reduced bulk inventory; alloy activity, light-element partitioning and trace chemistry are unresolved.".into(),
            "Core density uses a reduced-order Murnaghan Fe-Ni compression law with pressure-softened thermal expansion; alloy-specific free-energy and light-element corrections remain unresolved.".into(),
            "Pressure is an explicit shell reference input; this module does not solve a self-consistent radial hydrostatic profile.".into(),
            "The dynamo label is a qualitative tendency and does not calculate magnetic-field strength, geometry or time evolution.".into(),
            "Diffuse cores are represented by concentric effective shells; compositional gradients and erosion are not dynamically evolved.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PlanetaryCoreInput {
        PlanetaryCoreInput {
            body_id: "core-world".into(), body_mass_kg: 5.972e24,
            body_radius_m: 6.371e6, structure_kind: CoreStructureKind::Differentiated,
            shells: vec![
                PlanetaryCoreShellInput {
                    id: "liquid-outer-core".into(), thickness_m: 2.2e6,
                    reference_density_kg_m3: 11000.0, reference_pressure_pa: 1.5e11,
                    bulk_modulus_pa: 1.4e12, temperature_k: 4500.0, phase: CorePhase::Liquid,
                    composition: vec![
                        CoreConstituentFraction { constituent: CoreConstituent::Iron, mass_fraction: 0.88 },
                        CoreConstituentFraction { constituent: CoreConstituent::Nickel, mass_fraction: 0.06 },
                        CoreConstituentFraction { constituent: CoreConstituent::Sulfur, mass_fraction: 0.06 },
                    ],
                },
                PlanetaryCoreShellInput {
                    id: "solid-inner-core".into(), thickness_m: 1.2e6,
                    reference_density_kg_m3: 12500.0, reference_pressure_pa: 3.0e11,
                    bulk_modulus_pa: 1.6e12, temperature_k: 5200.0, phase: CorePhase::Solid,
                    composition: vec![
                        CoreConstituentFraction { constituent: CoreConstituent::Iron, mass_fraction: 0.92 },
                        CoreConstituentFraction { constituent: CoreConstituent::Nickel, mass_fraction: 0.08 },
                    ],
                },
            ],
        }
    }

    #[test]
    fn resolves_differentiated_core_geometry_mass_and_phase_fractions() {
        let input = sample();
        let result = build_planetary_core(&input, 3.5e6).unwrap();
        assert_eq!(result.shells.len(), 2);
        assert!((result.shells[0].inner_radius_m - result.shells[1].outer_radius_m).abs() < 1e-8);
        assert!(result.core_mass_kg > 0.0 && result.core_mass_kg < input.body_mass_kg);
        assert!(result.liquid_mass_fraction_of_core > 0.0);
        assert!(result.solid_mass_fraction_of_core > 0.0);
        assert!(result.metallic_mass_fraction_of_core > 0.9);
    }

    #[test]
    fn core_density_responds_to_pressure_and_temperature() {
        let input = sample();
        let baseline = build_planetary_core(&input, 3.5e6).unwrap();

        let mut higher_pressure_input = input.clone();
        higher_pressure_input.shells[0].reference_pressure_pa *= 1.5;
        let higher_pressure = build_planetary_core(&higher_pressure_input, 3.5e6).unwrap();
        assert!(higher_pressure.shells[0].effective_density_kg_m3
            > baseline.shells[0].effective_density_kg_m3);

        let mut hotter_input = input;
        hotter_input.shells[0].temperature_k += 1000.0;
        let hotter = build_planetary_core(&hotter_input, 3.5e6).unwrap();
        assert!(hotter.shells[0].effective_density_kg_m3
            < baseline.shells[0].effective_density_kg_m3);
    }

    #[test]
    fn supports_explicit_core_absence() {
        let mut input = sample();
        input.structure_kind = CoreStructureKind::Absent;
        input.shells.clear();
        let result = build_planetary_core(&input, input.body_radius_m).unwrap();
        assert_eq!(result.core_mass_kg, 0.0);
        assert_eq!(result.dynamo_potential, "none");
    }

    #[test]
    fn rejects_non_normalized_composition() {
        let mut input = sample();
        input.shells[0].composition[0].mass_fraction = 0.5;
        assert!(build_planetary_core(&input, 3.5e6).is_err());
    }

    #[test]
    fn rejects_core_that_crosses_the_centre() {
        let mut input = sample();
        input.shells[1].thickness_m = 9.0e6;
        assert!(build_planetary_core(&input, 3.5e6).is_err());
    }

    #[test]
    fn rejects_duplicate_shell_ids() {
        let mut input = sample();
        input.shells[1].id = input.shells[0].id.clone();
        assert!(build_planetary_core(&input, 3.5e6).is_err());
    }
}
