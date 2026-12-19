//! Conservative, feeding-zone-limited solid accretion onto embryo seeds.
//!
//! This is a calibrated closure, not a resolved planetesimal velocity or
//! gravitational N-body calculation. It transfers only the supplied local
//! planetesimal inventory and records the remainder by annulus.

use serde::Serialize;

#[derive(Clone, Debug)]
pub struct SolidAccretionEmbryoInput {
    pub id: String,
    pub orbital_radius_m: f64,
    pub mass_kg: f64,
}

#[derive(Clone, Debug)]
pub struct SolidAccretionInput {
    pub radial_edges_m: Vec<f64>,
    pub planetesimal_mass_by_cell_kg: Vec<f64>,
    pub embryos: Vec<SolidAccretionEmbryoInput>,
    pub stellar_mass_kg: f64,
    pub duration_seconds: f64,
    pub capture_timescale_seconds: f64,
    pub feeding_zone_hill_radii: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccretedEmbryo {
    pub id: String,
    pub orbital_radius_m: f64,
    pub initial_mass_kg: f64,
    pub accreted_mass_kg: f64,
    pub final_mass_kg: f64,
    pub feeding_zone_half_width_m: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SolidAccretionSnapshot {
    pub initial_planetesimal_mass_kg: f64,
    pub accreted_solid_mass_kg: f64,
    pub remaining_planetesimal_mass_kg: f64,
    pub embryos: Vec<AccretedEmbryo>,
    pub remaining_mass_by_cell_kg: Vec<f64>,
    pub capture_fraction: f64,
    pub caveats: Vec<String>,
}

/// Transfer a bounded fraction of each annulus' inventory to embryos whose
/// Hill-scaled feeding zones overlap it. Overlapping zones share mass in
/// proportion to their radial overlap, so no cell can be depleted twice.
pub fn accrete_solids(input: &SolidAccretionInput) -> Result<SolidAccretionSnapshot, String> {
    let cell_count = input.planetesimal_mass_by_cell_kg.len();
    if cell_count == 0 || input.radial_edges_m.len() != cell_count + 1 {
        return Err("Solid accretion requires n planetesimal cells and n+1 radial edges.".into());
    }
    if input.embryos.len() > 128 {
        return Err("Solid accretion supports at most 128 embryos.".into());
    }
    for (name, value) in [
        ("stellar mass", input.stellar_mass_kg),
        ("accretion duration", input.duration_seconds),
        ("capture timescale", input.capture_timescale_seconds),
        ("feeding-zone Hill-radius factor", input.feeding_zone_hill_radii),
    ] {
        if !value.is_finite() || value <= 0.0 {
            return Err(format!("{name} must be finite and positive."));
        }
    }
    for (i, edge) in input.radial_edges_m.iter().enumerate() {
        if !edge.is_finite() || *edge <= 0.0 || (i > 0 && *edge <= input.radial_edges_m[i - 1]) {
            return Err("Solid accretion radial edges must be positive and strictly increasing.".into());
        }
    }
    let mut remaining = input.planetesimal_mass_by_cell_kg.clone();
    for (i, mass) in remaining.iter().enumerate() {
        if !mass.is_finite() || *mass < 0.0 {
            return Err(format!("Planetesimal mass in cell {i} must be finite and non-negative."));
        }
    }
    let initial_inventory: f64 = remaining.iter().sum();
    if !initial_inventory.is_finite() {
        return Err("Total planetesimal inventory overflowed.".into());
    }

    let mut embryos = Vec::with_capacity(input.embryos.len());
    for embryo in &input.embryos {
        if embryo.id.trim().is_empty()
            || !embryo.orbital_radius_m.is_finite()
            || embryo.orbital_radius_m <= 0.0
            || !embryo.mass_kg.is_finite()
            || embryo.mass_kg <= 0.0
        {
            return Err("Embryo IDs, orbital radii and masses must be valid and positive.".into());
        }
        let hill_radius = embryo.orbital_radius_m
            * (embryo.mass_kg / (3.0 * input.stellar_mass_kg)).cbrt();
        embryos.push(AccretedEmbryo {
            id: embryo.id.clone(),
            orbital_radius_m: embryo.orbital_radius_m,
            initial_mass_kg: embryo.mass_kg,
            accreted_mass_kg: 0.0,
            final_mass_kg: embryo.mass_kg,
            feeding_zone_half_width_m: input.feeding_zone_hill_radii * hill_radius,
        });
    }

    let capture_fraction = 1.0 - (-input.duration_seconds / input.capture_timescale_seconds).exp();
    for cell_index in 0..cell_count {
        let cell_inner = input.radial_edges_m[cell_index];
        let cell_outer = input.radial_edges_m[cell_index + 1];
        let cell_width = cell_outer - cell_inner;
        let mut overlaps = vec![0.0; embryos.len()];
        let mut total_overlap = 0.0;
        for (index, embryo) in embryos.iter().enumerate() {
            let zone_inner = embryo.orbital_radius_m - embryo.feeding_zone_half_width_m;
            let zone_outer = embryo.orbital_radius_m + embryo.feeding_zone_half_width_m;
            let overlap = (cell_outer.min(zone_outer) - cell_inner.max(zone_inner)).max(0.0);
            overlaps[index] = overlap;
            total_overlap += overlap;
        }
        if total_overlap <= 0.0 || remaining[cell_index] <= 0.0 {
            continue;
        }
        let covered_fraction = (total_overlap / cell_width).min(1.0);
        let requested_total = remaining[cell_index] * capture_fraction * covered_fraction;
        for (index, overlap) in overlaps.iter().enumerate() {
            if *overlap <= 0.0 {
                continue;
            }
            let share = requested_total * (*overlap / total_overlap);
            embryos[index].accreted_mass_kg += share;
            embryos[index].final_mass_kg += share;
        }
        remaining[cell_index] -= requested_total;
        if remaining[cell_index] < 0.0 && remaining[cell_index] > -initial_inventory * 1e-14 {
            remaining[cell_index] = 0.0;
        }
    }

    let accreted_mass: f64 = embryos.iter().map(|embryo| embryo.accreted_mass_kg).sum();
    let remaining_mass: f64 = remaining.iter().sum();
    let residual = initial_inventory - accreted_mass - remaining_mass;
    if residual.abs() > initial_inventory.max(1.0) * 1e-10 {
        return Err(format!("Solid accretion mass accounting residual is too large: {residual} kg."));
    }
    Ok(SolidAccretionSnapshot {
        initial_planetesimal_mass_kg: initial_inventory,
        accreted_solid_mass_kg: accreted_mass,
        remaining_planetesimal_mass_kg: remaining_mass,
        embryos,
        remaining_mass_by_cell_kg: remaining,
        capture_fraction,
        caveats: vec![
            "Accretion uses an exponential capture-timescale closure; the timescale is a model parameter, not derived from a resolved planetesimal velocity distribution.".into(),
            "Feeding zones are fixed from seed masses for this stage; orbital migration, embryo-embryo scattering and N-body evolution are not included.".into(),
            "Overlapping feeding zones share each annulus inventory by radial overlap; vertical structure, gravitational focusing and size-dependent collision probabilities are not resolved.".into(),
        ],
    })
}

pub fn default_capture_timescale_seconds() -> f64 {
    1.0e6 * 365.25 * 24.0 * 60.0 * 60.0
}

pub fn default_feeding_zone_hill_radii() -> f64 {
    5.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> SolidAccretionInput {
        SolidAccretionInput {
            radial_edges_m: vec![0.8e11, 0.9e11, 1.0e11, 1.1e11, 1.2e11],
            planetesimal_mass_by_cell_kg: vec![1.0e22, 2.0e22, 3.0e22, 4.0e22],
            embryos: vec![SolidAccretionEmbryoInput {
                id: "embryo-a".into(),
                orbital_radius_m: 1.0e11,
                mass_kg: 1.0e23,
            }],
            stellar_mass_kg: 1.98847e30,
            duration_seconds: default_capture_timescale_seconds(),
            capture_timescale_seconds: default_capture_timescale_seconds(),
            feeding_zone_hill_radii: default_feeding_zone_hill_radii(),
        }
    }

    #[test]
    fn accretion_is_limited_to_overlapping_feeding_zones() {
        let mut value = input();
        value.radial_edges_m = vec![0.1e11, 0.2e11, 0.3e11, 0.4e11, 0.5e11];
        let result = accrete_solids(&value).unwrap();
        assert_eq!(result.accreted_solid_mass_kg, 0.0);
        assert_eq!(result.remaining_planetesimal_mass_kg, result.initial_planetesimal_mass_kg);
    }

    #[test]
    fn solid_mass_is_conserved_and_embryos_grow() {
        let result = accrete_solids(&input()).unwrap();
        assert!(result.accreted_solid_mass_kg > 0.0);
        assert!(result.embryos[0].final_mass_kg > result.embryos[0].initial_mass_kg);
        let residual = result.initial_planetesimal_mass_kg
            - result.accreted_solid_mass_kg
            - result.remaining_planetesimal_mass_kg;
        assert!(residual.abs() < result.initial_planetesimal_mass_kg * 1e-12);
    }

    #[test]
    fn overlapping_embryos_never_double_count_cell_mass() {
        let mut value = input();
        value.embryos.push(SolidAccretionEmbryoInput {
            id: "embryo-b".into(),
            orbital_radius_m: 1.01e11,
            mass_kg: 1.0e23,
        });
        let result = accrete_solids(&value).unwrap();
        assert!(result.remaining_mass_by_cell_kg.iter().all(|mass| *mass >= 0.0));
        let accounted = result.accreted_solid_mass_kg + result.remaining_planetesimal_mass_kg;
        assert!((accounted - result.initial_planetesimal_mass_kg).abs()
            < result.initial_planetesimal_mass_kg * 1e-12);
    }

    #[test]
    fn empty_embryo_population_leaves_planetesimals_untouched() {
        let mut value = input();
        value.embryos.clear();
        let result = accrete_solids(&value).unwrap();
        assert_eq!(result.accreted_solid_mass_kg, 0.0);
        assert_eq!(result.remaining_planetesimal_mass_kg, result.initial_planetesimal_mass_kg);
    }

    #[test]
    fn invalid_inventory_and_embryo_inputs_are_rejected() {
        let mut value = input();
        value.planetesimal_mass_by_cell_kg[0] = f64::NAN;
        assert!(accrete_solids(&value).is_err());
        let mut value = input();
        value.embryos[0].mass_kg = 0.0;
        assert!(accrete_solids(&value).is_err());
    }
}
