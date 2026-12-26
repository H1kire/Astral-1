//! Conserved, game-scale mineral and elemental composition for generated planets.
//!
//! Mineral phases are derived from the formation-zone bulk solid inventory.
//! The recipes are explicit representative mixtures, not a Gibbs-energy
//! minimization or a high-pressure mineral-physics calculation.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::planetary_materials::{
    element_catalog, mineral_catalog, rock_catalog, Element, Mineral, MineralFraction, RockType,
    resolve_mineral_mixture,
};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SolidMaterialMassFractions {
    pub iron: f64,
    pub silicates: f64,
    pub water_ice: f64,
    pub carbonaceous: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ElementMassInventory {
    pub element: Element,
    pub symbol: String,
    pub mass_kg: f64,
    pub mass_fraction_of_solid: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MineralMassInventory {
    pub mineral: Mineral,
    pub name: String,
    pub formula: String,
    pub mass_kg: f64,
    pub mass_fraction_of_solid: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryMaterialCompositionInput {
    pub body_id: String,
    pub solid_mass_kg: f64,
    pub solid_composition: SolidMaterialMassFractions,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryMaterialCompositionSnapshot {
    pub body_id: String,
    pub solid_mass_kg: f64,
    pub iron_nickel_alloy_mass_kg: f64,
    pub mineral_inventory: Vec<MineralMassInventory>,
    pub elemental_inventory: Vec<ElementMassInventory>,
    pub mineral_mass_kg: f64,
    pub elemental_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub model_basis: String,
    pub caveats: Vec<String>,
}

fn validate(input: &PlanetaryMaterialCompositionInput) -> Result<(), String> {
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    if !input.solid_mass_kg.is_finite() || input.solid_mass_kg <= 0.0 {
        return Err("solidMassKg must be finite and positive.".into());
    }
    let c = &input.solid_composition;
    let values = [c.iron, c.silicates, c.water_ice, c.carbonaceous];
    if values.iter().any(|value| !value.is_finite() || *value < 0.0 || *value > 1.0)
        || (values.iter().sum::<f64>() - 1.0).abs() > 1.0e-8
    {
        return Err("Solid material fractions must be finite, in [0,1], and sum to one.".into());
    }
    Ok(())
}

fn add_recipe(
    target: &mut BTreeMap<Mineral, f64>,
    rock: RockType,
    mass_kg: f64,
) -> Result<(), String> {
    if mass_kg <= 0.0 {
        return Ok(());
    }
    let recipe = rock_catalog().into_iter().find(|item| item.rock == rock)
        .ok_or_else(|| format!("Missing rock recipe for {rock:?}."))?;
    for part in recipe.mineral_fractions {
        *target.entry(part.mineral).or_insert(0.0) += mass_kg * part.mass_fraction;
    }
    Ok(())
}

/// Resolve iron alloy, silicate rock recipes, water ice and carbonaceous phases
/// into explicit mineral and elemental masses. Every output mass closes to the
/// supplied solid-body mass; no untracked mass is silently discarded.
pub fn resolve_planetary_material_composition(
    input: &PlanetaryMaterialCompositionInput,
) -> Result<PlanetaryMaterialCompositionSnapshot, String> {
    validate(input)?;
    let c = &input.solid_composition;
    let mass = input.solid_mass_kg;
    let iron_mass = mass * c.iron;
    let silicate_mass = mass * c.silicates;
    let ice_mass = mass * c.water_ice;
    let carbonaceous_mass = mass * c.carbonaceous;

    let mut minerals = BTreeMap::<Mineral, f64>::new();
    // Silicate inventory is represented by an 85/15 mantle-like/crust-like
    // mixture. This is an explicit default until a generated crust fraction
    // is available from the coupled differentiation model.
    add_recipe(&mut minerals, RockType::Peridotite, silicate_mass * 0.85)?;
    add_recipe(&mut minerals, RockType::Basalt, silicate_mass * 0.15)?;

    if ice_mass > 0.0 {
        *minerals.entry(Mineral::WaterIce).or_insert(0.0) += ice_mass;
    }
    // Carbonaceous solids are represented by graphite, carbonate and sulfide
    // end-members plus hydrated silicate. These are proxy phases, not a claim
    // that all carbon-rich planetesimals share one universal mineralogy.
    for (mineral, fraction) in [
        (Mineral::Graphite, 0.40),
        (Mineral::Calcite, 0.20),
        (Mineral::Dolomite, 0.15),
        (Mineral::Troilite, 0.15),
        (Mineral::Serpentine, 0.10),
    ] {
        if carbonaceous_mass > 0.0 {
            *minerals.entry(mineral).or_insert(0.0) += carbonaceous_mass * fraction;
        }
    }

    let catalogue = mineral_catalog();
    let mut elements = BTreeMap::<Element, f64>::new();
    for (mineral, mineral_mass) in &minerals {
        let definition = catalogue.iter().find(|item| item.mineral == *mineral)
            .ok_or_else(|| format!("Mineral {mineral:?} is missing from the catalogue."))?;
        for (element, fraction) in &definition.elemental_mass_fractions {
            *elements.entry(*element).or_insert(0.0) += mineral_mass * fraction;
        }
    }
    // The metal reservoir is an explicit Fe-Ni alloy proxy, not a mineral.
    *elements.entry(Element::Iron).or_insert(0.0) += iron_mass * 0.90;
    *elements.entry(Element::Nickel).or_insert(0.0) += iron_mass * 0.10;

    let mineral_mass_kg: f64 = minerals.values().sum();
    let elemental_mass_kg: f64 = elements.values().sum();
    let mass_conservation_error_kg = mineral_mass_kg + iron_mass - mass;
    let tolerance = mass.max(1.0) * 1.0e-10;
    if mass_conservation_error_kg.abs() > tolerance
        || (elemental_mass_kg - mass).abs() > tolerance
    {
        return Err("Mineral and elemental inventories failed solid-mass closure.".into());
    }

    let mineral_inventory = minerals.into_iter().map(|(mineral, mineral_mass)| {
        let definition = catalogue.iter().find(|item| item.mineral == mineral).expect("catalogue entry checked above");
        MineralMassInventory {
            mineral,
            name: definition.name.clone(),
            formula: definition.formula.clone(),
            mass_kg: mineral_mass,
            mass_fraction_of_solid: mineral_mass / mass,
        }
    }).collect::<Vec<_>>();

    let element_definitions = element_catalog();
    let elemental_inventory = elements.into_iter().map(|(element, element_mass)| {
        let definition = element_definitions.iter().find(|item| item.element == element).expect("element catalogue is complete");
        ElementMassInventory {
            element,
            symbol: definition.symbol.clone(),
            mass_kg: element_mass,
            mass_fraction_of_solid: element_mass / mass,
        }
    }).collect::<Vec<_>>();

    Ok(PlanetaryMaterialCompositionSnapshot {
        body_id: input.body_id.clone(),
        solid_mass_kg: mass,
        iron_nickel_alloy_mass_kg: iron_mass,
        mineral_mass_kg,
        elemental_mass_kg,
        mass_conservation_error_kg,
        mineral_inventory,
        elemental_inventory,
        model_basis: "Condensation-zone bulk fractions resolved through idealized mineral stoichiometry and representative peridotite/basalt/carbonaceous recipes.".into(),
        caveats: vec![
            "The 85/15 peridotite/basalt split is a game-scale mantle/crust proxy; a dedicated differentiation and crust-generation result should replace it when available.".into(),
            "Carbonaceous material is represented by graphite, carbonate, sulfide and hydrated-silicate proxy phases; organic macromolecules and complex aqueous alteration are not resolved.".into(),
            "Iron is represented as a 90/10 Fe-Ni alloy by mass; light-element partitioning into the core is not yet solved.".into(),
            "Mineral end-members use ideal stoichiometry. Solid solutions, trace elements, isotopes and pressure-dependent phase transitions are not yet resolved.".into(),
            "This model closes the supplied solid inventory; it does not independently predict the disk's initial elemental abundances or run Gibbs free-energy minimization.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> PlanetaryMaterialCompositionInput {
        PlanetaryMaterialCompositionInput {
            body_id: "mineral-world".into(),
            solid_mass_kg: 5.0e24,
            solid_composition: SolidMaterialMassFractions {
                iron: 0.25, silicates: 0.5625, water_ice: 0.0, carbonaceous: 0.1875,
            },
        }
    }

    #[test]
    fn resolves_named_minerals_and_elements_with_closed_solid_mass() {
        let result = resolve_planetary_material_composition(&sample()).unwrap();
        assert!(result.mineral_inventory.iter().any(|item| item.mineral == Mineral::Forsterite));
        assert!(result.mineral_inventory.iter().any(|item| item.mineral == Mineral::Quartz) == false);
        assert!(result.elemental_inventory.iter().any(|item| item.element == Element::Nickel));
        assert!((result.elemental_mass_kg - result.solid_mass_kg).abs() / result.solid_mass_kg < 1.0e-10);
        assert!(result.mass_conservation_error_kg.abs() / result.solid_mass_kg < 1.0e-10);
    }

    #[test]
    fn icy_outer_system_adds_water_ice_and_hydrogen() {
        let mut input = sample();
        input.solid_composition.water_ice = 0.20;
        input.solid_composition.carbonaceous = 0.15;
        input.solid_composition.iron = 0.20;
        input.solid_composition.silicates = 0.45;
        let result = resolve_planetary_material_composition(&input).unwrap();
        assert!(result.mineral_inventory.iter().any(|item| item.mineral == Mineral::WaterIce && item.mass_kg > 0.0));
        assert!(result.elemental_inventory.iter().any(|item| item.element == Element::Hydrogen && item.mass_kg > 0.0));
    }

    #[test]
    fn rejects_non_closing_or_invalid_bulk_composition() {
        let mut input = sample();
        input.solid_composition.iron = 0.9;
        assert!(resolve_planetary_material_composition(&input).is_err());
        input.solid_composition.iron = f64::NAN;
        assert!(resolve_planetary_material_composition(&input).is_err());
    }
}
