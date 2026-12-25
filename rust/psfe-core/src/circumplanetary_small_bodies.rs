//! Statistical circumplanetary ring and debris populations left after satellite formation.
//!
//! The source masses come only from the conservative 1D circumplanetary solid ledger:
//! Roche-interior ring material and stable outer disk solids not accreted into moons.
//! Uncircularized dust handled by the separate 2D CPD solver is deliberately excluded.
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const FOUR_PI_OVER_THREE: f64 = 4.0 * PI / 3.0;
const SIZE_LAW_EXPONENT: f64 = 3.5;

const RING_DIAMETER_RANGES_M: [(f64, f64); 10] = [
    (1.0e-6, 1.0e-5), (1.0e-5, 1.0e-4), (1.0e-4, 1.0e-3),
    (1.0e-3, 1.0e-2), (1.0e-2, 1.0e-1), (1.0e-1, 1.0),
    (1.0, 10.0), (10.0, 100.0), (100.0, 1_000.0), (1_000.0, 2_000.0),
];
const DEBRIS_DIAMETER_RANGES_M: [(f64, f64); 10] = [
    (1.0, 3.0), (3.0, 10.0), (10.0, 30.0), (30.0, 100.0),
    (100.0, 300.0), (300.0, 1_000.0), (1_000.0, 3_000.0),
    (3_000.0, 10_000.0), (10_000.0, 30_000.0), (30_000.0, 100_000.0),
];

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
fn power_integral(lower: f64, upper: f64, exponent: f64) -> f64 {
    if exponent.abs() < 1.0e-12 {
        (upper / lower).ln()
    } else {
        (upper.powf(exponent) - lower.powf(exponent)) / exponent
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetarySizeBin {
    pub minimum_diameter_m: f64,
    pub maximum_diameter_m: f64,
    pub expected_object_count: f64,
    pub mass_kg: f64,
}

/// One independently addressable circumplanetary population.
///
/// Multiple rings and multiple debris belts are represented as separate entries
/// in the parent population's `reservoirs` array. The current formation ledger
/// resolves one aggregate Roche-interior ring component and one outer debris
/// component; it does not fabricate extra gaps or rings without physical input.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetarySmallBodyReservoir {
    pub id: String,
    pub kind: String,
    pub inner_radius_m: f64,
    pub outer_radius_m: f64,
    pub retained_mass_kg: f64,
    pub bulk_density_kg_m3: f64,
    pub material_regime: String,
    pub differential_size_exponent: f64,
    pub expected_object_count: f64,
    pub diameter_size_ranges: Vec<CircumplanetarySizeBin>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetarySmallBodyInput {
    pub parent_id: String,
    pub parent_radius_m: f64,
    pub fluid_roche_limit_m: f64,
    pub stable_outer_radius_m: f64,
    pub bulk_density_kg_m3: f64,
    pub material_regime: String,
    pub initial_disk_solid_mass_kg: f64,
    pub formed_satellite_mass_kg: f64,
    pub ring_reservoir_mass_kg: f64,
    pub remaining_disk_solid_mass_kg: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetarySmallBodyPopulation {
    pub parent_id: String,
    /// Independent rings, debris belts, and future circumplanetary reservoirs.
    /// Natural satellites remain in the separate `satellites[]` collection.
    pub reservoirs: Vec<CircumplanetarySmallBodyReservoir>,
    pub total_expected_object_count: f64,
    pub total_retained_mass_kg: f64,
    pub source_disk_mass_kg: f64,
    pub formed_satellite_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub caveats: Vec<String>,
}

fn build_reservoir(
    id: String,
    kind: &str,
    inner_radius_m: f64,
    outer_radius_m: f64,
    mass_kg: f64,
    density_kg_m3: f64,
    material_regime: &str,
    diameter_ranges: &[(f64, f64); 10],
    minimum_radius_m: f64,
    maximum_radius_m: f64,
) -> Result<Option<CircumplanetarySmallBodyReservoir>, String> {
    non_negative(mass_kg, "reservoirMassKg")?;
    if mass_kg == 0.0 {
        return Ok(None);
    }
    positive(inner_radius_m, "reservoirInnerRadiusM")?;
    positive(outer_radius_m, "reservoirOuterRadiusM")?;
    if outer_radius_m <= inner_radius_m {
        return Err(format!("{kind} has mass but no physically valid radial region."));
    }
    positive(density_kg_m3, "bulkDensityKgM3")?;
    let number_integral = power_integral(minimum_radius_m, maximum_radius_m, 1.0 - SIZE_LAW_EXPONENT);
    let mass_integral = power_integral(minimum_radius_m, maximum_radius_m, 4.0 - SIZE_LAW_EXPONENT);
    let normalization = mass_kg / (FOUR_PI_OVER_THREE * density_kg_m3 * mass_integral);
    let mut bins = Vec::with_capacity(diameter_ranges.len());
    for (minimum_diameter, maximum_diameter) in diameter_ranges {
        let lower = (minimum_diameter * 0.5).max(minimum_radius_m);
        let upper = (maximum_diameter * 0.5).min(maximum_radius_m);
        let (count, bin_mass) = if upper > lower {
            (
                normalization * power_integral(lower, upper, 1.0 - SIZE_LAW_EXPONENT),
                normalization * FOUR_PI_OVER_THREE * density_kg_m3
                    * power_integral(lower, upper, 4.0 - SIZE_LAW_EXPONENT),
            )
        } else {
            (0.0, 0.0)
        };
        bins.push(CircumplanetarySizeBin {
            minimum_diameter_m: *minimum_diameter,
            maximum_diameter_m: *maximum_diameter,
            expected_object_count: count,
            mass_kg: bin_mass,
        });
    }
    let expected_object_count = normalization * number_integral;
    let binned_mass: f64 = bins.iter().map(|bin| bin.mass_kg).sum();
    if (binned_mass - mass_kg).abs() > mass_kg.max(1.0) * 1.0e-10 {
        return Err(format!("{kind} size bins do not reconstruct the retained mass."));
    }
    Ok(Some(CircumplanetarySmallBodyReservoir {
        id,
        kind: kind.into(),
        inner_radius_m,
        outer_radius_m,
        retained_mass_kg: mass_kg,
        bulk_density_kg_m3: density_kg_m3,
        material_regime: material_regime.into(),
        differential_size_exponent: SIZE_LAW_EXPONENT,
        expected_object_count,
        diameter_size_ranges: bins,
    }))
}

/// Convert the post-moon-formation circumplanetary solid ledger into a list of
/// independently addressable statistical reservoirs. No mass is invented and
/// no uncircularized 2D dust is counted a second time.
pub fn build_circumplanetary_small_body_population(
    input: &CircumplanetarySmallBodyInput,
) -> Result<CircumplanetarySmallBodyPopulation, String> {
    if input.parent_id.trim().is_empty() {
        return Err("parentId must not be empty.".into());
    }
    positive(input.parent_radius_m, "parentRadiusM")?;
    positive(input.fluid_roche_limit_m, "fluidRocheLimitM")?;
    positive(input.stable_outer_radius_m, "stableOuterRadiusM")?;
    positive(input.bulk_density_kg_m3, "bulkDensityKgM3")?;
    for (value, name) in [
        (input.initial_disk_solid_mass_kg, "initialDiskSolidMassKg"),
        (input.formed_satellite_mass_kg, "formedSatelliteMassKg"),
        (input.ring_reservoir_mass_kg, "ringReservoirMassKg"),
        (input.remaining_disk_solid_mass_kg, "remainingDiskSolidMassKg"),
    ] {
        non_negative(value, name)?;
    }
    let accounted = input.formed_satellite_mass_kg
        + input.ring_reservoir_mass_kg
        + input.remaining_disk_solid_mass_kg;
    let error = input.initial_disk_solid_mass_kg - accounted;
    if error.abs() > input.initial_disk_solid_mass_kg.max(1.0) * 1.0e-9 {
        return Err(format!(
            "Circumplanetary small-body ledger does not close for '{}': residual={error:.6e} kg.",
            input.parent_id
        ));
    }
    if input.ring_reservoir_mass_kg > 0.0
        && input.fluid_roche_limit_m <= input.parent_radius_m
    {
        return Err("A non-zero ring reservoir requires a Roche limit outside the parent radius.".into());
    }
    if input.remaining_disk_solid_mass_kg > 0.0
        && input.stable_outer_radius_m <= input.fluid_roche_limit_m
    {
        return Err("A non-zero debris belt requires stable space outside the Roche limit.".into());
    }

    let mut reservoirs = Vec::with_capacity(2);
    // The current input ledger resolves one aggregate ring population. Additional
    // rings can be appended independently when a physical radial-gap model exists.
    if let Some(ring) = build_reservoir(
        format!("{}-ring-01", input.parent_id),
        "ring",
        input.parent_radius_m * 1.02,
        input.fluid_roche_limit_m,
        input.ring_reservoir_mass_kg,
        input.bulk_density_kg_m3,
        &input.material_regime,
        &RING_DIAMETER_RANGES_M,
        0.5e-6,
        1.0e3,
    )? {
        reservoirs.push(ring);
    }
    // Unaccreted circularized solids remain outside the Roche limit and inside the
    // first-order stable circumplanetary boundary.
    if let Some(belt) = build_reservoir(
        format!("{}-debris-belt-01", input.parent_id),
        "debris_belt",
        input.fluid_roche_limit_m,
        input.stable_outer_radius_m,
        input.remaining_disk_solid_mass_kg,
        input.bulk_density_kg_m3,
        &input.material_regime,
        &DEBRIS_DIAMETER_RANGES_M,
        0.5,
        50_000.0,
    )? {
        reservoirs.push(belt);
    }
    let total_expected_object_count = reservoirs.iter().map(|r| r.expected_object_count).sum();
    let total_retained_mass_kg = reservoirs.iter().map(|r| r.retained_mass_kg).sum();
    Ok(CircumplanetarySmallBodyPopulation {
        parent_id: input.parent_id.clone(),
        reservoirs,
        total_expected_object_count,
        total_retained_mass_kg,
        source_disk_mass_kg: input.initial_disk_solid_mass_kg,
        formed_satellite_mass_kg: input.formed_satellite_mass_kg,
        mass_conservation_error_kg: error,
        caveats: vec![
            "Reservoir counts are statistical expectations from an explicit differential size power law; individual particles are not spawned here.".into(),
            "Ring particles span diameters from 1 micrometre to 2 kilometres; circumplanetary debris bodies span 1 metre to 100 kilometres.".into(),
            "The current ledger resolves one aggregate ring and one outer debris belt; multiple independently resolved components require a physical radial-structure model.".into(),
            "The ring radial extent is approximated by the planetary surface-to-Roche region; detailed optical depth, self-gravity wakes, collisions and viscous spreading are not resolved.".into(),
            "The debris belt occupies the residual circularized solid reservoir between the Roche limit and the first-order stable Hill boundary; long-term N-body survival is not proven.".into(),
            "Uncircularized solids are excluded because they are handled separately by the 2D circumplanetary dust/accretion pipeline.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> CircumplanetarySmallBodyInput {
        CircumplanetarySmallBodyInput {
            parent_id: "giant-01".into(),
            parent_radius_m: 7.0e7,
            fluid_roche_limit_m: 1.8e8,
            stable_outer_radius_m: 1.2e9,
            bulk_density_kg_m3: 1800.0,
            material_regime: "icy-rock-mixed".into(),
            initial_disk_solid_mass_kg: 1.0e22,
            formed_satellite_mass_kg: 6.0e21,
            ring_reservoir_mass_kg: 1.0e21,
            remaining_disk_solid_mass_kg: 3.0e21,
        }
    }

    #[test]
    fn ring_and_debris_populations_are_independent_and_mass_conserving() {
        let result = build_circumplanetary_small_body_population(&input()).unwrap();
        assert_eq!(result.reservoirs.len(), 2);
        let ring = result.reservoirs.iter().find(|r| r.kind == "ring").unwrap();
        let debris = result.reservoirs.iter().find(|r| r.kind == "debris_belt").unwrap();
        assert_eq!(ring.diameter_size_ranges.len(), 10);
        assert_eq!(debris.diameter_size_ranges.len(), 10);
        for reservoir in &result.reservoirs {
            let binned_mass: f64 = reservoir.diameter_size_ranges.iter().map(|b| b.mass_kg).sum();
            assert!((binned_mass - reservoir.retained_mass_kg).abs()
                / reservoir.retained_mass_kg < 1.0e-10);
        }
        assert!(result.total_expected_object_count.is_finite());
        assert!(result.total_expected_object_count > 0.0);
        assert!((result.total_retained_mass_kg - 4.0e21).abs() < 1.0e10);
        assert!(result.mass_conservation_error_kg.abs() < 1.0e10);
    }

    #[test]
    fn zero_reservoirs_are_valid_without_fabricating_bodies() {
        let mut request = input();
        request.initial_disk_solid_mass_kg = request.formed_satellite_mass_kg;
        request.ring_reservoir_mass_kg = 0.0;
        request.remaining_disk_solid_mass_kg = 0.0;
        let result = build_circumplanetary_small_body_population(&request).unwrap();
        assert!(result.reservoirs.is_empty());
        assert_eq!(result.total_expected_object_count, 0.0);
        assert_eq!(result.total_retained_mass_kg, 0.0);
    }

    #[test]
    fn serialization_supports_multiple_independent_rings_and_belts() {
        let mut result = build_circumplanetary_small_body_population(&input()).unwrap();
        let mut second_ring = result.reservoirs.iter().find(|r| r.kind == "ring").unwrap().clone();
        second_ring.id = "giant-01-ring-02".into();
        second_ring.inner_radius_m = 2.2e8;
        second_ring.outer_radius_m = 2.8e8;
        result.reservoirs.push(second_ring);
        let encoded = serde_json::to_value(&result).unwrap();
        let reservoirs = encoded.get("reservoirs").and_then(serde_json::Value::as_array).unwrap();
        assert_eq!(reservoirs.len(), 3);
        assert_ne!(reservoirs[0]["id"], reservoirs[2]["id"]);
        assert!(encoded.get("ringReservoir").is_none());
        assert!(encoded.get("debrisBelt").is_none());
    }

    #[test]
    fn rejects_double_counted_or_unaccounted_solid_mass() {
        let mut request = input();
        request.remaining_disk_solid_mass_kg += 1.0e20;
        assert!(build_circumplanetary_small_body_population(&request).is_err());
    }
}
