//! Surface material classes for regolith, sediments, volatile deposits and dust.
//!
//! Surface materials are not minerals or bedrock recipes. Their bulk properties
//! describe unconsolidated or deposited layers at game scale; detailed chemistry
//! is attached only where the current elemental catalogue can represent it.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum SurfaceMaterialKind {
    Regolith,
    UnconsolidatedSediment,
    MineralDust,
    VolcanicAsh,
    WaterIceDeposit,
    SnowOrFrost,
    EvaporiteDeposit,
    OrganicRichDeposit,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceMaterialDefinition {
    pub kind: SurfaceMaterialKind,
    pub name: String,
    /// Representative dry or solid bulk density in kg/m^3.
    pub reference_bulk_density_kg_m3: f64,
    /// Typical supported porosity interval for a game-scale surface layer.
    pub minimum_porosity: f64,
    pub maximum_porosity: f64,
    /// Characteristic grain or fragment size interval in metres.
    pub minimum_grain_size_m: f64,
    pub maximum_grain_size_m: f64,
    /// Approximate volatile mass fraction; not an atmospheric exchange result.
    pub reference_volatile_mass_fraction: f64,
    pub composition_basis: String,
    pub caveats: Vec<String>,
}

/// Catalogue of distinct surface deposits; values are representative, not universal.
pub fn surface_material_catalog() -> Vec<SurfaceMaterialDefinition> {
    use SurfaceMaterialKind::*;
    let make = |kind, name: &str, density, porosity_min, porosity_max, grain_min, grain_max, volatile, basis: &str, caveat: &str| {
        SurfaceMaterialDefinition {
            kind, name: name.into(), reference_bulk_density_kg_m3: density,
            minimum_porosity: porosity_min, maximum_porosity: porosity_max,
            minimum_grain_size_m: grain_min, maximum_grain_size_m: grain_max,
            reference_volatile_mass_fraction: volatile, composition_basis: basis.into(),
            caveats: vec![caveat.into()],
        }
    };
    vec![
        make(Regolith, "Mixed planetary regolith", 1450.0, 0.20, 0.65, 1.0e-6, 1.0, 0.02, "Local mineral and rock fragments", "Density and grain-size distribution vary strongly with gravity, gardening and parent lithology."),
        make(UnconsolidatedSediment, "Unconsolidated sediment", 1650.0, 0.25, 0.55, 1.0e-5, 2.0, 0.05, "Local mineral grains and clasts", "Sorting, cementation and pore fluids are not resolved."),
        make(MineralDust, "Fine mineral dust", 1100.0, 0.35, 0.75, 1.0e-7, 5.0e-4, 0.01, "Local mineral fragments", "A deposited layer's bulk density depends on packing and electrostatic cohesion."),
        make(VolcanicAsh, "Volcanic ash deposit", 900.0, 0.35, 0.75, 1.0e-6, 2.0e-2, 0.01, "Silicate glass and mineral fragments", "Composition depends on magma chemistry and eruption history."),
        make(WaterIceDeposit, "Water-ice deposit", 650.0, 0.10, 0.55, 1.0e-4, 1.0, 0.05, "H2O ice with optional dust admixture", "Density depends on temperature, sintering and dust fraction."),
        make(SnowOrFrost, "Porous snow or frost", 300.0, 0.35, 0.85, 1.0e-5, 1.0e-2, 0.20, "Condensed volatile species", "Species identity must be supplied by the body's volatile inventory; water is not assumed universally."),
        make(EvaporiteDeposit, "Evaporite deposit", 1750.0, 0.05, 0.40, 1.0e-5, 0.5, 0.08, "Salt and sulfate minerals", "Current catalogue includes gypsum but not the full range of planetary salts."),
        make(OrganicRichDeposit, "Organic-rich surface deposit", 800.0, 0.20, 0.70, 1.0e-7, 0.1, 0.25, "Organic solids and unresolved complex compounds", "Complex organics are represented as a bulk class; elemental stoichiometry is not yet resolved."),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_material_catalog_has_unique_kinds_and_physical_ranges() {
        let mut kinds = std::collections::BTreeSet::new();
        for material in surface_material_catalog() {
            assert!(kinds.insert(material.kind));
            assert!(material.reference_bulk_density_kg_m3.is_finite() && material.reference_bulk_density_kg_m3 > 0.0);
            assert!((0.0..=1.0).contains(&material.minimum_porosity));
            assert!((material.minimum_porosity..=1.0).contains(&material.maximum_porosity));
            assert!(material.minimum_grain_size_m.is_finite() && material.minimum_grain_size_m > 0.0);
            assert!(material.maximum_grain_size_m >= material.minimum_grain_size_m);
            assert!((0.0..=1.0).contains(&material.reference_volatile_mass_fraction));
        }
    }

    #[test]
    fn catalogue_keeps_organic_chemistry_explicitly_unresolved() {
        let organic = surface_material_catalog().into_iter()
            .find(|material| material.kind == SurfaceMaterialKind::OrganicRichDeposit).unwrap();
        assert!(organic.composition_basis.contains("unresolved"));
    }
}
