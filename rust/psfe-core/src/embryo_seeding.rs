//! Deterministic embryo seed placement from the planetesimal mass inventory.
//!
//! This is an initial-condition generator, not a solid-accretion or N-body
//! solver. Each selected annulus can contribute at most one seed; unused
//! planetesimal mass remains in its source annulus.

use serde::Serialize;

const EARTH_MASS_KG: f64 = 5.9722e24;

#[derive(Clone, Debug)]
pub struct EmbryoSeedingInput {
    pub radial_edges_m: Vec<f64>,
    pub planetesimal_mass_by_cell_kg: Vec<f64>,
    pub maximum_embryos: usize,
    pub minimum_seed_mass_kg: f64,
    pub target_seed_mass_kg: f64,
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
    if input.maximum_embryos == 0 || input.maximum_embryos > 128 {
        return Err("maximumEmbryos must be in [1, 128].".into());
    }
    if !input.minimum_seed_mass_kg.is_finite()
        || input.minimum_seed_mass_kg <= 0.0
        || !input.target_seed_mass_kg.is_finite()
        || input.target_seed_mass_kg < input.minimum_seed_mass_kg
    {
        return Err("Embryo seed masses must be finite, positive, and target >= minimum.".into());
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

    let mut candidates: Vec<usize> = (0..n)
        .filter(|i| remaining[*i] >= input.minimum_seed_mass_kg)
        .collect();
    let candidate_count = candidates.len();
    candidates.sort_by(|a, b| {
        remaining[*b]
            .total_cmp(&remaining[*a])
            .then_with(|| a.cmp(b))
    });

    let mut embryos = Vec::new();
    for cell_index in candidates.into_iter().take(input.maximum_embryos) {
        let seed_mass = remaining[cell_index].min(input.target_seed_mass_kg);
        if seed_mass < input.minimum_seed_mass_kg {
            continue;
        }
        let inner = input.radial_edges_m[cell_index];
        let outer = input.radial_edges_m[cell_index + 1];
        let orbital_radius = (inner * outer).sqrt();
        remaining[cell_index] -= seed_mass;
        embryos.push(EmbryoSeed {
            id: format!("embryo-seed-{}", embryos.len()),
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
            "At most one seed is placed per radial annulus; embryos are not yet dynamically spaced or integrated.".into(),
            "Seed mass uses a fixed 0.01 Earth-mass target and 0.001 Earth-mass minimum, not a derived oligarchic-growth solution.".into(),
            "The stage only partitions the planetesimal inventory; solid accretion, gas accretion, migration and N-body evolution are not modeled here.".into(),
        ],
    })
}

pub fn default_minimum_seed_mass_kg() -> f64 {
    1.0e-3 * EARTH_MASS_KG
}

pub fn default_target_seed_mass_kg() -> f64 {
    1.0e-2 * EARTH_MASS_KG
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> EmbryoSeedingInput {
        EmbryoSeedingInput {
            radial_edges_m: vec![1.0e10, 2.0e10, 4.0e10, 8.0e10],
            planetesimal_mass_by_cell_kg: vec![0.02, 0.004, 0.0001]
                .into_iter()
                .map(|earth| earth * EARTH_MASS_KG)
                .collect(),
            maximum_embryos: 2,
            minimum_seed_mass_kg: default_minimum_seed_mass_kg(),
            target_seed_mass_kg: default_target_seed_mass_kg(),
        }
    }

    #[test]
    fn seeds_are_bounded_by_local_planetesimal_inventory() {
        let result = seed_embryos(&input()).unwrap();
        assert_eq!(result.embryos.len(), 2);
        assert_eq!(result.embryos[0].source_cell_index, 0);
        assert!(result.embryos.iter().all(|seed| seed.mass_kg <= 0.01 * EARTH_MASS_KG));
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
    fn embryo_count_limit_is_respected() {
        let mut value = input();
        value.maximum_embryos = 1;
        let result = seed_embryos(&value).unwrap();
        assert_eq!(result.embryos.len(), 1);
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
