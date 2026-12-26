//! Planetary elemental, mineralogical and petrological reference model.
//!
//! This is a game-scale material catalogue, not a full thermodynamic database.
//! Mineral formulas are idealized end-members; natural solid solutions are
//! represented by separate end-members until a later composition model blends them.
//! Rock recipes are representative mass fractions, not universal terrestrial averages.

use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Element {
    Hydrogen, Helium, Carbon, Nitrogen, Oxygen, Sodium, Magnesium, Aluminium, Silicon, Sulfur,
    Potassium, Calcium, Titanium, Chromium, Manganese, Iron, Nickel,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ElementDefinition {
    pub element: Element,
    pub symbol: String,
    /// Standard atomic weight in grams per mole. Representative terrestrial values.
    pub atomic_weight_g_mol: f64,
}

pub fn element_catalog() -> Vec<ElementDefinition> {
    use Element::*;
    vec![
        ElementDefinition { element: Hydrogen, symbol: "H".into(), atomic_weight_g_mol: 1.008 },
        ElementDefinition { element: Helium, symbol: "He".into(), atomic_weight_g_mol: 4.002602 },
        ElementDefinition { element: Nitrogen, symbol: "N".into(), atomic_weight_g_mol: 14.007 },
        ElementDefinition { element: Carbon, symbol: "C".into(), atomic_weight_g_mol: 12.011 },
        ElementDefinition { element: Oxygen, symbol: "O".into(), atomic_weight_g_mol: 15.999 },
        ElementDefinition { element: Sodium, symbol: "Na".into(), atomic_weight_g_mol: 22.989769 },
        ElementDefinition { element: Magnesium, symbol: "Mg".into(), atomic_weight_g_mol: 24.305 },
        ElementDefinition { element: Aluminium, symbol: "Al".into(), atomic_weight_g_mol: 26.981538 },
        ElementDefinition { element: Silicon, symbol: "Si".into(), atomic_weight_g_mol: 28.085 },
        ElementDefinition { element: Sulfur, symbol: "S".into(), atomic_weight_g_mol: 32.06 },
        ElementDefinition { element: Potassium, symbol: "K".into(), atomic_weight_g_mol: 39.0983 },
        ElementDefinition { element: Calcium, symbol: "Ca".into(), atomic_weight_g_mol: 40.078 },
        ElementDefinition { element: Titanium, symbol: "Ti".into(), atomic_weight_g_mol: 47.867 },
        ElementDefinition { element: Chromium, symbol: "Cr".into(), atomic_weight_g_mol: 51.9961 },
        ElementDefinition { element: Manganese, symbol: "Mn".into(), atomic_weight_g_mol: 54.938044 },
        ElementDefinition { element: Iron, symbol: "Fe".into(), atomic_weight_g_mol: 55.845 },
        ElementDefinition { element: Nickel, symbol: "Ni".into(), atomic_weight_g_mol: 58.6934 },
    ]
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum Mineral {
    Forsterite, Fayalite, Enstatite, Ferrosilite, Diopside,
    Anorthite, Albite, Orthoclase, Quartz, Magnetite, Hematite,
    Troilite, Graphite, WaterIce, Serpentine, Spinel, Muscovite, Biotite, Tremolite, Calcite, Dolomite, Gypsum, Kaolinite,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum MineralGroup {
    Olivine, Pyroxene, Feldspar, Tectosilicate, Amphibole, Oxide, Sulfide, NativeElement, Ice, Phyllosilicate, Carbonate, Sulfate,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ElementStoichiometry {
    pub element: Element,
    pub atoms_per_formula_unit: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MineralDefinition {
    pub mineral: Mineral,
    pub name: String,
    /// Idealized end-member formula, e.g. Mg2SiO4.
    pub formula: String,
    pub group: MineralGroup,
    pub stoichiometry: Vec<ElementStoichiometry>,
    pub molar_mass_g_mol: f64,
    pub elemental_mass_fractions: BTreeMap<Element, f64>,
    pub caveats: Vec<String>,
}

fn atomic_weight(element: Element) -> f64 {
    element_catalog().into_iter().find(|x| x.element == element)
        .expect("every supported element has an atomic weight").atomic_weight_g_mol
}

fn mineral(
    id: Mineral, name: &str, formula: &str, group: MineralGroup,
    atoms: &[(Element, f64)],
) -> MineralDefinition {
    let molar_mass: f64 = atoms.iter().map(|(e, n)| atomic_weight(*e) * n).sum();
    let elemental_mass_fractions = atoms.iter()
        .map(|(e, n)| (*e, atomic_weight(*e) * n / molar_mass))
        .collect();
    MineralDefinition {
        mineral: id, name: name.into(), formula: formula.into(), group,
        stoichiometry: atoms.iter().map(|(element, atoms_per_formula_unit)| ElementStoichiometry {
            element: *element, atoms_per_formula_unit: *atoms_per_formula_unit,
        }).collect(),
        molar_mass_g_mol: molar_mass, elemental_mass_fractions,
        caveats: vec!["Idealized mineral end-member; natural substitutions and trace elements are not represented.".into()],
    }
}

/// Idealized mineral catalogue used to convert mineral mass into elemental mass.
pub fn mineral_catalog() -> Vec<MineralDefinition> {
    use Element::*;
    use Mineral::*;
    use MineralGroup::*;
    vec![
        mineral(Forsterite, "Forsterite", "Mg2SiO4", Olivine, &[(Magnesium,2.0),(Silicon,1.0),(Oxygen,4.0)]),
        mineral(Fayalite, "Fayalite", "Fe2SiO4", Olivine, &[(Iron,2.0),(Silicon,1.0),(Oxygen,4.0)]),
        mineral(Enstatite, "Enstatite", "MgSiO3", Pyroxene, &[(Magnesium,1.0),(Silicon,1.0),(Oxygen,3.0)]),
        mineral(Ferrosilite, "Ferrosilite", "FeSiO3", Pyroxene, &[(Iron,1.0),(Silicon,1.0),(Oxygen,3.0)]),
        mineral(Diopside, "Diopside", "CaMgSi2O6", Pyroxene, &[(Calcium,1.0),(Magnesium,1.0),(Silicon,2.0),(Oxygen,6.0)]),
        mineral(Anorthite, "Anorthite", "CaAl2Si2O8", Feldspar, &[(Calcium,1.0),(Aluminium,2.0),(Silicon,2.0),(Oxygen,8.0)]),
        mineral(Albite, "Albite", "NaAlSi3O8", Feldspar, &[(Sodium,1.0),(Aluminium,1.0),(Silicon,3.0),(Oxygen,8.0)]),
        mineral(Orthoclase, "Orthoclase", "KAlSi3O8", Feldspar, &[(Potassium,1.0),(Aluminium,1.0),(Silicon,3.0),(Oxygen,8.0)]),
        mineral(Quartz, "Quartz", "SiO2", Tectosilicate, &[(Silicon,1.0),(Oxygen,2.0)]),
        mineral(Magnetite, "Magnetite", "Fe3O4", Oxide, &[(Iron,3.0),(Oxygen,4.0)]),
        mineral(Hematite, "Hematite", "Fe2O3", Oxide, &[(Iron,2.0),(Oxygen,3.0)]),
        mineral(Troilite, "Troilite", "FeS", Sulfide, &[(Iron,1.0),(Sulfur,1.0)]),
        mineral(Graphite, "Graphite", "C", NativeElement, &[(Carbon,1.0)]),
        mineral(WaterIce, "Water ice", "H2O", Ice, &[(Hydrogen,2.0),(Oxygen,1.0)]),
        mineral(Serpentine, "Serpentine", "Mg3Si2O5(OH)4", Phyllosilicate, &[(Magnesium,3.0),(Silicon,2.0),(Oxygen,9.0),(Hydrogen,4.0)]),
        mineral(Spinel, "Chromite-spinel end-member", "FeCr2O4", Oxide, &[(Iron,1.0),(Chromium,2.0),(Oxygen,4.0)]),
        mineral(Muscovite, "Muscovite", "KAl3Si3O12H2", Phyllosilicate, &[(Potassium,1.0),(Aluminium,3.0),(Silicon,3.0),(Oxygen,12.0),(Hydrogen,2.0)]),
        mineral(Biotite, "Magnesium-rich biotite end-member", "KMg3AlSi3O12H2", Phyllosilicate, &[(Potassium,1.0),(Magnesium,3.0),(Aluminium,1.0),(Silicon,3.0),(Oxygen,12.0),(Hydrogen,2.0)]),
        mineral(Tremolite, "Tremolite amphibole end-member", "Ca2Mg5Si8O24H2", Amphibole, &[(Calcium,2.0),(Magnesium,5.0),(Silicon,8.0),(Oxygen,24.0),(Hydrogen,2.0)]),
        mineral(Calcite, "Calcite", "CaCO3", Carbonate, &[(Calcium,1.0),(Carbon,1.0),(Oxygen,3.0)]),
        mineral(Dolomite, "Dolomite", "CaMg(CO3)2", Carbonate, &[(Calcium,1.0),(Magnesium,1.0),(Carbon,2.0),(Oxygen,6.0)]),
        mineral(Gypsum, "Gypsum", "CaSO4·2H2O", Sulfate, &[(Calcium,1.0),(Sulfur,1.0),(Oxygen,6.0),(Hydrogen,4.0)]),
        mineral(Kaolinite, "Kaolinite", "Al2Si2O9H4", Phyllosilicate, &[(Aluminium,2.0),(Silicon,2.0),(Oxygen,9.0),(Hydrogen,4.0)]),
    ]
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum RockType { Basalt, Gabbro, Granite, Anorthosite, Peridotite, Dunite, Rhyolite, Andesite, Limestone, Serpentinite }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MineralFraction {
    pub mineral: Mineral,
    /// Mass fraction within the rock or mineral mixture.
    pub mass_fraction: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RockRecipe {
    pub rock: RockType,
    pub name: String,
    pub mineral_fractions: Vec<MineralFraction>,
    pub recipe_scope: String,
    pub caveats: Vec<String>,
}

fn recipe(rock: RockType, name: &str, parts: &[(Mineral, f64)], scope: &str) -> RockRecipe {
    RockRecipe {
        rock, name: name.into(),
        mineral_fractions: parts.iter().map(|(mineral, mass_fraction)| MineralFraction {
            mineral: *mineral, mass_fraction: *mass_fraction,
        }).collect(),
        recipe_scope: scope.into(),
        caveats: vec![
            "Representative game-scale mineral recipe, not a universal composition for every occurrence of this rock.".into(),
            "Grain size, texture, porosity, alteration and trace phases are not resolved by this recipe.".into(),
        ],
    }
}

/// Representative rock recipes. Fractions are normalized mass fractions.
pub fn rock_catalog() -> Vec<RockRecipe> {
    use Mineral::*;
    use RockType::*;
    vec![
        recipe(Basalt, "Basalt", &[(Anorthite,0.30),(Albite,0.15),(Diopside,0.25),(Enstatite,0.15),(Forsterite,0.10),(Magnetite,0.05)], "Mafic volcanic crust; plagioclase and pyroxene dominated."),
        recipe(Gabbro, "Gabbro", &[(Anorthite,0.40),(Albite,0.10),(Diopside,0.25),(Enstatite,0.15),(Forsterite,0.10)], "Coarse-grained mafic intrusive crust."),
        recipe(Granite, "Granite", &[(Quartz,0.30),(Orthoclase,0.32),(Albite,0.28),(Anorthite,0.05),(Magnetite,0.05)], "Felsic continental-type crust; accessory mica and amphibole phases are not yet represented."),
        recipe(Anorthosite, "Anorthosite", &[(Anorthite,0.80),(Albite,0.15),(Diopside,0.05)], "Plagioclase-rich differentiated crust."),
        recipe(Peridotite, "Peridotite", &[(Forsterite,0.65),(Enstatite,0.20),(Diopside,0.10),(Spinel,0.05)], "Ultramafic upper-mantle-like rock."),
        recipe(Dunite, "Dunite", &[(Forsterite,0.90),(Enstatite,0.08),(Spinel,0.02)], "Olivine-dominated ultramafic rock."),
        recipe(Rhyolite, "Rhyolite", &[(Quartz,0.30),(Orthoclase,0.30),(Albite,0.30),(Muscovite,0.08),(Magnetite,0.02)], "Silica-rich felsic volcanic rock."),
        recipe(Andesite, "Andesite", &[(Anorthite,0.30),(Albite,0.15),(Diopside,0.20),(Enstatite,0.15),(Tremolite,0.10),(Magnetite,0.10)], "Intermediate-composition volcanic rock; simplified amphibole-bearing recipe."),
        recipe(Limestone, "Limestone", &[(Calcite,0.90),(Dolomite,0.10)], "Carbonate sedimentary rock; clastic impurities are omitted."),
        recipe(Serpentinite, "Serpentinite", &[(Serpentine,0.90),(Magnetite,0.10)], "Serpentine-rich altered ultramafic rock."),
    ]
}

fn validate_mixture(fractions: &[MineralFraction], name: &str) -> Result<(), String> {
    if fractions.is_empty() { return Err(format!("{name} must contain at least one mineral.")); }
    let mut seen = std::collections::BTreeSet::new();
    let mut sum = 0.0;
    for item in fractions {
        if !seen.insert(item.mineral) { return Err(format!("{name} contains duplicate mineral entries.")); }
        if !item.mass_fraction.is_finite() || item.mass_fraction < 0.0 || item.mass_fraction > 1.0 {
            return Err(format!("{name} mineral fractions must be finite and in [0, 1]."));
        }
        sum += item.mass_fraction;
    }
    if (sum - 1.0).abs() > 1e-8 { return Err(format!("{name} mineral mass fractions must sum to 1.")); }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ElementalMassFraction {
    pub element: Element,
    pub mass_fraction: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MineralMixtureSnapshot {
    pub mineral_fractions: Vec<MineralFraction>,
    pub elemental_mass_fractions: Vec<ElementalMassFraction>,
    pub caveats: Vec<String>,
}

/// Convert a normalized mineral mass mixture into a conserved elemental mass mixture.
pub fn resolve_mineral_mixture(fractions: &[MineralFraction]) -> Result<MineralMixtureSnapshot, String> {
    validate_mixture(fractions, "mineralMixture")?;
    let catalogue = mineral_catalog();
    let mut elements: BTreeMap<Element, f64> = BTreeMap::new();
    for item in fractions {
        let definition = catalogue.iter().find(|m| m.mineral == item.mineral)
            .ok_or_else(|| format!("Mineral {:?} is not present in the material catalogue.", item.mineral))?;
        for (element, fraction) in &definition.elemental_mass_fractions {
            *elements.entry(*element).or_insert(0.0) += item.mass_fraction * fraction;
        }
    }
    let total: f64 = elements.values().sum();
    if (total - 1.0).abs() > 1e-10 {
        return Err("Resolved elemental mass fractions failed to close to unity.".into());
    }
    Ok(MineralMixtureSnapshot {
        mineral_fractions: fractions.to_vec(),
        elemental_mass_fractions: elements.into_iter().map(|(element,mass_fraction)| ElementalMassFraction { element, mass_fraction }).collect(),
        caveats: vec!["Elemental abundances are derived from idealized mineral stoichiometry; isotopes and trace substitutions are omitted.".into()],
    })
}

/// Resolve a named rock recipe through the same elemental mass-closure path.
pub fn resolve_rock_recipe(rock: RockType) -> Result<(RockRecipe, MineralMixtureSnapshot), String> {
    let definition = rock_catalog().into_iter().find(|r| r.rock == rock)
        .ok_or_else(|| format!("Rock recipe {:?} is not present in the catalogue.", rock))?;
    validate_mixture(&definition.mineral_fractions, "rockRecipe")?;
    let mixture = resolve_mineral_mixture(&definition.mineral_fractions)?;
    Ok((definition, mixture))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn element_catalog_has_unique_symbols_and_positive_atomic_weights() {
        let elements = element_catalog();
        let mut symbols = std::collections::BTreeSet::new();
        for element in elements {
            assert!(element.atomic_weight_g_mol.is_finite() && element.atomic_weight_g_mol > 0.0);
            assert!(symbols.insert(element.symbol));
        }
    }

    #[test]
    fn mineral_stoichiometry_closes_to_unit_mass_fraction() {
        for mineral in mineral_catalog() {
            assert!(mineral.molar_mass_g_mol.is_finite() && mineral.molar_mass_g_mol > 0.0);
            let sum: f64 = mineral.elemental_mass_fractions.values().sum();
            assert!((sum - 1.0).abs() < 1e-12, "{} elemental fractions do not close", mineral.name);
        }
    }

    #[test]
    fn rock_recipes_are_normalized_and_resolve_to_elements() {
        for rock in rock_catalog() {
            validate_mixture(&rock.mineral_fractions, &rock.name).unwrap();
            let resolved = resolve_mineral_mixture(&rock.mineral_fractions).unwrap();
            let sum: f64 = resolved.elemental_mass_fractions.iter().map(|x| x.mass_fraction).sum();
            assert!((sum - 1.0).abs() < 1e-10);
        }
    }

    #[test]
    fn invalid_mineral_mixture_is_rejected() {
        let invalid = vec![MineralFraction { mineral: Mineral::Forsterite, mass_fraction: 0.6 }];
        assert!(resolve_mineral_mixture(&invalid).is_err());
    }
}
