//! Conserved, game-scale mineral and elemental composition for generated planets.
//!
//! Mineral phases are derived from the formation-zone bulk solid inventory.
//! The recipes are explicit representative mixtures, not a Gibbs-energy
//! minimization or a high-pressure mineral-physics calculation.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

use crate::planetary_materials::{
    element_catalog, mineral_catalog, rock_catalog, Element, Mineral, RockType,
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

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum PlanetaryMaterialLayerKind {
    Core,
    Mantle,
    Crust,
    VolatileRichSurface,
    VolatileRichMantle,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryLayerMaterialSnapshot {
    pub layer: PlanetaryMaterialLayerKind,
    pub mass_kg: f64,
    pub iron_nickel_alloy_mass_kg: f64,
    pub organic_matter_mass_kg: f64,
    pub mineral_inventory: Vec<MineralMassInventory>,
    pub elemental_inventory: Vec<ElementMassInventory>,
    pub mineral_mass_kg: f64,
    pub elemental_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryLayeredMaterialCompositionSnapshot {
    pub body_id: String,
    pub solid_mass_kg: f64,
    pub layers: Vec<PlanetaryLayerMaterialSnapshot>,
    pub mass_conservation_error_kg: f64,
    pub partition_basis: String,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OutgassedVolatileFractions {
    pub water_vapour: f64,
    pub carbon_dioxide: f64,
    pub nitrogen: f64,
}

/// Estimate the relative H2O/CO2/N2 outgassing mixture from the body's
/// resolved H/C/O/N elemental reservoirs instead of a fixed universal split.
pub fn derive_outgassed_volatile_fractions(
    input: &PlanetaryMaterialCompositionInput,
) -> Result<OutgassedVolatileFractions, String> {
    let composition = resolve_planetary_material_composition(input)?;
    let mass_of = |element: Element| composition.elemental_inventory.iter()
        .find(|item| item.element == element).map(|item| item.mass_kg).unwrap_or(0.0);
    let hydrogen = mass_of(Element::Hydrogen);
    let carbon = mass_of(Element::Carbon);
    let oxygen = mass_of(Element::Oxygen);
    let nitrogen = mass_of(Element::Nitrogen);

    // Only a bounded fraction of the available hydrogen/oxygen and carbon is
    // treated as accessible to the reduced-order outgassing closure.
    let water_equivalent = (hydrogen * 18.01528 / (2.0 * 1.008))
        .min(oxygen * 18.01528 / 15.999) * 0.15;
    let oxygen_after_water = (oxygen - water_equivalent * 15.999 / 18.01528).max(0.0);
    let carbon_dioxide_equivalent = (carbon * 44.0095 / 12.011)
        .min(oxygen_after_water * 44.0095 / 32.0) * 0.10;
    let nitrogen_equivalent = nitrogen;
    let total = water_equivalent + carbon_dioxide_equivalent + nitrogen_equivalent;
    if !total.is_finite() || total <= 0.0 {
        return Ok(OutgassedVolatileFractions { water_vapour: 1.0, carbon_dioxide: 0.0, nitrogen: 0.0 });
    }
    Ok(OutgassedVolatileFractions {
        water_vapour: water_equivalent / total,
        carbon_dioxide: carbon_dioxide_equivalent / total,
        nitrogen: nitrogen_equivalent / total,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericElementalInventoryInput {
    pub body_id: String,
    pub hydrogen_helium_mass_kg: f64,
    pub water_vapour_mass_kg: f64,
    pub carbon_dioxide_mass_kg: f64,
    pub nitrogen_mass_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericElementMassInventory {
    pub element: Element,
    pub symbol: String,
    pub mass_kg: f64,
    pub mass_fraction_of_atmosphere: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericElementalInventorySnapshot {
    pub body_id: String,
    pub total_atmospheric_mass_kg: f64,
    pub elements: Vec<AtmosphericElementMassInventory>,
    pub mass_conservation_error_kg: f64,
    pub caveats: Vec<String>,
}

/// Convert the modelled bulk atmospheric species into a conserved elemental ledger.
/// The unresolved H/He bucket uses a 75/25 hydrogen/helium mass split.
pub fn resolve_atmospheric_elemental_inventory(
    input: &AtmosphericElementalInventoryInput,
) -> Result<AtmosphericElementalInventorySnapshot, String> {
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    let species = [
        input.hydrogen_helium_mass_kg,
        input.water_vapour_mass_kg,
        input.carbon_dioxide_mass_kg,
        input.nitrogen_mass_kg,
    ];
    if species.iter().any(|mass| !mass.is_finite() || *mass < 0.0) {
        return Err("Atmospheric species masses must be finite and non-negative.".into());
    }
    let total = species.iter().sum::<f64>();
    if total <= 0.0 {
        return Ok(AtmosphericElementalInventorySnapshot {
            body_id: input.body_id.clone(),
            total_atmospheric_mass_kg: 0.0,
            elements: Vec::new(),
            mass_conservation_error_kg: 0.0,
            caveats: vec!["The atmosphere is absent; no elemental atmospheric inventory is emitted.".into()],
        });
    }

    let mut masses = BTreeMap::<Element, f64>::new();
    let hhe = input.hydrogen_helium_mass_kg;
    *masses.entry(Element::Hydrogen).or_insert(0.0) += hhe * 0.75;
    *masses.entry(Element::Helium).or_insert(0.0) += hhe * 0.25;

    let water_hydrogen_fraction = (2.0 * 1.008) / 18.01528;
    *masses.entry(Element::Hydrogen).or_insert(0.0) += input.water_vapour_mass_kg * water_hydrogen_fraction;
    *masses.entry(Element::Oxygen).or_insert(0.0) += input.water_vapour_mass_kg * (1.0 - water_hydrogen_fraction);

    let co2_carbon_fraction = 12.011 / 44.0095;
    *masses.entry(Element::Carbon).or_insert(0.0) += input.carbon_dioxide_mass_kg * co2_carbon_fraction;
    *masses.entry(Element::Oxygen).or_insert(0.0) += input.carbon_dioxide_mass_kg * (1.0 - co2_carbon_fraction);
    *masses.entry(Element::Nitrogen).or_insert(0.0) += input.nitrogen_mass_kg;

    let elemental_total = masses.values().sum::<f64>();
    let error = elemental_total - total;
    if error.abs() > total.max(1.0) * 1.0e-10 {
        return Err("Atmospheric elemental inventory failed mass closure.".into());
    }
    let catalogue = element_catalog();
    let elements = masses.into_iter().map(|(element, mass_kg)| {
        let definition = catalogue.iter().find(|item| item.element == element)
            .expect("element catalogue contains every atmospheric element");
        AtmosphericElementMassInventory {
            element,
            symbol: definition.symbol.clone(),
            mass_kg,
            mass_fraction_of_atmosphere: mass_kg / total,
        }
    }).collect();

    Ok(AtmosphericElementalInventorySnapshot {
        body_id: input.body_id.clone(),
        total_atmospheric_mass_kg: total,
        elements,
        mass_conservation_error_kg: error,
        caveats: vec![
            "The H/He reservoir is split into 75% hydrogen and 25% helium by mass because the upstream atmosphere model does not yet carry separate H2 and He inventories.".into(),
            "Water vapour, carbon dioxide and molecular nitrogen are converted by molecular stoichiometry; photochemistry, ionization, isotopes and trace species are not included.".into(),
        ],
    })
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
    pub organic_matter_mass_kg: f64,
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

/// Resolve differentiated solid-planet mineral reservoirs.
pub fn resolve_planetary_layered_material_composition(
    input: &PlanetaryMaterialCompositionInput,
) -> Result<PlanetaryLayeredMaterialCompositionSnapshot, String> {
    resolve_layered_material_composition(input, false)
}

/// Resolve giant-planet core, silicate mantle and volatile-rich deep mantle.
/// Gas/ice giants intentionally receive no basaltic or continental crust layer.
pub fn resolve_giant_planet_layered_material_composition(
    input: &PlanetaryMaterialCompositionInput,
) -> Result<PlanetaryLayeredMaterialCompositionSnapshot, String> {
    resolve_layered_material_composition(input, true)
}

fn resolve_layered_material_composition(
    input: &PlanetaryMaterialCompositionInput,
    giant_architecture: bool,
) -> Result<PlanetaryLayeredMaterialCompositionSnapshot, String> {
    validate(input)?;
    let c = &input.solid_composition;
    let mass = input.solid_mass_kg;
    let iron = mass * c.iron;
    let silicates = mass * c.silicates;
    let water_ice = mass * c.water_ice;
    let carbonaceous = mass * c.carbonaceous;
    let volatile_layer = if giant_architecture {
        PlanetaryMaterialLayerKind::VolatileRichMantle
    } else {
        PlanetaryMaterialLayerKind::VolatileRichSurface
    };
    let mut mineral_maps = BTreeMap::<PlanetaryMaterialLayerKind, BTreeMap<Mineral, f64>>::new();
    let mut alloy = BTreeMap::<PlanetaryMaterialLayerKind, f64>::new();
    let mut organics = BTreeMap::<PlanetaryMaterialLayerKind, f64>::new();
    alloy.insert(PlanetaryMaterialLayerKind::Core, iron);
    add_recipe(mineral_maps.entry(PlanetaryMaterialLayerKind::Mantle).or_default(),
        RockType::Peridotite, silicates * if giant_architecture { 1.0 } else { 0.85 })?;
    if !giant_architecture {
        add_recipe(mineral_maps.entry(PlanetaryMaterialLayerKind::Crust).or_default(),
            RockType::Basalt, silicates * 0.15)?;
    }
    let carbon_parts = if giant_architecture {
        vec![
            (volatile_layer, Mineral::Graphite, 0.30),
            (volatile_layer, Mineral::Calcite, 0.15),
            (volatile_layer, Mineral::Dolomite, 0.10),
            (volatile_layer, Mineral::Troilite, 0.15),
            (volatile_layer, Mineral::Serpentine, 0.10),
        ]
    } else {
        vec![
            (PlanetaryMaterialLayerKind::Mantle, Mineral::Graphite, 0.30),
            (PlanetaryMaterialLayerKind::Crust, Mineral::Calcite, 0.15),
            (PlanetaryMaterialLayerKind::Crust, Mineral::Dolomite, 0.10),
            (PlanetaryMaterialLayerKind::Mantle, Mineral::Troilite, 0.15),
            (PlanetaryMaterialLayerKind::Mantle, Mineral::Serpentine, 0.10),
        ]
    };
    for (layer, mineral, fraction) in carbon_parts {
        *mineral_maps.entry(layer).or_default().entry(mineral).or_insert(0.0)
            += carbonaceous * fraction;
    }
    let organic_mass = carbonaceous * 0.20;
    organics.insert(if giant_architecture { volatile_layer } else { PlanetaryMaterialLayerKind::Crust }, organic_mass);
    *mineral_maps.entry(volatile_layer).or_default()
        .entry(Mineral::WaterIce).or_insert(0.0) += water_ice;

    let mineral_catalogue = mineral_catalog();
    let element_catalogue = element_catalog();
    let layer_order = if giant_architecture {
        vec![PlanetaryMaterialLayerKind::Core, PlanetaryMaterialLayerKind::Mantle,
            PlanetaryMaterialLayerKind::VolatileRichMantle]
    } else {
        vec![PlanetaryMaterialLayerKind::Core, PlanetaryMaterialLayerKind::Mantle,
            PlanetaryMaterialLayerKind::Crust, PlanetaryMaterialLayerKind::VolatileRichSurface]
    };
    let mut layers = Vec::new();
    for layer in layer_order {
        let minerals = mineral_maps.remove(&layer).unwrap_or_default();
        let alloy_mass = alloy.get(&layer).copied().unwrap_or(0.0);
        let organic_mass = organics.get(&layer).copied().unwrap_or(0.0);
        let mineral_mass = minerals.values().sum::<f64>();
        let mut elements = BTreeMap::<Element, f64>::new();
        for (mineral, mineral_kg) in &minerals {
            let definition = mineral_catalogue.iter().find(|item| item.mineral == *mineral)
                .ok_or_else(|| format!("Missing mineral definition for {mineral:?}."))?;
            for (element, fraction) in &definition.elemental_mass_fractions {
                *elements.entry(*element).or_insert(0.0) += mineral_kg * fraction;
            }
        }
        if alloy_mass > 0.0 {
            *elements.entry(Element::Iron).or_insert(0.0) += alloy_mass * 0.90;
            *elements.entry(Element::Nickel).or_insert(0.0) += alloy_mass * 0.10;
        }
        if organic_mass > 0.0 {
            for (element, fraction) in [(Element::Carbon, 0.55), (Element::Hydrogen, 0.10),
                (Element::Oxygen, 0.20), (Element::Nitrogen, 0.10), (Element::Sulfur, 0.05)] {
                *elements.entry(element).or_insert(0.0) += organic_mass * fraction;
            }
        }
        let layer_mass = mineral_mass + alloy_mass + organic_mass;
        if layer_mass <= 0.0 { continue; }
        let elemental_mass = elements.values().sum::<f64>();
        let error = elemental_mass - layer_mass;
        if error.abs() > layer_mass.max(1.0) * 1.0e-10 {
            return Err(format!("Layer {layer:?} elemental inventory does not close."));
        }
        let mineral_inventory = minerals.into_iter().map(|(mineral, mass_kg)| {
            let definition = mineral_catalogue.iter().find(|item| item.mineral == mineral)
                .expect("mineral catalogue entry checked above");
            MineralMassInventory { mineral, name: definition.name.clone(), formula: definition.formula.clone(),
                mass_kg, mass_fraction_of_solid: mass_kg / mass }
        }).collect();
        let elemental_inventory = elements.into_iter().map(|(element, mass_kg)| {
            let definition = element_catalogue.iter().find(|item| item.element == element)
                .expect("element catalogue contains every resolved element");
            ElementMassInventory { element, symbol: definition.symbol.clone(), mass_kg,
                mass_fraction_of_solid: mass_kg / mass }
        }).collect();
        layers.push(PlanetaryLayerMaterialSnapshot { layer, mass_kg: layer_mass,
            iron_nickel_alloy_mass_kg: alloy_mass, organic_matter_mass_kg: organic_mass,
            mineral_inventory, elemental_inventory, mineral_mass_kg: mineral_mass,
            elemental_mass_kg: elemental_mass, mass_conservation_error_kg: error });
    }
    let accounted = layers.iter().map(|layer| layer.mass_kg).sum::<f64>();
    let error = accounted - mass;
    if error.abs() > mass.max(1.0) * 1.0e-10 {
        return Err("Layered mineral reservoirs do not close to the supplied solid mass.".into());
    }
    Ok(PlanetaryLayeredMaterialCompositionSnapshot {
        body_id: input.body_id.clone(), solid_mass_kg: mass, layers,
        mass_conservation_error_kg: error,
        partition_basis: if giant_architecture {
            "Giant architecture: iron-nickel alloy core, a peridotite-dominated silicate mantle, and a deep volatile-rich mantle containing water ice, carbonaceous mineral phases and CHON-bearing organics; no crust is assigned.".into()
        } else {
            "Solid-planet architecture: iron-nickel core; silicates use an 85% peridotite mantle and 15% basaltic crust split; carbonaceous phases follow explicit graphite/sulfide/serpentine mantle and carbonate/organic crust recipes; water ice is retained in a volatile-rich surface reservoir.".into()
        },
        caveats: vec![
            "Layer mass partition is a reduced-order differentiation prior, not a solved magma-ocean crystallization, fractional-crystallization or giant-planet heavy-element gradient model.".into(),
            "Mineral identities and elemental abundances use ideal end-member stoichiometry; pressure-dependent polymorphs, solid solutions, trace elements and isotopes are not resolved.".into(),
            if giant_architecture {
                "The volatile-rich mantle is a deep heavy-element reservoir proxy; water/ammonia/methane mixtures, dissolution in metallic hydrogen and detailed high-pressure phase diagrams are not solved.".into()
            } else {
                "The volatile-rich surface reservoir is a material inventory, not a claim that all water ice remains exposed at the final surface; burial, ocean formation and atmospheric exchange are separate coupled processes.".into()
            },
        ],
    })
}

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
    // Carbonaceous solids are represented by graphite, carbonate, sulfide,
    // hydrated silicate and a separate CHON-bearing organic proxy reservoir.
    // Organic matter is not mislabeled as a mineral phase.
    for (mineral, fraction) in [
        (Mineral::Graphite, 0.30),
        (Mineral::Calcite, 0.15),
        (Mineral::Dolomite, 0.10),
        (Mineral::Troilite, 0.15),
        (Mineral::Serpentine, 0.10),
    ] {
        if carbonaceous_mass > 0.0 {
            *minerals.entry(mineral).or_insert(0.0) += carbonaceous_mass * fraction;
        }
    }

    let organic_matter_mass_kg = carbonaceous_mass * 0.20;
    let catalogue = mineral_catalog();
    let mut elements = BTreeMap::<Element, f64>::new();
    for (mineral, mineral_mass) in &minerals {
        let definition = catalogue.iter().find(|item| item.mineral == *mineral)
            .ok_or_else(|| format!("Mineral {mineral:?} is missing from the catalogue."))?;
        for (element, fraction) in &definition.elemental_mass_fractions {
            *elements.entry(*element).or_insert(0.0) += mineral_mass * fraction;
        }
    }
    // Carbonaceous organic proxy: CHON plus sulfur, represented by an explicit
    // elemental recipe so nitrogen-bearing outgassing has a tracked source.
    for (element, fraction) in [
        (Element::Carbon, 0.55), (Element::Hydrogen, 0.10),
        (Element::Oxygen, 0.20), (Element::Nitrogen, 0.10),
        (Element::Sulfur, 0.05),
    ] {
        *elements.entry(element).or_insert(0.0) += organic_matter_mass_kg * fraction;
    }
    // The metal reservoir is an explicit Fe-Ni alloy proxy, not a mineral.
    *elements.entry(Element::Iron).or_insert(0.0) += iron_mass * 0.90;
    *elements.entry(Element::Nickel).or_insert(0.0) += iron_mass * 0.10;

    let mineral_mass_kg: f64 = minerals.values().sum();
    let elemental_mass_kg: f64 = elements.values().sum();
    let mass_conservation_error_kg = mineral_mass_kg + iron_mass + organic_matter_mass_kg - mass;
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
        organic_matter_mass_kg,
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
    fn carbonaceous_reservoir_contains_tracked_nitrogen_and_organic_matter() {
        let result = resolve_planetary_material_composition(&sample()).unwrap();
        assert!(result.organic_matter_mass_kg > 0.0);
        assert!(result.elemental_inventory.iter().any(|item| item.element == Element::Nitrogen && item.mass_kg > 0.0));
        assert!((result.mineral_mass_kg + result.iron_nickel_alloy_mass_kg + result.organic_matter_mass_kg
            - result.solid_mass_kg).abs() / result.solid_mass_kg < 1.0e-10);
    }

    #[test]
    fn outgassing_species_are_derived_from_available_elements() {
        let result = derive_outgassed_volatile_fractions(&sample()).unwrap();
        assert!((result.water_vapour + result.carbon_dioxide + result.nitrogen - 1.0).abs() < 1.0e-10);
        assert!(result.carbon_dioxide > 0.0);
        assert!(result.nitrogen > 0.0);
    }

    #[test]
    fn layered_material_inventory_closes_and_separates_core_mantle_crust_and_ice() {
        let result = resolve_planetary_layered_material_composition(&sample()).unwrap();
        assert!(result.layers.iter().any(|layer| layer.layer == PlanetaryMaterialLayerKind::Core));
        assert!(result.layers.iter().any(|layer| layer.layer == PlanetaryMaterialLayerKind::Mantle));
        assert!(result.layers.iter().any(|layer| layer.layer == PlanetaryMaterialLayerKind::Crust));
        assert!((result.layers.iter().map(|layer| layer.mass_kg).sum::<f64>()
            - result.solid_mass_kg).abs() / result.solid_mass_kg < 1.0e-10);
        let mantle = result.layers.iter().find(|layer| layer.layer == PlanetaryMaterialLayerKind::Mantle).unwrap();
        assert!(mantle.mineral_inventory.iter().any(|item| item.mineral == Mineral::Forsterite));
        let crust = result.layers.iter().find(|layer| layer.layer == PlanetaryMaterialLayerKind::Crust).unwrap();
        assert!(crust.mineral_inventory.iter().any(|item| item.mineral == Mineral::Calcite));
        assert!(crust.organic_matter_mass_kg > 0.0);
    }

    #[test]
    fn giant_material_architecture_has_deep_volatile_mantle_and_no_crust() {
        let result = resolve_giant_planet_layered_material_composition(&sample()).unwrap();
        assert!(result.layers.iter().any(|layer| layer.layer == PlanetaryMaterialLayerKind::Core));
        assert!(result.layers.iter().any(|layer| layer.layer == PlanetaryMaterialLayerKind::Mantle));
        assert!(result.layers.iter().any(|layer| layer.layer == PlanetaryMaterialLayerKind::VolatileRichMantle));
        assert!(!result.layers.iter().any(|layer| layer.layer == PlanetaryMaterialLayerKind::Crust));
        assert!(!result.layers.iter().any(|layer| layer.layer == PlanetaryMaterialLayerKind::VolatileRichSurface));
        let volatile = result.layers.iter().find(|layer| layer.layer == PlanetaryMaterialLayerKind::VolatileRichMantle).unwrap();
        assert!(volatile.mineral_inventory.iter().any(|item| item.mineral == Mineral::WaterIce));
        assert!(volatile.organic_matter_mass_kg > 0.0);
        assert!((result.layers.iter().map(|layer| layer.mass_kg).sum::<f64>()
            - result.solid_mass_kg).abs() / result.solid_mass_kg < 1.0e-10);
    }

    #[test]
    fn atmospheric_species_resolve_to_a_closed_elemental_inventory() {
        let result = resolve_atmospheric_elemental_inventory(&AtmosphericElementalInventoryInput {
            body_id: "air-world".into(),
            hydrogen_helium_mass_kg: 7.5e20,
            water_vapour_mass_kg: 1.0e20,
            carbon_dioxide_mass_kg: 1.0e19,
            nitrogen_mass_kg: 2.0e19,
        }).unwrap();
        assert!(result.elements.iter().any(|item| item.element == Element::Helium));
        assert!(result.elements.iter().any(|item| item.element == Element::Nitrogen));
        assert!((result.elements.iter().map(|item| item.mass_kg).sum::<f64>()
            - result.total_atmospheric_mass_kg).abs() / result.total_atmospheric_mass_kg < 1.0e-10);
    }

    #[test]
    fn airless_body_has_an_explicit_empty_atmospheric_inventory() {
        let result = resolve_atmospheric_elemental_inventory(&AtmosphericElementalInventoryInput {
            body_id: "airless-world".into(),
            hydrogen_helium_mass_kg: 0.0,
            water_vapour_mass_kg: 0.0,
            carbon_dioxide_mass_kg: 0.0,
            nitrogen_mass_kg: 0.0,
        }).unwrap();
        assert!(result.elements.is_empty());
        assert_eq!(result.total_atmospheric_mass_kg, 0.0);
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
