//! Oligarchic, annulus-resolved embryo growth by planetesimal accretion.
//!
//! This ports the TypeScript Stage 4A closure: gravitational focusing,
//! dynamically stirred eccentricities/inclinations, vertical scale height,
//! finite feeding zones, simultaneous competition for annular solids and
//! close-guiding-centre merger handling. All quantities use SI units.

use serde::Serialize;

const G: f64 = 6.67430e-11;
const DEFAULT_BULK_DENSITY_KG_M3: f64 = 3_000.0;
const DEFAULT_PLANETESIMAL_ECCENTRICITY: f64 = 0.01;
const DEFAULT_FEEDING_ZONE_HILL_RADII: f64 = 10.0;
const DEFAULT_FOCUSING_CAP: f64 = 1.0e4;
const DEFAULT_STIRRING_STRENGTH: f64 = 0.5;
const DEFAULT_MAXIMUM_TIME_STEP_SECONDS: f64 = 1.0e10;
const DEFAULT_MAXIMUM_SUBSTEPS: usize = 20_000;

#[derive(Clone, Debug)]
pub struct SolidAccretionEmbryoInput {
    pub id: String,
    pub orbital_radius_m: f64,
    pub mass_kg: f64,
}

#[derive(Clone, Debug)]
pub struct SolidAccretionInput {
    pub radial_edges_m: Vec<f64>,
    /// Finite planetesimal mass in each annulus; converted to surface density internally.
    pub planetesimal_mass_by_cell_kg: Vec<f64>,
    pub embryos: Vec<SolidAccretionEmbryoInput>,
    pub stellar_mass_kg: f64,
    pub duration_seconds: f64,
    /// Retained for input compatibility and diagnostics; physical capture now
    /// follows the TypeScript gravitational-focusing rate, not this timescale.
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
    pub eccentricity: f64,
    pub inclination_rad: f64,
    pub physical_radius_m: f64,
    pub feeding_zone_half_width_m: f64,
    pub feeding_zone_mass_kg: f64,
    pub isolation_mass_estimate_kg: f64,
    pub feeding_zone_depletion_fraction: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SolidAccretionSnapshot {
    pub initial_planetesimal_mass_kg: f64,
    pub remaining_planetesimal_mass_kg: f64,
    pub initial_embryo_mass_kg: f64,
    pub total_embryo_mass_kg: f64,
    pub accreted_solid_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub embryos: Vec<AccretedEmbryo>,
    pub remaining_mass_by_cell_kg: Vec<f64>,
    pub capture_fraction: f64,
    pub merger_count: usize,
    pub merged_embryo_ids: Vec<String>,
    pub substep_count: usize,
    pub caveats: Vec<String>,
}

#[derive(Clone, Debug)]
struct MutableEmbryo {
    id: String,
    orbital_radius_m: f64,
    mass_kg: f64,
    eccentricity: f64,
    inclination_rad: f64,
    accreted_mass_kg: f64,
}

fn annulus_area(inner: f64, outer: f64) -> f64 {
    std::f64::consts::PI * (outer * outer - inner * inner)
}

fn overlap_area(inner: f64, outer: f64, lower: f64, upper: f64) -> f64 {
    let lo = inner.max(lower);
    let hi = outer.min(upper);
    if hi > lo { annulus_area(lo, hi) } else { 0.0 }
}

fn body_radius(mass_kg: f64) -> f64 {
    (3.0 * mass_kg / (4.0 * std::f64::consts::PI * DEFAULT_BULK_DENSITY_KG_M3)).cbrt()
}

fn hill_radius(radius_m: f64, mass_kg: f64, stellar_mass_kg: f64) -> f64 {
    radius_m * (mass_kg / (3.0 * stellar_mass_kg)).cbrt()
}

/// Resolve the same close-guiding-centre merger proxy as TypeScript Stage 4B.
/// Mass and near-circular guiding-centre angular momentum are conserved to the
/// same mass-weighted semimajor-axis approximation used by the reference.
fn resolve_close_encounters(embryos: &mut Vec<MutableEmbryo>, stellar_mass_kg: f64)
    -> (usize, Vec<String>)
{
    let mut merger_count = 0;
    let mut merged_ids = Vec::new();
    loop {
        embryos.sort_by(|a, b| a.orbital_radius_m.total_cmp(&b.orbital_radius_m)
            .then_with(|| a.id.cmp(&b.id)));
        let mut pair = None;
        for i in 0..embryos.len().saturating_sub(1) {
            let left = &embryos[i];
            let right = &embryos[i + 1];
            let mutual_hill = 0.5 * (left.orbital_radius_m + right.orbital_radius_m)
                * ((left.mass_kg + right.mass_kg) / (3.0 * stellar_mass_kg)).cbrt();
            if right.orbital_radius_m - left.orbital_radius_m <= 2.0 * mutual_hill {
                pair = Some(i);
                break;
            }
        }
        let Some(i) = pair else { break };
        let left = embryos[i].clone();
        let right = embryos[i + 1].clone();
        let mass = left.mass_kg + right.mass_kg;
        let id = [left.id.clone(), right.id.clone()].join("+");
        merged_ids.push(left.id.clone());
        merged_ids.push(right.id.clone());
        let merged = MutableEmbryo {
            id,
            orbital_radius_m: (left.mass_kg * left.orbital_radius_m
                + right.mass_kg * right.orbital_radius_m) / mass,
            mass_kg: mass,
            eccentricity: (left.mass_kg * left.eccentricity
                + right.mass_kg * right.eccentricity) / mass,
            inclination_rad: (left.mass_kg * left.inclination_rad
                + right.mass_kg * right.inclination_rad) / mass,
            accreted_mass_kg: left.accreted_mass_kg + right.accreted_mass_kg,
        };
        embryos.splice(i..=i + 1, [merged]);
        merger_count += 1;
    }
    (merger_count, merged_ids)
}

/// Evolve planetesimal accretion using the same resolved oligarchic closure as
/// the TypeScript engine. Each timestep computes all embryo demands first,
/// then allocates each annulus' finite inventory simultaneously.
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
        if !edge.is_finite() || *edge <= 0.0
            || (i > 0 && *edge <= input.radial_edges_m[i - 1])
        {
            return Err("Solid accretion radial edges must be positive and strictly increasing.".into());
        }
    }

    let mut sigma = Vec::with_capacity(cell_count);
    for (i, mass) in input.planetesimal_mass_by_cell_kg.iter().enumerate() {
        if !mass.is_finite() || *mass < 0.0 {
            return Err(format!("Planetesimal mass in cell {i} must be finite and non-negative."));
        }
        let area = annulus_area(input.radial_edges_m[i], input.radial_edges_m[i + 1]);
        sigma.push(*mass / area);
    }
    let initial_sigma = sigma.clone();
    let initial_planetesimal_mass_kg: f64 = input.planetesimal_mass_by_cell_kg.iter().sum();
    if !initial_planetesimal_mass_kg.is_finite() {
        return Err("Total planetesimal inventory overflowed.".into());
    }

    let mut ids = std::collections::HashSet::new();
    let mut embryos = Vec::with_capacity(input.embryos.len());
    for embryo in &input.embryos {
        if embryo.id.trim().is_empty() || embryo.id.contains('+') || !ids.insert(embryo.id.clone())
            || !embryo.orbital_radius_m.is_finite() || embryo.orbital_radius_m <= 0.0
            || !embryo.mass_kg.is_finite() || embryo.mass_kg <= 0.0
        {
            return Err("Embryo IDs, orbital radii and masses must be valid, unique and positive.".into());
        }
        if embryo.orbital_radius_m < input.radial_edges_m[0]
            || embryo.orbital_radius_m > input.radial_edges_m[cell_count]
        {
            return Err(format!("Embryo {} must orbit within the modeled disk.", embryo.id));
        }
        embryos.push(MutableEmbryo {
            id: embryo.id.clone(),
            orbital_radius_m: embryo.orbital_radius_m,
            mass_kg: embryo.mass_kg,
            eccentricity: DEFAULT_PLANETESIMAL_ECCENTRICITY,
            inclination_rad: DEFAULT_PLANETESIMAL_ECCENTRICITY / 2.0,
            accreted_mass_kg: 0.0,
        });
    }
    let initial_embryo_mass_kg: f64 = embryos.iter().map(|body| body.mass_kg).sum();
    let substep_count = (input.duration_seconds / DEFAULT_MAXIMUM_TIME_STEP_SECONDS).ceil() as usize;
    let substep_count = substep_count.max(1);
    if substep_count > DEFAULT_MAXIMUM_SUBSTEPS {
        return Err(format!(
            "Requested duration requires {substep_count} accretion substeps, exceeding the TypeScript-compatible limit of {DEFAULT_MAXIMUM_SUBSTEPS}."
        ));
    }
    let dt = input.duration_seconds / substep_count as f64;
    let mut merger_count = 0;
    let mut merged_embryo_ids = Vec::new();

    for _ in 0..substep_count {
        let (mergers, merged) = resolve_close_encounters(&mut embryos, input.stellar_mass_kg);
        merger_count += mergers;
        merged_embryo_ids.extend(merged);

        let mut demands = vec![vec![0.0_f64; cell_count]; embryos.len()];
        for b in 0..embryos.len() {
            let body = &embryos[b];
            let hill = hill_radius(body.orbital_radius_m, body.mass_kg, input.stellar_mass_kg);
            let lower = (body.orbital_radius_m - input.feeding_zone_hill_radii * hill)
                .max(input.radial_edges_m[0]);
            let upper = (body.orbital_radius_m + input.feeding_zone_hill_radii * hill)
                .min(input.radial_edges_m[cell_count]);

            let mut stirring_squared = DEFAULT_PLANETESIMAL_ECCENTRICITY.powi(2);
            for (other_index, neighbour) in embryos.iter().enumerate() {
                if other_index == b { continue; }
                let separation = (neighbour.orbital_radius_m - body.orbital_radius_m)
                    .abs().max(hill);
                let mutual_hill_ratio = ((body.mass_kg + neighbour.mass_kg)
                    / (3.0 * input.stellar_mass_kg)).cbrt();
                stirring_squared += DEFAULT_STIRRING_STRENGTH.powi(2)
                    * mutual_hill_ratio.powi(2)
                    * (body.orbital_radius_m / separation).powi(2);
            }
            let eccentricity = body.eccentricity.max(stirring_squared.sqrt()).min(0.3);
            let inclination = body.inclination_rad.max(eccentricity / 2.0);
            let omega = (G * input.stellar_mass_kg / body.orbital_radius_m.powi(3)).sqrt();
            let keplerian = body.orbital_radius_m * omega;
            let hill_velocity = hill * omega;
            let relative_velocity = (eccentricity * keplerian).max(0.1 * hill_velocity);
            let radius = body_radius(body.mass_kg);
            let escape_velocity = (2.0 * G * body.mass_kg / radius).sqrt();
            let focusing = (1.0 + (escape_velocity / relative_velocity).powi(2))
                .min(DEFAULT_FOCUSING_CAP);
            let scale_height = (body.orbital_radius_m * inclination)
                .max(0.1 * hill).max(radius);
            let volume_density_factor = 1.0
                / ((2.0 * std::f64::consts::PI).sqrt() * scale_height);

            for i in 0..cell_count {
                if sigma[i] <= 0.0 { continue; }
                let fraction = overlap_area(
                    input.radial_edges_m[i], input.radial_edges_m[i + 1], lower, upper,
                ) / annulus_area(input.radial_edges_m[i], input.radial_edges_m[i + 1]);
                if fraction <= 0.0 { continue; }
                let mass_rate = sigma[i] * volume_density_factor * relative_velocity
                    * std::f64::consts::PI * radius.powi(2) * focusing;
                let demand = mass_rate * dt * fraction;
                if !demand.is_finite() {
                    return Err("Solid-accretion demand overflowed; reduce timestep or review physical inputs.".into());
                }
                demands[b][i] = demand;
            }
        }

        let mut gained = vec![0.0_f64; embryos.len()];
        for i in 0..cell_count {
            let area = annulus_area(input.radial_edges_m[i], input.radial_edges_m[i + 1]);
            let available = sigma[i] * area;
            let requested: f64 = demands.iter().map(|body| body[i]).sum();
            if available <= 0.0 || requested <= 0.0 { continue; }
            let scale = (available / requested).min(1.0);
            let removed = (requested * scale).min(available);
            sigma[i] = ((available - removed) / area).max(0.0);
            for b in 0..embryos.len() {
                gained[b] += demands[b][i] * scale;
            }
        }
        for (body, gain) in embryos.iter_mut().zip(gained) {
            body.mass_kg += gain;
            body.accreted_mass_kg += gain;
            if !body.mass_kg.is_finite() || !body.accreted_mass_kg.is_finite() {
                return Err("Embryo mass overflowed during solid accretion.".into());
            }
        }
    }

    let remaining_planetesimal_mass_kg: f64 = sigma.iter().enumerate()
        .map(|(i, value)| value * annulus_area(input.radial_edges_m[i], input.radial_edges_m[i + 1]))
        .sum();
    let total_embryo_mass_kg: f64 = embryos.iter().map(|body| body.mass_kg).sum();
    let accreted_solid_mass_kg: f64 = embryos.iter().map(|body| body.accreted_mass_kg).sum();
    let mass_conservation_error_kg = remaining_planetesimal_mass_kg + total_embryo_mass_kg
        - (initial_planetesimal_mass_kg + initial_embryo_mass_kg);
    if !mass_conservation_error_kg.is_finite()
        || mass_conservation_error_kg.abs()
            > (initial_planetesimal_mass_kg + initial_embryo_mass_kg).max(1.0) * 1.0e-10
    {
        return Err(format!("Solid accretion mass accounting residual is too large: {mass_conservation_error_kg} kg."));
    }

    let mut formed = Vec::with_capacity(embryos.len());
    for body in embryos {
        let hill = hill_radius(body.orbital_radius_m, body.mass_kg, input.stellar_mass_kg);
        let lower = (body.orbital_radius_m - input.feeding_zone_hill_radii * hill)
            .max(input.radial_edges_m[0]);
        let upper = (body.orbital_radius_m + input.feeding_zone_hill_radii * hill)
            .min(input.radial_edges_m[cell_count]);
        let mut initial_zone = 0.0;
        let mut remaining_zone = 0.0;
        for i in 0..cell_count {
            let area = annulus_area(input.radial_edges_m[i], input.radial_edges_m[i + 1]);
            let fraction = overlap_area(input.radial_edges_m[i], input.radial_edges_m[i + 1], lower, upper) / area;
            initial_zone += initial_sigma[i] * area * fraction;
            remaining_zone += sigma[i] * area * fraction;
        }
        let depletion = if initial_zone > 0.0 {
            (1.0 - remaining_zone / initial_zone).clamp(0.0, 1.0)
        } else { 0.0 };
        formed.push(AccretedEmbryo {
            id: body.id,
            orbital_radius_m: body.orbital_radius_m,
            initial_mass_kg: body.mass_kg - body.accreted_mass_kg,
            accreted_mass_kg: body.accreted_mass_kg,
            final_mass_kg: body.mass_kg,
            eccentricity: body.eccentricity,
            inclination_rad: body.inclination_rad,
            physical_radius_m: body_radius(body.mass_kg),
            feeding_zone_half_width_m: input.feeding_zone_hill_radii * hill,
            feeding_zone_mass_kg: remaining_zone,
            isolation_mass_estimate_kg: body.mass_kg + remaining_zone,
            feeding_zone_depletion_fraction: depletion,
        });
    }

    Ok(SolidAccretionSnapshot {
        initial_planetesimal_mass_kg,
        remaining_planetesimal_mass_kg,
        initial_embryo_mass_kg,
        total_embryo_mass_kg,
        accreted_solid_mass_kg,
        mass_conservation_error_kg,
        embryos: formed,
        remaining_mass_by_cell_kg: sigma.iter().enumerate()
            .map(|(i, value)| value * annulus_area(input.radial_edges_m[i], input.radial_edges_m[i + 1]))
            .collect(),
        capture_fraction: if initial_planetesimal_mass_kg > 0.0 {
            accreted_solid_mass_kg / initial_planetesimal_mass_kg
        } else { 0.0 },
        merger_count,
        merged_embryo_ids,
        substep_count,
        caveats: vec![
            "Accretion now uses the TypeScript oligarchic gravitational-focusing rate, dynamically stirred eccentricity/inclination, and a vertically resolved scale-height closure.".into(),
            "Each timestep computes simultaneous embryo demands and caps their combined removal by each annulus' finite planetesimal inventory.".into(),
            "Close guiding-centre pairs within two mutual Hill radii are merged using the TypeScript mass-weighted orbital approximation; this is not a resolved encounter integration.".into(),
            "Planetesimal size distribution, gas drag, collisional fragmentation and a full velocity-dispersion kinetic equation remain unresolved in this stage.".into(),
        ],
    })
}

