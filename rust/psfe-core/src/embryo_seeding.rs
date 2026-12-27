//! Deterministic embryo seed placement from the planetesimal mass inventory.
//!
//! This mirrors the TypeScript streaming-unstable-cell selection contract:
//! candidates are ranked by local surface density, capped by their annular
//! reservoir, and filtered by mutual-Hill spacing. Unused mass is conserved.

use serde::Serialize;

const EARTH_MASS_KG: f64 = 5.9722e24;

#[derive(Clone, Debug)]
pub struct EmbryoSeedingInput {
    pub radial_edges_m: Vec<f64>,
    pub planetesimal_mass_by_cell_kg: Vec<f64>,
    /// Legacy compatibility field; ignored because the number of seeds is physics-driven.
    pub maximum_embryos: usize,
    pub minimum_seed_mass_kg: f64,
    pub target_seed_mass_kg: f64,
    pub maximum_cell_mass_fraction: f64,
    pub minimum_spacing_mutual_hill_radii: f64,
    pub stellar_mass_kg: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbryoSeed {
    pub id: String,
    pub source_cell_index: usize,
    pub orbital_radius_m: f64,
    pub mass_kg: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EmbryoSeedingSnapshot {
    pub initial_planetesimal_mass_kg: f64,
    pub seeded_embryo_mass_kg: f64,
    pub remaining_planetesimal_mass_kg: f64,
    pub candidate_cell_count: usize,
    pub embryos: Vec<EmbryoSeed>,
    pub remaining_mass_by_cell_kg: Vec<f64>,
    pub caveats: Vec<String>,
}

/// Select the most massive eligible annuli, with stable radial tie-breaking.
pub fn seed_embryos(input: &EmbryoSeedingInput) -> Result<EmbryoSeedingSnapshot, String> {
    let n = input.planetesimal_mass_by_cell_kg.len();
    if n == 0 || input.radial_edges_m.len() != n + 1 {
        return Err("Embryo seeding requires n planetesimal cells and n+1 radial edges.".into());
    }
    if !input.minimum_seed_mass_kg.is_finite()
        || input.minimum_seed_mass_kg <= 0.0
        || !input.target_seed_mass_kg.is_finite()
        || input.target_seed_mass_kg < input.minimum_seed_mass_kg
        || !input.maximum_cell_mass_fraction.is_finite()
        || input.maximum_cell_mass_fraction <= 0.0
        || input.maximum_cell_mass_fraction > 0.5
        || !input.minimum_spacing_mutual_hill_radii.is_finite()
        || input.minimum_spacing_mutual_hill_radii < 2.0
        || input.minimum_spacing_mutual_hill_radii > 32.0
        || !input.stellar_mass_kg.is_finite()
        || input.stellar_mass_kg <= 0.0
    {
        return Err("Embryo seed, cell-fraction, Hill-spacing or stellar-mass settings are invalid.".into());
    }
    for (i, edge) in input.radial_edges_m.iter().enumerate() {
        if !edge.is_finite() || *edge <= 0.0 || (i > 0 && *edge <= input.radial_edges_m[i - 1]) {
            return Err("Embryo seeding radial edges must be positive and strictly increasing.".into());
        }
    }

    let mut remaining = input.planetesimal_mass_by_cell_kg.clone();
    for (i, mass) in remaining.iter().enumerate() {
        if !mass.is_finite() || *mass < 0.0 {
            return Err(format!("Planetesimal mass in cell {i} must be finite and non-negative."));
        }
    }
    let initial_mass: f64 = remaining.iter().sum();
    if !initial_mass.is_finite() {
        return Err("Total planetesimal mass overflowed.".into());
    }

    // Rank all streaming-unstable annuli by surface density, not raw cell mass.
    // This follows the TypeScript all-unstable-cells mode and avoids a bias
    // toward the geometrically larger outer annuli.
    let mut candidates: Vec<(usize, f64, f64)> = (0..n).filter_map(|i| {
        let inner = input.radial_edges_m[i];
        let outer = input.radial_edges_m[i + 1];
        let area = std::f64::consts::PI * (outer * outer - inner * inner);
        let surface_density = remaining[i] / area;
        let seed_mass = input.target_seed_mass_kg
            .min(remaining[i] * input.maximum_cell_mass_fraction);
        (surface_density > 0.0 && seed_mass >= input.minimum_seed_mass_kg)
            .then_some((i, surface_density, seed_mass))
    }).collect();
    let candidate_count = candidates.len();
    candidates.sort_by(|a, b| b.1.total_cmp(&a.1).then_with(|| a.0.cmp(&b.0)));

    let mut embryos: Vec<EmbryoSeed> = Vec::new();
    for (cell_index, _, seed_mass) in candidates {
        let inner = input.radial_edges_m[cell_index];
        let outer = input.radial_edges_m[cell_index + 1];
        let orbital_radius = (inner * outer).sqrt();
        let isolated = embryos.iter().all(|existing| {
            let mutual_hill = 0.5 * (existing.orbital_radius_m + orbital_radius)
                * ((existing.mass_kg + seed_mass)
                    / (3.0 * input.stellar_mass_kg)).cbrt();
            (existing.orbital_radius_m - orbital_radius).abs()
                >= input.minimum_spacing_mutual_hill_radii * mutual_hill
        });
        if !isolated { continue; }
        remaining[cell_index] -= seed_mass;
        embryos.push(EmbryoSeed {
            id: format!("embryo-{:03}", cell_index + 1),
            source_cell_index: cell_index,
            orbital_radius_m: orbital_radius,
            mass_kg: seed_mass,
        });
    }

    let seeded_mass: f64 = embryos.iter().map(|embryo| embryo.mass_kg).sum();
    let remaining_mass: f64 = remaining.iter().sum();
    Ok(EmbryoSeedingSnapshot {
        initial_planetesimal_mass_kg: initial_mass,
        seeded_embryo_mass_kg: seeded_mass,
        remaining_planetesimal_mass_kg: remaining_mass,
        candidate_cell_count: candidate_count,
        embryos,
        remaining_mass_by_cell_kg: remaining,
        caveats: vec![
            "Seeds are extracted from all positive planetesimal annuli, ranked by surface density and filtered by the configured mutual-Hill separation.".into(),
            "Seed masses are bounded by the target mass and a fixed fraction of each local annulus; this is not a resolved oligarchic-growth calculation.".into(),
            "The stage only partitions the planetesimal inventory; solid accretion, gas accretion, migration and N-body evolution are not modeled here.".into(),
        ],
    })
}

pub fn default_minimum_seed_mass_kg() -> f64 {
    5.0e23
}

pub fn default_target_seed_mass_kg() -> f64 {
    1.0e25
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> EmbryoSeedingInput {
        EmbryoSeedingInput {
            radial_edges_m: vec![1.0e10, 2.0e10, 4.0e10, 8.0e10],
            planetesimal_mass_by_cell_kg: vec![2.0, 0.8, 0.0001]
                .into_iter()
                .map(|earth| earth * EARTH_MASS_KG)
                .collect(),
            maximum_embryos: 2,
            minimum_seed_mass_kg: default_minimum_seed_mass_kg(),
            target_seed_mass_kg: default_target_seed_mass_kg(),
            maximum_cell_mass_fraction: 0.2,
            minimum_spacing_mutual_hill_radii: 8.0,
            stellar_mass_kg: 1.98847e30,
        }
    }

    #[test]
    fn seeds_are_bounded_by_local_planetesimal_inventory() {
        let result = seed_embryos(&input()).unwrap();
        assert_eq!(result.embryos.len(), 2);
        assert_eq!(result.embryos[0].source_cell_index, 0);
        assert_eq!(result.embryos[0].id, "embryo-001");
        assert!(result.embryos.iter().all(|seed| seed.mass_kg <= 1.0e25));
        assert!(result.remaining_mass_by_cell_kg.iter().all(|mass| *mass >= 0.0));
    }

    #[test]
    fn seeding_conserves_solid_mass() {
        let result = seed_embryos(&input()).unwrap();
        let reconstructed = result.seeded_embryo_mass_kg + result.remaining_planetesimal_mass_kg;
        assert!((reconstructed - result.initial_planetesimal_mass_kg).abs()
            <= result.initial_planetesimal_mass_kg * 1e-12);
    }

    #[test]
    fn legacy_embryo_count_field_does_not_limit_physical_seeds() {
        let mut value = input();
        value.maximum_embryos = 1;
        let result = seed_embryos(&value).unwrap();
        assert_eq!(result.embryos.len(), 2);
        value.maximum_embryos = 129;
        assert_eq!(seed_embryos(&value).unwrap().embryos.len(), 2);
    }

    #[test]
    fn invalid_mesh_and_negative_inventory_are_rejected() {
        let mut value = input();
        value.radial_edges_m.pop();
        assert!(seed_embryos(&value).is_err());
        let mut value = input();
        value.planetesimal_mass_by_cell_kg[0] = -1.0;
        assert!(seed_embryos(&value).is_err());
    }
}
