//! Statistical reservoirs of leftover planetesimals and small bodies.
//!
//! This is a mass-conserving annular model, not an N-body integration. Long-term
//! retention is an explicit input until the dynamical clearing solver is ported.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const DEFAULT_SIZE_BIN_COUNT: usize = 8;
const FOUR_PI_OVER_THREE: f64 = 4.0 * PI / 3.0;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Composition {
    pub silicates: f64,
    pub carbonaceous: f64,
    pub water_ice: f64,
    pub metals: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ReservoirKind {
    AsteroidBelt,
    ClassicalKuiperBelt,
    ScatteredDisk,
    DetachedCometReservoir,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RegionInput {
    pub id: String,
    pub kind: ReservoirKind,
    pub inner_radius_m: f64,
    pub outer_radius_m: f64,
    pub retention_fraction: f64,
    pub bulk_density_kg_m3: f64,
    pub minimum_body_radius_m: f64,
    pub maximum_body_radius_m: f64,
    pub differential_size_exponent: f64,
    pub size_bin_count: Option<usize>,
    pub composition: Composition,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EjectedBodyInput {
    pub id: String,
    pub mass_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DynamicalPlanetInput {
    pub id: String,
    pub mass_kg: f64,
    pub semi_major_axis_m: f64,
    pub eccentricity: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReservoirInput {
    pub id: String,
    pub radial_edges_m: Vec<f64>,
    pub residual_solid_surface_density_kg_m2: Vec<f64>,
    pub regions: Vec<RegionInput>,
    pub ejected_bodies: Option<Vec<EjectedBodyInput>>,
    #[serde(default)]
    pub stellar_mass_kg: Option<f64>,
    #[serde(default)]
    pub dynamical_planets: Vec<DynamicalPlanetInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SizeBin {
    pub minimum_radius_m: f64,
    pub maximum_radius_m: f64,
    pub expected_object_count: f64,
    pub mass_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DiameterSizeRangeCount {
    pub minimum_diameter_m: f64,
    pub maximum_diameter_m: f64,
    pub expected_object_count: f64,
}

const DIAMETER_SIZE_RANGES_M: [(f64, f64); 10] = [
    (1.0, 3.0), (3.0, 10.0), (10.0, 30.0), (30.0, 100.0),
    (100.0, 300.0), (300.0, 1_000.0), (1_000.0, 3_000.0),
    (3_000.0, 10_000.0), (10_000.0, 30_000.0), (30_000.0, 100_000.0),
];

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Reservoir {
    pub id: String,
    pub kind: ReservoirKind,
    pub inner_radius_m: f64,
    pub outer_radius_m: f64,
    pub source_mass_kg: f64,
    pub retained_mass_kg: f64,
    pub dynamically_cleared_mass_kg: f64,
    pub unretained_mass_kg: f64,
    pub expected_object_count: f64,
    pub bulk_density_kg_m3: f64,
    pub differential_size_exponent: f64,
    pub composition: Composition,
    pub size_bins: Vec<SizeBin>,
    /// Expected counts in fixed diameter intervals from 1 m to 100 km.
    pub diameter_size_ranges: Vec<DiameterSizeRangeCount>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ReservoirSnapshot {
    pub id: String,
    pub initial_residual_disk_mass_kg: f64,
    pub assigned_source_mass_kg: f64,
    pub retained_reservoir_mass_kg: f64,
    pub dynamically_cleared_mass_kg: f64,
    pub unretained_reservoir_mass_kg: f64,
    pub unassigned_disk_mass_kg: f64,
    pub ejected_body_count: usize,
    pub ejected_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub reservoirs: Vec<Reservoir>,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

fn non_negative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{name} must be finite and non-negative."));
    }
    Ok(())
}

fn fraction(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(format!("{name} must be between 0 and 1."));
    }
    Ok(())
}

fn validate_composition(value: &Composition, name: &str) -> Result<(), String> {
    let parts = [value.silicates, value.carbonaceous, value.water_ice, value.metals];
    for (index, part) in parts.iter().enumerate() {
        fraction(*part, &format!("{name}[{index}]"))?;
    }
    if (parts.iter().sum::<f64>() - 1.0).abs() > 1e-6 {
        return Err(format!("{name} fractions must sum to 1."));
    }
    Ok(())
}

fn power_integral(lower: f64, upper: f64, exponent: f64) -> f64 {
    if (exponent).abs() < 1e-12 {
        (upper / lower).ln()
    } else {
        (upper.powf(exponent) - lower.powf(exponent)) / exponent
    }
}

fn annular_mass(surface_density: f64, inner: f64, outer: f64) -> f64 {
    if outer > inner {
        PI * surface_density * (outer * outer - inner * inner)
    } else {
        0.0
    }
}

/// Estimate low-eccentricity planetary chaotic zones using the Wisdom 2/7 scaling.
/// The eccentric orbital excursion broadens the cleared interval; overlapping zones merge.
fn dynamical_clearing_zones(input: &ReservoirInput) -> Result<Vec<(f64, f64)>, String> {
    if input.dynamical_planets.is_empty() {
        return Ok(Vec::new());
    }
    let stellar_mass = input.stellar_mass_kg
        .ok_or("stellarMassKg is required when dynamicalPlanets are supplied.")?;
    positive(stellar_mass, "stellarMassKg")?;

    let mut zones = Vec::with_capacity(input.dynamical_planets.len());
    let mut ids = std::collections::HashSet::new();
    for planet in &input.dynamical_planets {
        if planet.id.trim().is_empty() || !ids.insert(planet.id.clone()) {
            return Err("Dynamical planet IDs must be non-empty and unique.".into());
        }
        positive(planet.mass_kg, &format!("{}.massKg", planet.id))?;
        positive(planet.semi_major_axis_m, &format!("{}.semiMajorAxisM", planet.id))?;
        if !planet.eccentricity.is_finite() || !(0.0..1.0).contains(&planet.eccentricity) {
            return Err(format!("{}.eccentricity must be finite and in [0, 1).", planet.id));
        }
        let mass_ratio = planet.mass_kg / stellar_mass;
        if !mass_ratio.is_finite() || mass_ratio <= 0.0 {
            return Err(format!("{}.massKg / stellarMassKg is not representable.", planet.id));
        }
        let chaotic_half_width = 1.5 * mass_ratio.powf(2.0 / 7.0) * planet.semi_major_axis_m;
        let inner = (planet.semi_major_axis_m * (1.0 - planet.eccentricity) - chaotic_half_width).max(0.0);
        let outer = planet.semi_major_axis_m * (1.0 + planet.eccentricity) + chaotic_half_width;
        if !inner.is_finite() || !outer.is_finite() || outer <= inner {
            return Err(format!("Could not derive a finite clearing zone for {}.", planet.id));
        }
        zones.push((inner, outer));
    }

    zones.sort_by(|a, b| a.0.total_cmp(&b.0));
    let mut merged: Vec<(f64, f64)> = Vec::with_capacity(zones.len());
    for (inner, outer) in zones {
        if let Some(last) = merged.last_mut() {
            if inner <= last.1 {
                last.1 = last.1.max(outer);
                continue;
            }
        }
        merged.push((inner, outer));
    }
    Ok(merged)
}

fn cleared_annular_mass(
    surface_density: f64,
    inner: f64,
    outer: f64,
    zones: &[(f64, f64)],
) -> f64 {
    zones.iter().map(|(zone_inner, zone_outer)| {
        annular_mass(surface_density, inner.max(*zone_inner), outer.min(*zone_outer))
    }).sum()
}

fn size_distribution(
    mass_kg: f64,
    density_kg_m3: f64,
    minimum_radius_m: f64,
    maximum_radius_m: f64,
    exponent: f64,
    bin_count: usize,
) -> (f64, Vec<SizeBin>, Vec<DiameterSizeRangeCount>) {
    if mass_kg <= 0.0 {
        let ranges = DIAMETER_SIZE_RANGES_M.iter().map(|(minimum, maximum)| DiameterSizeRangeCount {
            minimum_diameter_m: *minimum,
            maximum_diameter_m: *maximum,
            expected_object_count: 0.0,
        }).collect();
        return (0.0, Vec::new(), ranges);
    }
    let number_integral = power_integral(minimum_radius_m, maximum_radius_m, 1.0 - exponent);
    let mass_integral = power_integral(minimum_radius_m, maximum_radius_m, 4.0 - exponent);
    let normalization = mass_kg / (FOUR_PI_OVER_THREE * density_kg_m3 * mass_integral);
    let mut bins = Vec::with_capacity(bin_count);
    for index in 0..bin_count {
        let lower = minimum_radius_m
            * (maximum_radius_m / minimum_radius_m).powf(index as f64 / bin_count as f64);
        let upper = minimum_radius_m
            * (maximum_radius_m / minimum_radius_m).powf((index + 1) as f64 / bin_count as f64);
        let count = normalization * power_integral(lower, upper, 1.0 - exponent);
        let bin_mass = normalization * FOUR_PI_OVER_THREE * density_kg_m3
            * power_integral(lower, upper, 4.0 - exponent);
        bins.push(SizeBin {
            minimum_radius_m: lower,
            maximum_radius_m: upper,
            expected_object_count: count,
            mass_kg: bin_mass,
        });
    }
    let diameter_ranges = DIAMETER_SIZE_RANGES_M.iter().map(|(minimum_diameter, maximum_diameter)| {
        // The distribution is parameterized by body radius; passport ranges are diameters.
        let lower_radius = (minimum_diameter * 0.5).max(minimum_radius_m);
        let upper_radius = (maximum_diameter * 0.5).min(maximum_radius_m);
        let expected_object_count = if upper_radius > lower_radius {
            normalization * power_integral(lower_radius, upper_radius, 1.0 - exponent)
        } else { 0.0 };
        DiameterSizeRangeCount {
            minimum_diameter_m: *minimum_diameter,
            maximum_diameter_m: *maximum_diameter,
            expected_object_count,
        }
    }).collect();
    (normalization * number_integral, bins, diameter_ranges)
}

/// Partition an annular residual-solid disk into non-overlapping statistical reservoirs.
pub fn build_reservoirs(input: &ReservoirInput) -> Result<ReservoirSnapshot, String> {
    if input.id.trim().is_empty() {
        return Err("id must not be empty.".into());
    }
    if input.radial_edges_m.len() < 2
        || input.residual_solid_surface_density_kg_m2.len() + 1 != input.radial_edges_m.len()
    {
        return Err("radialEdgesM must contain one more value than residualSolidSurfaceDensityKgM2.".into());
    }
    for (index, radius) in input.radial_edges_m.iter().enumerate() {
        positive(*radius, &format!("radialEdgesM[{index}]"))?;
        if index > 0 && *radius <= input.radial_edges_m[index - 1] {
            return Err("radialEdgesM must be strictly increasing.".into());
        }
    }
    for (index, density) in input.residual_solid_surface_density_kg_m2.iter().enumerate() {
        non_negative(*density, &format!("residualSolidSurfaceDensityKgM2[{index}]"))?;
    }
    if input.regions.is_empty() || input.regions.len() > 16 {
        return Err("regions must contain between 1 and 16 entries.".into());
    }

    let mut regions = input.regions.clone();
    regions.sort_by(|a, b| a.inner_radius_m.total_cmp(&b.inner_radius_m).then(a.id.cmp(&b.id)));
    let mut ids = std::collections::HashSet::new();
    for (index, region) in regions.iter().enumerate() {
        if region.id.trim().is_empty() || !ids.insert(region.id.clone()) {
            return Err("Small-body region IDs must be non-empty and unique.".into());
        }
        positive(region.inner_radius_m, &format!("{}.innerRadiusM", region.id))?;
        positive(region.outer_radius_m, &format!("{}.outerRadiusM", region.id))?;
        if region.outer_radius_m <= region.inner_radius_m {
            return Err(format!("{} must have outerRadiusM greater than innerRadiusM.", region.id));
        }
        if index > 0 && region.inner_radius_m < regions[index - 1].outer_radius_m {
            return Err("Small-body reservoir regions cannot overlap.".into());
        }
        fraction(region.retention_fraction, &format!("{}.retentionFraction", region.id))?;
        positive(region.bulk_density_kg_m3, &format!("{}.bulkDensityKgM3", region.id))?;
        positive(region.minimum_body_radius_m, &format!("{}.minimumBodyRadiusM", region.id))?;
        positive(region.maximum_body_radius_m, &format!("{}.maximumBodyRadiusM", region.id))?;
        if region.maximum_body_radius_m <= region.minimum_body_radius_m {
            return Err(format!("{}.maximumBodyRadiusM must exceed minimumBodyRadiusM.", region.id));
        }
        if !region.differential_size_exponent.is_finite()
            || region.differential_size_exponent <= 1.05
            || region.differential_size_exponent >= 3.95
        {
            return Err(format!("{}.differentialSizeExponent must lie between 1.05 and 3.95.", region.id));
        }
        let bins = region.size_bin_count.unwrap_or(DEFAULT_SIZE_BIN_COUNT);
        if !(2..=32).contains(&bins) {
            return Err(format!("{}.sizeBinCount must be an integer from 2 to 32.", region.id));
        }
        validate_composition(&region.composition, &format!("{}.composition", region.id))?;
    }

    let clearing_zones = dynamical_clearing_zones(input)?;
    let initial_mass: f64 = input.residual_solid_surface_density_kg_m2.iter().enumerate()
        .map(|(index, density)| annular_mass(
            *density, input.radial_edges_m[index], input.radial_edges_m[index + 1]
        )).sum();

    let mut assigned_mass = 0.0;
    let mut retained_mass = 0.0;
    let mut reservoirs = Vec::with_capacity(regions.len());
    for region in regions {
        let mut source_mass = 0.0;
        let mut dynamically_unstable_mass = 0.0;
        for (index, density) in input.residual_solid_surface_density_kg_m2.iter().enumerate() {
            let inner = input.radial_edges_m[index].max(region.inner_radius_m);
            let outer = input.radial_edges_m[index + 1].min(region.outer_radius_m);
            source_mass += annular_mass(*density, inner, outer);
            dynamically_unstable_mass += cleared_annular_mass(*density, inner, outer, &clearing_zones);
        }
        let dynamically_stable_mass = (source_mass - dynamically_unstable_mass).max(0.0);
        let kept = dynamically_stable_mass * region.retention_fraction;
        let unretained = dynamically_stable_mass - kept;
        let cleared = dynamically_unstable_mass;
        let (count, bins, diameter_size_ranges) = size_distribution(
            kept, region.bulk_density_kg_m3, region.minimum_body_radius_m,
            region.maximum_body_radius_m, region.differential_size_exponent,
            region.size_bin_count.unwrap_or(DEFAULT_SIZE_BIN_COUNT),
        );
        assigned_mass += source_mass;
        retained_mass += kept;
        reservoirs.push(Reservoir {
            id: region.id,
            kind: region.kind,
            inner_radius_m: region.inner_radius_m,
            outer_radius_m: region.outer_radius_m,
            source_mass_kg: source_mass,
            retained_mass_kg: kept,
            dynamically_cleared_mass_kg: cleared,
            unretained_mass_kg: unretained,
            expected_object_count: count,
            bulk_density_kg_m3: region.bulk_density_kg_m3,
            differential_size_exponent: region.differential_size_exponent,
            composition: region.composition,
            size_bins: bins,
            diameter_size_ranges,
        });
    }
    let cleared_mass: f64 = reservoirs.iter().map(|r| r.dynamically_cleared_mass_kg).sum();
    let unretained_mass: f64 = reservoirs.iter().map(|r| r.unretained_mass_kg).sum();
    let unassigned = (initial_mass - assigned_mass).max(0.0);
    let conservation_error = initial_mass - retained_mass - cleared_mass - unretained_mass - unassigned;

    let ejected = input.ejected_bodies.as_deref().unwrap_or(&[]);
    let mut ejected_ids = std::collections::HashSet::new();
    let mut ejected_mass = 0.0;
    for body in ejected {
        if body.id.trim().is_empty() || !ejected_ids.insert(body.id.clone()) {
            return Err("Ejected small-body IDs must be non-empty and unique.".into());
        }
        non_negative(body.mass_kg, &format!("{}.massKg", body.id))?;
        ejected_mass += body.mass_kg;
    }

    Ok(ReservoirSnapshot {
        id: input.id.clone(),
        initial_residual_disk_mass_kg: initial_mass,
        assigned_source_mass_kg: assigned_mass,
        retained_reservoir_mass_kg: retained_mass,
        dynamically_cleared_mass_kg: cleared_mass,
        unretained_reservoir_mass_kg: unretained_mass,
        unassigned_disk_mass_kg: unassigned,
        ejected_body_count: ejected.len(),
        ejected_mass_kg: ejected_mass,
        mass_conservation_error_kg: conservation_error,
        reservoirs,
        caveats: vec![
            "The residual disk is represented by annulus-averaged surface density; individual orbits and collisions are not integrated.".into(),
            "Dynamically cleared mass is limited to material inside estimated planetary chaotic zones; the separate unretained mass is stable-zone material excluded by the supplied retention fraction.".into(),
            "The Wisdom 2/7 zone and eccentric-orbit broadening are a statistical clearing approximation, not an N-body stability proof.".into(),
            "Size distributions are statistical power laws; expected counts may be non-integer and individual bodies are not spawned. Fixed passport diameter ranges cover 1 m through 100 km.".into(),
            "The detached-comet reservoir is parameterized; galactic tides, stellar passages and Oort-cloud formation are not modeled.".into(),
            "Ejected bodies are reported separately because their masses may already have been removed by earlier stages.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_input() -> ReservoirInput {
        let composition = Composition { silicates: 0.55, carbonaceous: 0.25, water_ice: 0.05, metals: 0.15 };
        ReservoirInput {
            id: "small-body-test".into(),
            radial_edges_m: vec![1.0, 2.0, 3.0, 4.0, 10.0, 30.0],
            residual_solid_surface_density_kg_m2: vec![5.0, 3.0, 2.0, 1.0, 0.5],
            stellar_mass_kg: None,
            dynamical_planets: Vec::new(),
            regions: vec![
                RegionInput {
                    id: "asteroids".into(), kind: ReservoirKind::AsteroidBelt,
                    inner_radius_m: 2.0, outer_radius_m: 4.0, retention_fraction: 0.7,
                    bulk_density_kg_m3: 2500.0, minimum_body_radius_m: 10.0,
                    maximum_body_radius_m: 1.0e5, differential_size_exponent: 3.5,
                    size_bin_count: None, composition: composition.clone(),
                },
                RegionInput {
                    id: "outer-belt".into(), kind: ReservoirKind::ClassicalKuiperBelt,
                    inner_radius_m: 10.0, outer_radius_m: 20.0, retention_fraction: 0.5,
                    bulk_density_kg_m3: 1200.0, minimum_body_radius_m: 100.0,
                    maximum_body_radius_m: 2.0e5, differential_size_exponent: 3.5,
                    size_bin_count: Some(10), composition,
                },
            ],
            ejected_bodies: Some(vec![EjectedBodyInput { id: "ejected-1".into(), mass_kg: 1.0e20 }]),
        }
    }

    #[test]
    fn mass_is_conserved_and_ejected_mass_is_separate() {
        let result = build_reservoirs(&test_input()).unwrap();
        let accounted = result.retained_reservoir_mass_kg + result.dynamically_cleared_mass_kg
            + result.unretained_reservoir_mass_kg + result.unassigned_disk_mass_kg;
        assert!((accounted - result.initial_residual_disk_mass_kg).abs()
            / result.initial_residual_disk_mass_kg < 1e-12);
        assert!(result.mass_conservation_error_kg.abs() / result.initial_residual_disk_mass_kg < 1e-12);
        assert_eq!(result.ejected_body_count, 1);
        assert_eq!(result.ejected_mass_kg, 1.0e20);
    }

    #[test]
    fn size_bins_reconstruct_retained_mass() {
        let result = build_reservoirs(&test_input()).unwrap();
        for region in result.reservoirs {
            let binned: f64 = region.size_bins.iter().map(|bin| bin.mass_kg).sum();
            assert!((binned - region.retained_mass_kg).abs() / region.retained_mass_kg < 1e-12);
        }
    }

    #[test]
    fn invalid_regions_and_composition_are_rejected() {
        let mut input = test_input();
        input.regions[1].inner_radius_m = 3.0;
        assert!(build_reservoirs(&input).is_err());
        let mut input = test_input();
        input.regions[0].composition.metals = 0.5;
        assert!(build_reservoirs(&input).is_err());
    }

    #[test]
    fn planetary_chaotic_zones_reduce_retention_without_double_counting() {
        let mut input = test_input();
        input.stellar_mass_kg = Some(1.0);
        input.dynamical_planets = vec![
            DynamicalPlanetInput {
                id: "planet-a".into(),
                mass_kg: 1.0e-6,
                semi_major_axis_m: 3.0,
                eccentricity: 0.1,
            },
            DynamicalPlanetInput {
                id: "planet-b".into(),
                mass_kg: 1.0e-6,
                semi_major_axis_m: 3.08,
                eccentricity: 0.05,
            },
        ];
        let baseline = build_reservoirs(&test_input()).unwrap();
        let result = build_reservoirs(&input).unwrap();
        assert!(result.dynamically_cleared_mass_kg > baseline.dynamically_cleared_mass_kg);
        assert!(result.retained_reservoir_mass_kg < baseline.retained_reservoir_mass_kg);
        let accounted = result.retained_reservoir_mass_kg
            + result.dynamically_cleared_mass_kg
            + result.unretained_reservoir_mass_kg
            + result.unassigned_disk_mass_kg;
        assert!((accounted - result.initial_residual_disk_mass_kg).abs()
            / result.initial_residual_disk_mass_kg < 1e-12);
        assert!(result.mass_conservation_error_kg.abs()
            / result.initial_residual_disk_mass_kg < 1e-12);
    }

    #[test]
    fn planet_free_system_preserves_explicit_retention_without_stellar_mass() {
        let input = test_input();
        let result = build_reservoirs(&input).unwrap();
        for (region, expected) in result.reservoirs.iter().zip(input.regions.iter()) {
            let expected_retained = region.source_mass_kg * expected.retention_fraction;
            let expected_unretained = region.source_mass_kg - expected_retained;
            assert!((region.retained_mass_kg - expected_retained).abs()
                / region.source_mass_kg.max(1.0) < 1e-12);
            assert!(region.dynamically_cleared_mass_kg.abs()
                / region.source_mass_kg.max(1.0) < 1e-12);
            assert!((region.unretained_mass_kg - expected_unretained).abs()
                / region.source_mass_kg.max(1.0) < 1e-12);
        }
        assert!(result.mass_conservation_error_kg.abs()
            / result.initial_residual_disk_mass_kg < 1e-12);
        assert!(result.unretained_reservoir_mass_kg > 0.0);
    }

    #[test]
    fn dynamical_planets_require_valid_stellar_mass_and_orbits() {
        let mut input = test_input();
        input.dynamical_planets.push(DynamicalPlanetInput {
            id: "planet-a".into(), mass_kg: 1.0, semi_major_axis_m: 3.0, eccentricity: 0.0,
        });
        assert!(build_reservoirs(&input).is_err());
        input.stellar_mass_kg = Some(1.0);
        input.dynamical_planets[0].eccentricity = 1.0;
        assert!(build_reservoirs(&input).is_err());
    }

    #[test]
    fn output_is_deterministic() {
        let first = serde_json::to_string(&build_reservoirs(&test_input()).unwrap()).unwrap();
        let second = serde_json::to_string(&build_reservoirs(&test_input()).unwrap()).unwrap();
        assert_eq!(first, second);
    }
}


/// Explicit material-strength law for a reduced-order small-body impact closure.
/// Q*_D(R) = Q_s (R/R_t)^a + Q_g (R/R_t)^b, with all energy terms in J/kg.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct DisruptionStrengthLaw {
    pub strength_regime_j_per_kg: f64,
    pub gravity_regime_j_per_kg: f64,
    pub transition_radius_m: f64,
    pub strength_exponent: f64,
    pub gravity_exponent: f64,
}

/// One explicitly specified collision; collision frequencies are not inferred here.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SmallBodyImpactInput {
    pub target_mass_kg: f64,
    pub impactor_mass_kg: f64,
    pub relative_speed_m_per_second: f64,
    pub bulk_density_kg_m3: f64,
    pub strength_law: DisruptionStrengthLaw,
    pub minimum_fragment_radius_m: f64,
    pub fragment_size_exponent: f64,
    pub fragment_size_bin_count: usize,
}

/// Statistical mass distribution of fragments from one collision.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SmallBodyImpactResult {
    pub total_mass_before_kg: f64,
    pub impact_specific_energy_j_per_kg: f64,
    pub catastrophic_disruption_threshold_j_per_kg: f64,
    pub disruption_ratio: f64,
    pub largest_remnant_mass_kg: f64,
    pub fragment_mass_kg: f64,
    pub largest_remnant_radius_m: f64,
    pub fragments: Vec<SizeBin>,
    pub mass_conservation_error_kg: f64,
    pub caveats: Vec<String>,
}

fn sphere_radius_from_mass(mass_kg: f64, density_kg_m3: f64) -> f64 {
    (mass_kg / (FOUR_PI_OVER_THREE * density_kg_m3)).cbrt()
}

/// Resolve one collision into a largest remnant and a statistical fragment spectrum.
///
/// The caller supplies the material strength law and the collision kinematics.
/// Sub-catastrophic impacts use a continuous cratering approximation; above Q*_D,
/// the largest-remnant fraction follows a declining power law. This is deliberately
/// a reduced-order closure, not an SPH-calibrated universal fragmentation law.
pub fn resolve_small_body_impact(input: &SmallBodyImpactInput) -> Result<SmallBodyImpactResult, String> {
    positive(input.target_mass_kg, "targetMassKg")?;
    positive(input.impactor_mass_kg, "impactorMassKg")?;
    positive(input.relative_speed_m_per_second, "relativeSpeedMPerSecond")?;
    positive(input.bulk_density_kg_m3, "bulkDensityKgM3")?;
    positive(input.strength_law.strength_regime_j_per_kg, "strengthLaw.strengthRegimeJPerKg")?;
    positive(input.strength_law.gravity_regime_j_per_kg, "strengthLaw.gravityRegimeJPerKg")?;
    positive(input.strength_law.transition_radius_m, "strengthLaw.transitionRadiusM")?;
    if !input.strength_law.strength_exponent.is_finite()
        || !input.strength_law.gravity_exponent.is_finite()
    {
        return Err("Strength-law exponents must be finite.".into());
    }
    positive(input.minimum_fragment_radius_m, "minimumFragmentRadiusM")?;
    if !input.fragment_size_exponent.is_finite()
        || !(1.0..4.0).contains(&input.fragment_size_exponent)
    {
        return Err("fragmentSizeExponent must be finite and in [1, 4).".into());
    }
    if !(2..=256).contains(&input.fragment_size_bin_count) {
        return Err("fragmentSizeBinCount must be between 2 and 256.".into());
    }

    let total_mass = input.target_mass_kg + input.impactor_mass_kg;
    positive(total_mass, "total collision mass")?;
    let reduced_mass = input.target_mass_kg * input.impactor_mass_kg / total_mass;
    let impact_energy = 0.5 * reduced_mass * input.relative_speed_m_per_second.powi(2) / total_mass;
    if !impact_energy.is_finite() {
        return Err("Impact specific energy is not representable.".into());
    }
    let equivalent_radius = sphere_radius_from_mass(total_mass, input.bulk_density_kg_m3);
    let scaled_radius = equivalent_radius / input.strength_law.transition_radius_m;
    let q_star = input.strength_law.strength_regime_j_per_kg
        * scaled_radius.powf(input.strength_law.strength_exponent)
        + input.strength_law.gravity_regime_j_per_kg
        * scaled_radius.powf(input.strength_law.gravity_exponent);
    positive(q_star, "derived catastrophic disruption threshold")?;

    let ratio = impact_energy / q_star;
    let largest_fraction = if ratio < 1.0 {
        1.0 - 0.5 * ratio
    } else {
        0.5 * ratio.powf(-1.5)
    }.clamp(0.0, 1.0);
    let largest_mass = total_mass * largest_fraction;
    let fragment_mass = total_mass - largest_mass;
    let largest_radius = sphere_radius_from_mass(largest_mass, input.bulk_density_kg_m3);
    let mut fragments = Vec::new();

    if fragment_mass > 0.0 {
        if input.minimum_fragment_radius_m >= largest_radius {
            return Err("minimumFragmentRadiusM must be smaller than the largest-remnant radius when fragments exist.".into());
        }
        let q = input.fragment_size_exponent;
        let number_integral = power_integral(
            input.minimum_fragment_radius_m, largest_radius, 1.0 - q,
        );
        let mass_integral = power_integral(
            input.minimum_fragment_radius_m, largest_radius, 4.0 - q,
        );
        let normalization = fragment_mass
            / (FOUR_PI_OVER_THREE * input.bulk_density_kg_m3 * mass_integral);
        for index in 0..input.fragment_size_bin_count {
            let lower = input.minimum_fragment_radius_m
                * (largest_radius / input.minimum_fragment_radius_m)
                    .powf(index as f64 / input.fragment_size_bin_count as f64);
            let upper = input.minimum_fragment_radius_m
                * (largest_radius / input.minimum_fragment_radius_m)
                    .powf((index + 1) as f64 / input.fragment_size_bin_count as f64);
            fragments.push(SizeBin {
                minimum_radius_m: lower,
                maximum_radius_m: upper,
                expected_object_count: normalization * power_integral(lower, upper, 1.0 - q),
                mass_kg: normalization * FOUR_PI_OVER_THREE * input.bulk_density_kg_m3
                    * power_integral(lower, upper, 4.0 - q),
            });
        }
        let _ = number_integral;
    }

    let binned_fragment_mass: f64 = fragments.iter().map(|bin| bin.mass_kg).sum();
    let conservation_error = total_mass - largest_mass - binned_fragment_mass;
    if !conservation_error.is_finite()
        || conservation_error.abs() > total_mass * 1e-10
    {
        return Err("Fragment spectrum failed the collision mass-conservation check.".into());
    }

    Ok(SmallBodyImpactResult {
        total_mass_before_kg: total_mass,
        impact_specific_energy_j_per_kg: impact_energy,
        catastrophic_disruption_threshold_j_per_kg: q_star,
        disruption_ratio: ratio,
        largest_remnant_mass_kg: largest_mass,
        fragment_mass_kg: binned_fragment_mass,
        largest_remnant_radius_m: largest_radius,
        fragments,
        mass_conservation_error_kg: conservation_error,
        caveats: vec![
            "Collision frequency and encounter geometry are caller-supplied; this closure resolves one specified impact only.".into(),
            "The strength law and fragment power law are explicit parameterizations, not universal material constants.".into(),
            "The sub-catastrophic and super-catastrophic largest-remnant relations are reduced-order approximations, not SPH or hydrocode results.".into(),
            "Fragment bins are statistical expected counts; individual fragments, their velocities, reaccretion and dynamical loss are not integrated.".into(),
        ],
    })
}

#[cfg(test)]
mod small_body_impact_tests {
    use super::*;

    fn input(speed: f64) -> SmallBodyImpactInput {
        SmallBodyImpactInput {
            target_mass_kg: 1.0e12,
            impactor_mass_kg: 1.0e11,
            relative_speed_m_per_second: speed,
            bulk_density_kg_m3: 2500.0,
            strength_law: DisruptionStrengthLaw {
                strength_regime_j_per_kg: 1.0e4,
                gravity_regime_j_per_kg: 1.0e3,
                transition_radius_m: 100.0,
                strength_exponent: -0.3,
                gravity_exponent: 1.2,
            },
            minimum_fragment_radius_m: 0.01,
            fragment_size_exponent: 3.5,
            fragment_size_bin_count: 12,
        }
    }

    #[test]
    fn impact_closes_mass_ledger_and_fragment_bins() {
        let result = resolve_small_body_impact(&input(100.0)).unwrap();
        let binned: f64 = result.fragments.iter().map(|bin| bin.mass_kg).sum();
        assert!((result.total_mass_before_kg
            - result.largest_remnant_mass_kg - binned).abs()
            / result.total_mass_before_kg < 1e-10);
        assert_eq!(result.fragments.len(), 12);
        assert!(result.fragments.iter().all(|bin| bin.mass_kg >= 0.0
            && bin.expected_object_count >= 0.0));
    }

    #[test]
    fn higher_impact_energy_reduces_largest_remnant() {
        let gentle = resolve_small_body_impact(&input(1.0)).unwrap();
        let energetic = resolve_small_body_impact(&input(10_000.0)).unwrap();
        assert!(energetic.largest_remnant_mass_kg < gentle.largest_remnant_mass_kg);
        assert!(energetic.disruption_ratio > gentle.disruption_ratio);
    }

    #[test]
    fn rejects_invalid_material_and_fragment_parameters() {
        let mut invalid = input(100.0);
        invalid.strength_law.gravity_regime_j_per_kg = f64::NAN;
        assert!(resolve_small_body_impact(&invalid).is_err());
        let mut invalid = input(100.0);
        invalid.minimum_fragment_radius_m = 1.0e12;
        assert!(resolve_small_body_impact(&invalid).is_err());
    }

    #[test]
    fn repeated_impact_resolution_is_deterministic() {
        let request = input(500.0);
        assert_eq!(
            resolve_small_body_impact(&request).unwrap(),
            resolve_small_body_impact(&request).unwrap()
        );
    }
}