pub fn default_capture_timescale_seconds() -> f64 {
    DEFAULT_MAXIMUM_TIME_STEP_SECONDS
}

pub fn default_feeding_zone_hill_radii() -> f64 {
    DEFAULT_FEEDING_ZONE_HILL_RADII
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
            duration_seconds: 1.0e12,
            capture_timescale_seconds: default_capture_timescale_seconds(),
            feeding_zone_hill_radii: default_feeding_zone_hill_radii(),
        }
    }

    #[test]
    fn accretion_is_limited_to_overlapping_feeding_zones() {
        let mut value = input();
        value.radial_edges_m = vec![0.1e11, 0.2e11, 0.3e11, 0.4e11, 0.5e11];
        value.planetesimal_mass_by_cell_kg = vec![0.0, 0.0, 0.0, 4.0e22];
        value.embryos[0].orbital_radius_m = 0.2e11;
        let result = accrete_solids(&value).unwrap();
        assert_eq!(result.accreted_solid_mass_kg, 0.0);
        assert_eq!(result.remaining_planetesimal_mass_kg, result.initial_planetesimal_mass_kg);
    }

    #[test]
    fn solid_mass_is_conserved_and_embryos_grow() {
        let result = accrete_solids(&input()).unwrap();
        assert!(result.accreted_solid_mass_kg > 0.0);
        assert!(result.embryos[0].final_mass_kg > result.embryos[0].initial_mass_kg);
        assert!(result.mass_conservation_error_kg.abs()
            < result.initial_planetesimal_mass_kg * 1e-10);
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
            < result.initial_planetesimal_mass_kg * 1e-10);
    }

    #[test]
    fn close_embryos_merge_without_losing_mass() {
        let mut value = input();
        value.embryos.push(SolidAccretionEmbryoInput {
            id: "embryo-b".into(),
            orbital_radius_m: 1.0001e11,
            mass_kg: 2.0e23,
        });
        let result = accrete_solids(&value).unwrap();
        assert_eq!(result.merger_count, 1);
        assert_eq!(result.embryos.len(), 1);
        assert!(result.embryos[0].id.contains("embryo-a"));
        assert!(result.embryos[0].id.contains("embryo-b"));
        assert!((result.initial_embryo_mass_kg - 3.0e23).abs() < 1.0e8);
    }

    #[test]
    fn empty_planetesimal_reservoir_preserves_embryos() {
        let mut value = input();
        value.planetesimal_mass_by_cell_kg.fill(0.0);
        let result = accrete_solids(&value).unwrap();
        assert_eq!(result.accreted_solid_mass_kg, 0.0);
        assert_eq!(result.embryos[0].final_mass_kg, value.embryos[0].mass_kg);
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

    #[test]
    fn excessive_duration_is_rejected_instead_of_silently_coarsened() {
        let mut value = input();
        value.duration_seconds = DEFAULT_MAXIMUM_TIME_STEP_SECONDS
            * (DEFAULT_MAXIMUM_SUBSTEPS as f64 + 1.0);
        assert!(accrete_solids(&value).is_err());
    }
}
