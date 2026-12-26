//! Reduced-order molecular/metallic giant-planet envelope composition.
//!
//! The model separates H/He molecular and metallic regimes using a pressure
//! diagnostic and preserves volatile gas species as an explicit deep envelope
//! inventory. It is not a non-ideal H/He equation-of-state or radius solver.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use crate::planetary_materials::{element_catalog, Element};

const G: f64 = 6.67430e-11;
const H2_METALLIZATION_PRESSURE_PA: f64 = 1.4e11;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum GiantEnvelopeRegime {
    GasGiant,
    IceGiant,
    MiniNeptune,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum GiantEnvelopeLayerKind {
    MolecularHydrogenHelium,
    MetallicHydrogenHelium,
    VolatileEnrichedGas,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum GiantInteriorLayerKind {
    MetalRichCore,
    SilicateMantle,
    VolatileRichMantle,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum GiantVolatilePhase {
    WaterIceIh,
    HighPressureWaterIce,
    SuperionicWater,
    DenseVolatileFluid,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantInteriorLayerSnapshot {
    pub kind: GiantInteriorLayerKind,
    pub mass_kg: f64,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub water_ice_mass_fraction: f64,
    pub carbonaceous_mass_fraction: f64,
    pub volatile_phase: Option<GiantVolatilePhase>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantEnvelopeInput {
    pub body_id: String,
    pub regime: GiantEnvelopeRegime,
    pub total_mass_kg: f64,
    pub radius_m: f64,
    pub solid_mass_kg: f64,
    pub iron_mass_kg: f64,
    pub silicate_mass_kg: f64,
    pub water_ice_mass_kg: f64,
    pub carbonaceous_mass_kg: f64,
    pub envelope_mass_kg: f64,
    pub equilibrium_temperature_k: f64,
    pub intrinsic_temperature_k: Option<f64>,
    pub hydrogen_helium_mass_kg: f64,
    pub water_vapour_mass_kg: f64,
    pub carbon_dioxide_mass_kg: f64,
    pub nitrogen_mass_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantEnvelopeElementMassFraction {
    pub element: Element,
    pub symbol: String,
    pub mass_fraction_of_layer: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantEnvelopeLayerSnapshot {
    pub kind: GiantEnvelopeLayerKind,
    pub mass_kg: f64,
    pub pressure_top_pa: f64,
    pub pressure_bottom_pa: f64,
    pub temperature_top_k: f64,
    pub temperature_bottom_k: f64,
    pub hydrogen_mass_fraction: f64,
    pub helium_mass_fraction: f64,
    pub water_vapour_mass_fraction: f64,
    pub carbon_dioxide_mass_fraction: f64,
    pub nitrogen_mass_fraction: f64,
    #[serde(default)]
    pub elemental_mass_fractions: Vec<GiantEnvelopeElementMassFraction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantEnvelopeSnapshot {
    pub body_id: String,
    pub regime: GiantEnvelopeRegime,
    pub envelope_mass_kg: f64,
    pub hydrogen_helium_mass_kg: f64,
    pub volatile_gas_mass_kg: f64,
    pub characteristic_interior_pressure_pa: f64,
    pub hydrogen_metallization_pressure_pa: f64,
    pub estimated_metallic_hydrogen_mass_fraction: f64,
    pub interior_layers: Vec<GiantInteriorLayerSnapshot>,
    pub interior_mass_conservation_error_kg: f64,
    pub layers: Vec<GiantEnvelopeLayerSnapshot>,
    pub mass_conservation_error_kg: f64,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value > 0.0 { Ok(()) }
    else { Err(format!("{name} must be finite and positive.")) }
}

fn non_negative(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value >= 0.0 { Ok(()) }
    else { Err(format!("{name} must be finite and non-negative.")) }
}

fn resolve_giant_envelope_layer_elements(
    layer: &GiantEnvelopeLayerSnapshot,
) -> Result<Vec<GiantEnvelopeElementMassFraction>, String> {
    let species_sum = layer.hydrogen_mass_fraction + layer.helium_mass_fraction
        + layer.water_vapour_mass_fraction + layer.carbon_dioxide_mass_fraction
        + layer.nitrogen_mass_fraction;
    if !species_sum.is_finite() || (species_sum - 1.0).abs() > 1.0e-8 {
        return Err(format!("Giant envelope layer {:?} species fractions must sum to one.", layer.kind));
    }
    let mut masses = BTreeMap::<Element, f64>::new();
    *masses.entry(Element::Hydrogen).or_insert(0.0) += layer.hydrogen_mass_fraction;
    *masses.entry(Element::Helium).or_insert(0.0) += layer.helium_mass_fraction;
    let water_hydrogen_fraction = (2.0 * 1.008) / 18.01528;
    *masses.entry(Element::Hydrogen).or_insert(0.0) += layer.water_vapour_mass_fraction * water_hydrogen_fraction;
    *masses.entry(Element::Oxygen).or_insert(0.0) += layer.water_vapour_mass_fraction * (1.0 - water_hydrogen_fraction);
    let co2_carbon_fraction = 12.011 / 44.0095;
    *masses.entry(Element::Carbon).or_insert(0.0) += layer.carbon_dioxide_mass_fraction * co2_carbon_fraction;
    *masses.entry(Element::Oxygen).or_insert(0.0) += layer.carbon_dioxide_mass_fraction * (1.0 - co2_carbon_fraction);
    *masses.entry(Element::Nitrogen).or_insert(0.0) += layer.nitrogen_mass_fraction;
    masses.retain(|_, mass_fraction| *mass_fraction > 0.0);
    let total = masses.values().sum::<f64>();
    if !total.is_finite() || (total - 1.0).abs() > 1.0e-10 {
        return Err(format!("Giant envelope layer {:?} elemental fractions do not close.", layer.kind));
    }
    let catalogue = element_catalog();
    Ok(masses.into_iter().map(|(element, mass_fraction_of_layer)| {
        let definition = catalogue.iter().find(|item| item.element == element)
            .expect("element catalogue contains all giant envelope species");
        GiantEnvelopeElementMassFraction {
            element,
            symbol: definition.symbol.clone(),
            mass_fraction_of_layer,
        }
    }).collect())
}

/// Build a generation-time envelope passport for gas giants, ice giants and mini-Neptunes.
pub fn build_giant_planet_envelope(input: &GiantEnvelopeInput) -> Result<GiantEnvelopeSnapshot, String> {
    if input.body_id.trim().is_empty() { return Err("bodyId must not be empty.".into()); }
    positive(input.total_mass_kg, "totalMassKg")?;
    positive(input.radius_m, "radiusM")?;
    positive(input.solid_mass_kg, "solidMassKg")?;
    positive(input.envelope_mass_kg, "envelopeMassKg")?;
    for (value, name) in [
        (input.iron_mass_kg, "ironMassKg"),
        (input.silicate_mass_kg, "silicateMassKg"),
        (input.water_ice_mass_kg, "waterIceMassKg"),
        (input.carbonaceous_mass_kg, "carbonaceousMassKg"),
    ] { non_negative(value, name)?; }
    positive(input.equilibrium_temperature_k, "equilibriumTemperatureK")?;
    if let Some(value) = input.intrinsic_temperature_k { positive(value, "intrinsicTemperatureK")?; }
    for (value, name) in [
        (input.hydrogen_helium_mass_kg, "hydrogenHeliumMassKg"),
        (input.water_vapour_mass_kg, "waterVapourMassKg"),
        (input.carbon_dioxide_mass_kg, "carbonDioxideMassKg"),
        (input.nitrogen_mass_kg, "nitrogenMassKg"),
    ] { non_negative(value, name)?; }

    let volatile_mass = input.water_vapour_mass_kg
        + input.carbon_dioxide_mass_kg + input.nitrogen_mass_kg;
    let envelope_species_mass = input.hydrogen_helium_mass_kg + volatile_mass;
    let total_error = input.solid_mass_kg + input.envelope_mass_kg - input.total_mass_kg;
    let interior_error = input.iron_mass_kg + input.silicate_mass_kg
        + input.water_ice_mass_kg + input.carbonaceous_mass_kg - input.solid_mass_kg;
    let species_error = envelope_species_mass - input.envelope_mass_kg;
    let tolerance = input.total_mass_kg.max(1.0) * 1.0e-8;
    if total_error.abs() > tolerance {
        return Err("Solid and envelope masses must close to total planet mass.".into());
    }
    if interior_error.abs() > input.solid_mass_kg.max(1.0) * 1.0e-8 {
        return Err("Iron, silicate, water-ice and carbonaceous interior inventories must close to solid mass.".into());
    }
    if species_error.abs() > input.envelope_mass_kg.max(1.0) * 1.0e-8 {
        return Err("H/He and volatile gas species must close to the envelope mass.".into());
    }
    if input.hydrogen_helium_mass_kg <= 0.0 {
        return Err("A giant-planet envelope requires a non-zero hydrogen/helium inventory.".into());
    }

    // Virial-scale pressure diagnostic for a self-gravitating sphere. It is
    // used only to estimate the molecular-to-metallic H/He transition fraction.
    let characteristic_pressure = 3.0 * G * input.total_mass_kg.powi(2)
        / (8.0 * std::f64::consts::PI * input.radius_m.powi(4));
    positive(characteristic_pressure, "characteristicInteriorPressurePa")?;
    let log_ratio = (characteristic_pressure / H2_METALLIZATION_PRESSURE_PA).log10();
    let metallic_fraction = (1.0 / (1.0 + (-log_ratio / 0.55).exp())).clamp(0.0, 1.0);
    let molecular_fraction = 1.0 - metallic_fraction;

    let surface_gravity = G * input.total_mass_kg / input.radius_m.powi(2);
    let surface_area = 4.0 * std::f64::consts::PI * input.radius_m.powi(2);
    let surface_pressure = input.envelope_mass_kg * surface_gravity / surface_area;
    let transition_pressure = characteristic_pressure
        .min(H2_METALLIZATION_PRESSURE_PA)
        .max(surface_pressure * 1.01)
        .max(1.0);
    let base_pressure = characteristic_pressure.max(transition_pressure * 1.01);
    let surface_temperature = input.intrinsic_temperature_k
        .unwrap_or(input.equilibrium_temperature_k)
        .max(input.equilibrium_temperature_k);
    let molecular_gamma = 7.0 / 5.0;
    let metallic_gamma = 5.0 / 3.0;
    let molecular_bottom_temperature = (surface_temperature
        * (transition_pressure / surface_pressure.max(1.0)).powf((molecular_gamma - 1.0) / molecular_gamma))
        .min(50_000.0);
    let metallic_bottom_temperature = (molecular_bottom_temperature
        * (base_pressure / transition_pressure).powf((metallic_gamma - 1.0) / metallic_gamma))
        .min(100_000.0);

    let solid_volatile_mass = input.water_ice_mass_kg + input.carbonaceous_mass_kg;
    let volatile_phase = if solid_volatile_mass <= 0.0 {
        None
    } else if input.water_ice_mass_kg <= 0.0 {
        Some(GiantVolatilePhase::DenseVolatileFluid)
    } else if characteristic_pressure >= 1.0e11 && metallic_bottom_temperature >= 2_000.0 {
        Some(GiantVolatilePhase::SuperionicWater)
    } else if characteristic_pressure >= 2.0e9 {
        Some(GiantVolatilePhase::HighPressureWaterIce)
    } else {
        Some(GiantVolatilePhase::WaterIceIh)
    };
    let interior_layers = vec![
        GiantInteriorLayerSnapshot {
            kind: GiantInteriorLayerKind::MetalRichCore,
            mass_kg: input.iron_mass_kg,
            pressure_pa: characteristic_pressure,
            temperature_k: metallic_bottom_temperature,
            water_ice_mass_fraction: 0.0,
            carbonaceous_mass_fraction: 0.0,
            volatile_phase: None,
        },
        GiantInteriorLayerSnapshot {
            kind: GiantInteriorLayerKind::SilicateMantle,
            mass_kg: input.silicate_mass_kg,
            pressure_pa: characteristic_pressure * 0.65,
            temperature_k: (surface_temperature + metallic_bottom_temperature) * 0.5,
            water_ice_mass_fraction: 0.0,
            carbonaceous_mass_fraction: 0.0,
            volatile_phase: None,
        },
        GiantInteriorLayerSnapshot {
            kind: GiantInteriorLayerKind::VolatileRichMantle,
            mass_kg: solid_volatile_mass,
            pressure_pa: characteristic_pressure * 0.35,
            temperature_k: metallic_bottom_temperature,
            water_ice_mass_fraction: if solid_volatile_mass > 0.0 { input.water_ice_mass_kg / solid_volatile_mass } else { 0.0 },
            carbonaceous_mass_fraction: if solid_volatile_mass > 0.0 { input.carbonaceous_mass_kg / solid_volatile_mass } else { 0.0 },
            volatile_phase,
        },
    ].into_iter().filter(|layer| layer.mass_kg > 0.0).collect::<Vec<_>>();
    let interior_mass_conservation_error_kg = interior_layers.iter().map(|layer| layer.mass_kg).sum::<f64>() - input.solid_mass_kg;
    if interior_mass_conservation_error_kg.abs() > tolerance {
        return Err("Giant interior layers failed solid mass closure.".into());
    }

    let h2_mass = input.hydrogen_helium_mass_kg * 0.75;
    let helium_mass = input.hydrogen_helium_mass_kg * 0.25;
    let mut layers = Vec::with_capacity(3);
    if molecular_fraction > 1.0e-12 {
        layers.push(GiantEnvelopeLayerSnapshot {
            kind: GiantEnvelopeLayerKind::MolecularHydrogenHelium,
            mass_kg: input.hydrogen_helium_mass_kg * molecular_fraction,
            pressure_top_pa: surface_pressure.max(1.0),
            pressure_bottom_pa: transition_pressure,
            temperature_top_k: surface_temperature,
            temperature_bottom_k: molecular_bottom_temperature,
            hydrogen_mass_fraction: 0.75,
            helium_mass_fraction: 0.25,
            water_vapour_mass_fraction: 0.0,
            carbon_dioxide_mass_fraction: 0.0,
            nitrogen_mass_fraction: 0.0,
            elemental_mass_fractions: Vec::new(),
        });
    }
    if metallic_fraction > 1.0e-12 {
        layers.push(GiantEnvelopeLayerSnapshot {
            kind: GiantEnvelopeLayerKind::MetallicHydrogenHelium,
            mass_kg: input.hydrogen_helium_mass_kg * metallic_fraction,
            pressure_top_pa: transition_pressure,
            pressure_bottom_pa: base_pressure,
            temperature_top_k: molecular_bottom_temperature,
            temperature_bottom_k: metallic_bottom_temperature,
            hydrogen_mass_fraction: 0.75,
            helium_mass_fraction: 0.25,
            water_vapour_mass_fraction: 0.0,
            carbon_dioxide_mass_fraction: 0.0,
            nitrogen_mass_fraction: 0.0,
            elemental_mass_fractions: Vec::new(),
        });
    }
    if volatile_mass > 0.0 {
        layers.push(GiantEnvelopeLayerSnapshot {
            kind: GiantEnvelopeLayerKind::VolatileEnrichedGas,
            mass_kg: volatile_mass,
            pressure_top_pa: base_pressure,
            pressure_bottom_pa: base_pressure * 1.2,
            temperature_top_k: metallic_bottom_temperature,
            temperature_bottom_k: (metallic_bottom_temperature * 1.2_f64.powf(0.25)).min(100_000.0),
            hydrogen_mass_fraction: 0.0,
            helium_mass_fraction: 0.0,
            water_vapour_mass_fraction: input.water_vapour_mass_kg / volatile_mass,
            carbon_dioxide_mass_fraction: input.carbon_dioxide_mass_kg / volatile_mass,
            nitrogen_mass_fraction: input.nitrogen_mass_kg / volatile_mass,
            elemental_mass_fractions: Vec::new(),
        });
    }

    for layer in &mut layers {
        layer.elemental_mass_fractions = resolve_giant_envelope_layer_elements(layer)?;
    }

    let layer_mass: f64 = layers.iter().map(|layer| layer.mass_kg).sum();
    let mass_conservation_error_kg = layer_mass - input.envelope_mass_kg;
    if mass_conservation_error_kg.abs() > tolerance {
        return Err("Giant-envelope layer masses failed envelope mass closure.".into());
    }

    // Keep the species mass split explicit for auditability; these are not
    // additional reservoirs and must not be added to the layer masses again.
    let _ = (h2_mass, helium_mass);
    Ok(GiantEnvelopeSnapshot {
        body_id: input.body_id.clone(),
        regime: input.regime,
        envelope_mass_kg: input.envelope_mass_kg,
        hydrogen_helium_mass_kg: input.hydrogen_helium_mass_kg,
        volatile_gas_mass_kg: volatile_mass,
        characteristic_interior_pressure_pa: characteristic_pressure,
        hydrogen_metallization_pressure_pa: H2_METALLIZATION_PRESSURE_PA,
        estimated_metallic_hydrogen_mass_fraction: metallic_fraction,
        interior_layers,
        interior_mass_conservation_error_kg,
        layers,
        mass_conservation_error_kg,
        caveats: vec![
            "The characteristic pressure is a virial-scale diagnostic, not a resolved central-pressure solution.".into(),
            "Molecular-to-metallic hydrogen partition is a smooth pressure-threshold parameterization; the phase boundary depends on temperature and composition in real H/He mixtures.".into(),
            "Temperature profiles use idealized adiabatic indices. Non-ideal H/He equations of state, helium rain, demixing, electron degeneracy and detailed heavy-element gradients are not solved.".into(),
            "The model partitions envelope mass and composition for a static game passport; it does not independently solve the planet radius or time-dependent atmospheric evolution.".into(),
            "Elemental fractions are derived from the layer's H/He/H2O/CO2/N2 mass fractions by molecular stoichiometry; photochemistry, ionization, trace species and non-ideal chemical reactions are not resolved.".into(),
            "Solid giant interiors separate metal-rich, silicate and volatile-rich reservoirs; high-pressure water phase labels are threshold diagnostics, not a full water/ammonia/methane phase diagram.".into(),
            "Volatile gases are retained as an explicit deep enriched inventory. Their chemical reactions, dissolution in metallic hydrogen and detailed high-pressure ice mixtures require a later thermochemical extension.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(regime: GiantEnvelopeRegime) -> GiantEnvelopeInput {
        let total = 1.0e27;
        let solid = 1.0e26;
        let envelope = total - solid;
        let water = 1.0e23;
        let co2 = 1.0e22;
        let nitrogen = 1.0e22;
        GiantEnvelopeInput {
            body_id: "giant-world".into(),
            regime,
            total_mass_kg: total,
            radius_m: 7.0e7,
            solid_mass_kg: solid,
            iron_mass_kg: solid * 0.20,
            silicate_mass_kg: solid * 0.45,
            water_ice_mass_kg: solid * 0.20,
            carbonaceous_mass_kg: solid * 0.15,
            envelope_mass_kg: envelope,
            equilibrium_temperature_k: 120.0,
            intrinsic_temperature_k: Some(500.0),
            hydrogen_helium_mass_kg: envelope - water - co2 - nitrogen,
            water_vapour_mass_kg: water,
            carbon_dioxide_mass_kg: co2,
            nitrogen_mass_kg: nitrogen,
        }
    }

    #[test]
    fn gas_giant_envelope_closes_mass_and_exposes_hydrogen_regimes() {
        let result = build_giant_planet_envelope(&sample(GiantEnvelopeRegime::GasGiant)).unwrap();
        assert!(result.layers.iter().any(|layer| layer.kind == GiantEnvelopeLayerKind::MolecularHydrogenHelium));
        assert!(result.layers.iter().any(|layer| layer.kind == GiantEnvelopeLayerKind::MetallicHydrogenHelium));
        assert!(result.mass_conservation_error_kg.abs() / result.envelope_mass_kg < 1.0e-10);
        assert!(result.characteristic_interior_pressure_pa > 0.0);
        assert_eq!(result.interior_layers.len(), 3);
        for layer in &result.layers {
            assert!((layer.elemental_mass_fractions.iter().map(|item| item.mass_fraction_of_layer).sum::<f64>() - 1.0).abs() < 1.0e-10);
        }
        let molecular = result.layers.iter().find(|layer| layer.kind == GiantEnvelopeLayerKind::MolecularHydrogenHelium).unwrap();
        assert!(molecular.elemental_mass_fractions.iter().any(|item| item.element == Element::Helium));
        assert!(molecular.elemental_mass_fractions.iter().all(|item| matches!(item.element, Element::Hydrogen | Element::Helium)));
        assert!(result.interior_mass_conservation_error_kg.abs() / result.interior_layers.iter().map(|layer| layer.mass_kg).sum::<f64>() < 1.0e-10);
    }

    #[test]
    fn ice_giant_preserves_volatile_species_as_a_separate_deep_inventory() {
        let result = build_giant_planet_envelope(&sample(GiantEnvelopeRegime::IceGiant)).unwrap();
        let volatile = result.layers.iter().find(|layer| layer.kind == GiantEnvelopeLayerKind::VolatileEnrichedGas).unwrap();
        assert!(volatile.water_vapour_mass_fraction > 0.0);
        assert!(volatile.carbon_dioxide_mass_fraction > 0.0);
        assert!((volatile.water_vapour_mass_fraction + volatile.carbon_dioxide_mass_fraction + volatile.nitrogen_mass_fraction - 1.0).abs() < 1.0e-10);
        for symbol in ["H", "C", "N", "O"] {
            assert!(volatile.elemental_mass_fractions.iter().any(|item| item.symbol == symbol && item.mass_fraction_of_layer > 0.0));
        }
    }

    #[test]
    fn rejects_non_closing_envelope_species() {
        let mut input = sample(GiantEnvelopeRegime::GasGiant);
        input.hydrogen_helium_mass_kg *= 0.5;
        assert!(build_giant_planet_envelope(&input).is_err());
        let mut invalid_interior = sample(GiantEnvelopeRegime::IceGiant);
        invalid_interior.water_ice_mass_kg *= 2.0;
        assert!(build_giant_planet_envelope(&invalid_interior).is_err());
    }
}
