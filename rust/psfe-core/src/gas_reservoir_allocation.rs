//! Conservative allocation of finite nebular gas among overlapping embryo feeding zones.
//! Mirrors the TypeScript Stage 10C contract. All quantities use SI units.
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GasReservoirBody {
    pub id: String,
    pub mass_kg: f64,
    pub semi_major_axis_m: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GasReservoirAllocationInput {
    pub stellar_mass_kg: f64,
    pub radial_edges_m: Vec<f64>,
    pub gas_surface_density_kg_m2: Vec<f64>,
    pub bodies: Vec<GasReservoirBody>,
    pub feeding_zone_hill_radii: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GasReservoirBodyAllocation {
    pub body_id: String,
    pub available_gas_mass_kg: f64,
    pub feeding_zone_inner_radius_m: f64,
    pub feeding_zone_outer_radius_m: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GasReservoirAllocationSnapshot {
    pub initial_gas_mass_kg: f64,
    pub allocated_gas_mass_kg: f64,
    pub unallocated_gas_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub allocations: Vec<GasReservoirBodyAllocation>,
}
#[derive(Debug, Clone)]
struct Zone { body_id: String, inner: f64, outer: f64 }

fn positive(v: f64, name: &str) -> Result<(), String> {
    if !v.is_finite() || v <= 0.0 { return Err(format!("{name} must be finite and positive.")); }
    Ok(())
}
fn annular_area(inner: f64, outer: f64) -> f64 { std::f64::consts::PI * (outer * outer - inner * inner) }
fn overlap_area(inner: f64, outer: f64, zone_inner: f64, zone_outer: f64) -> f64 {
    let lo = inner.max(zone_inner); let hi = outer.min(zone_outer);
    if hi > lo { annular_area(lo, hi) } else { 0.0 }
}

/// Split each finite annulus among all intersecting feeding zones by overlap area.
/// Overlapping zones share material; they never duplicate the same gas reservoir.
pub fn allocate_nebular_gas(input: &GasReservoirAllocationInput) -> Result<GasReservoirAllocationSnapshot, String> {
    positive(input.stellar_mass_kg, "stellarMassKg")?;
    let hill_factor = input.feeding_zone_hill_radii.unwrap_or(10.0);
    positive(hill_factor, "feedingZoneHillRadii")?;
    if input.radial_edges_m.len() < 2 || input.gas_surface_density_kg_m2.len() != input.radial_edges_m.len() - 1 {
        return Err("Gas annulus arrays must have matching radial dimensions.".into());
    }
    for (i, &edge) in input.radial_edges_m.iter().enumerate() {
        positive(edge, &format!("radialEdgesM[{i}]"))?;
        if i > 0 && edge <= input.radial_edges_m[i-1] { return Err("radialEdgesM must be strictly increasing.".into()); }
    }
    for (i, &sigma) in input.gas_surface_density_kg_m2.iter().enumerate() {
        if !sigma.is_finite() || sigma < 0.0 { return Err(format!("gasSurfaceDensityKgM2[{i}] must be finite and non-negative.")); }
    }
    let mut ids = HashSet::new();
    let mut zones = Vec::with_capacity(input.bodies.len());
    for (i, body) in input.bodies.iter().enumerate() {
        if body.id.trim().is_empty() || !ids.insert(body.id.as_str()) {
            return Err("Gas allocation body IDs must be non-empty and unique.".into());
        }
        positive(body.mass_kg, &format!("bodies[{i}].massKg"))?;
        positive(body.semi_major_axis_m, &format!("bodies[{i}].semiMajorAxisM"))?;
        let hill = body.semi_major_axis_m * (body.mass_kg / (3.0 * input.stellar_mass_kg)).cbrt();
        zones.push(Zone { body_id: body.id.clone(), inner: (body.semi_major_axis_m - hill_factor * hill).max(0.0), outer: body.semi_major_axis_m + hill_factor * hill });
    }
    let mut allocated = vec![0.0; zones.len()];
    let mut initial = 0.0;
    let mut total_allocated = 0.0;
    for cell in 0..input.gas_surface_density_kg_m2.len() {
        let inner = input.radial_edges_m[cell]; let outer = input.radial_edges_m[cell+1];
        let area = annular_area(inner, outer);
        let mass = input.gas_surface_density_kg_m2[cell] * area;
        initial += mass;
        if mass <= 0.0 { continue; }
        let overlaps: Vec<f64> = zones.iter().map(|z| overlap_area(inner, outer, z.inner, z.outer) / area).collect();
        let overlap_sum: f64 = overlaps.iter().sum();
        if overlap_sum <= 0.0 { continue; }
        let assigned = overlap_sum.min(1.0);
        for i in 0..zones.len() {
            if overlaps[i] <= 0.0 { continue; }
            let share = assigned * overlaps[i] / overlap_sum;
            let part = mass * share;
            allocated[i] += part; total_allocated += part;
        }
    }
    let allocations = zones.iter().enumerate().map(|(i,z)| GasReservoirBodyAllocation {
        body_id: z.body_id.clone(), available_gas_mass_kg: allocated[i],
        feeding_zone_inner_radius_m: z.inner, feeding_zone_outer_radius_m: z.outer
    }).collect();
    let unallocated = (initial - total_allocated).max(0.0);
    Ok(GasReservoirAllocationSnapshot {
        initial_gas_mass_kg: initial, allocated_gas_mass_kg: total_allocated,
        unallocated_gas_mass_kg: unallocated,
        mass_conservation_error_kg: initial - total_allocated - unallocated,
        allocations,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn overlapping_zones_share_finite_annuli_conservatively() {
        let input = GasReservoirAllocationInput {
            stellar_mass_kg: 1e30, radial_edges_m: vec![1.0,2.0,3.0,4.0],
            gas_surface_density_kg_m2: vec![100.0,200.0,300.0],
            bodies: vec![
                GasReservoirBody{id:"inner".into(),mass_kg:1e27,semi_major_axis_m:2.1},
                GasReservoirBody{id:"outer".into(),mass_kg:1e27,semi_major_axis_m:2.7}],
            feeding_zone_hill_radii: Some(10.0),
        };
        let result = allocate_nebular_gas(&input).unwrap();
        assert_eq!(result.allocations.len(), 2);
        assert!(result.allocated_gas_mass_kg <= result.initial_gas_mass_kg);
        assert!(result.allocations.iter().all(|x| x.available_gas_mass_kg > 0.0));
        assert!(result.mass_conservation_error_kg.abs() < 1e-12 * result.initial_gas_mass_kg);
    }
    #[test]
    fn rejects_duplicate_ids_and_invalid_edges() {
        let body = GasReservoirBody{id:"same".into(),mass_kg:1e24,semi_major_axis_m:2.0};
        let mut input = GasReservoirAllocationInput{stellar_mass_kg:1e30,radial_edges_m:vec![1.0,2.0,3.0],gas_surface_density_kg_m2:vec![10.0,20.0],bodies:vec![body.clone(),body],feeding_zone_hill_radii:None};
        assert!(allocate_nebular_gas(&input).is_err());
        input.bodies.truncate(1); input.radial_edges_m=vec![1.0,3.0,2.0];
        assert!(allocate_nebular_gas(&input).is_err());
    }
}
