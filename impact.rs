//! Reduced-order giant-impact mechanics and impact-debris satellite formation.
//! This is an explicit closure model, not an SPH or shock-hydrodynamics solver.
use serde::{Deserialize, Serialize};

const G: f64 = 6.67430e-11;
const DEFAULT_EJECTA_SPEED_FRACTION: f64 = 0.55;
const DEFAULT_SATELLITE_EFFICIENCY: f64 = 0.65;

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
        return Err(format!("{name} must be within [0, 1]."));
    }
    Ok(())
}
fn clamp(value: f64, low: f64, high: f64) -> f64 {
    value.max(low).min(high)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImpactBody {
    pub mass_kg: f64,
    pub radius_m: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantImpactInput {
    pub id: String,
    pub target: ImpactBody,
    pub impactor: ImpactBody,
    pub relative_speed_mps: f64,
    pub impact_parameter_fraction: f64,
    pub disruption_specific_energy_j_per_kg: f64,
    pub parent_semi_major_axis_m: f64,
    pub stellar_mass_kg: f64,
    pub debris_bulk_density_kg_m3: f64,
    pub ejecta_speed_fraction_of_escape: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "kebab-case")]
pub enum ImpactOutcomeKind {
    LowEnergyMerger,
    PartialDisruption,
    CatastrophicDisruption,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantImpactOutcome {
    pub id: String,
    pub total_mass_before_kg: f64,
    pub reduced_mass_kg: f64,
    pub mutual_escape_speed_mps: f64,
    pub impact_specific_energy_j_per_kg: f64,
    pub disruption_energy_ratio: f64,
    pub impact_angular_momentum_kg_m2_per_second: f64,
    pub remnant_mass_kg: f64,
    pub debris_mass_kg: f64,
    pub bound_debris_fraction: f64,
    pub unbound_debris_mass_kg: f64,
    pub specific_orbital_energy_j_per_kg: f64,
    pub specific_angular_momentum_m2_per_second: f64,
    pub circularization_radius_m: Option<f64>,
    pub outcome: ImpactOutcomeKind,
    pub model_fidelity: String,
    pub caveats: Vec<String>,
}

pub fn simulate_giant_impact(input: &GiantImpactInput) -> Result<GiantImpactOutcome, String> {
    if input.id.trim().is_empty() { return Err("id must not be empty.".into()); }
    positive(input.target.mass_kg, "target.massKg")?;
    positive(input.target.radius_m, "target.radiusM")?;
    positive(input.impactor.mass_kg, "impactor.massKg")?;
    positive(input.impactor.radius_m, "impactor.radiusM")?;
    positive(input.relative_speed_mps, "relativeSpeedMps")?;
    positive(input.disruption_specific_energy_j_per_kg, "disruptionSpecificEnergyJPerKg")?;
    positive(input.parent_semi_major_axis_m, "parentSemiMajorAxisM")?;
    positive(input.stellar_mass_kg, "stellarMassKg")?;
    positive(input.debris_bulk_density_kg_m3, "debrisBulkDensityKgM3")?;
    fraction(input.impact_parameter_fraction, "impactParameterFraction")?;
    let total = input.target.mass_kg + input.impactor.mass_kg;
    positive(total, "total impact mass")?;
    let reduced = input.target.mass_kg * input.impactor.mass_kg / total;
    let contact_radius = input.target.radius_m + input.impactor.radius_m;
    let escape_speed = (2.0 * G * total / contact_radius).sqrt();
    let specific_energy = 0.5 * reduced * input.relative_speed_mps.powi(2) / total;
    let ratio = specific_energy / input.disruption_specific_energy_j_per_kg;
    let debris_mass = total * clamp(0.015 + 0.28 * ratio, 0.0, 0.55);
    let remnant_mass = total - debris_mass;
    let ejecta_factor = input.ejecta_speed_fraction_of_escape.unwrap_or(DEFAULT_EJECTA_SPEED_FRACTION);
    non_negative(ejecta_factor, "ejectaSpeedFractionOfEscape")?;
    let ejecta_speed = ejecta_factor * escape_speed;
    let orbital_energy = 0.5 * ejecta_speed.powi(2)
        - G * remnant_mass / input.target.radius_m.max(input.impactor.radius_m);
    let bound_fraction = if orbital_energy < 0.0 {
        clamp(1.0 - (ejecta_speed / escape_speed).powi(2), 0.0, 1.0)
    } else { 0.0 };
    let angular_momentum = reduced * input.impact_parameter_fraction
        * contact_radius * input.relative_speed_mps;
    let specific_angular_momentum = if debris_mass > 0.0 {
        angular_momentum / debris_mass.max(1.0)
    } else { 0.0 };
    let circularization_radius = if remnant_mass > 0.0 && specific_angular_momentum > 0.0 {
        Some(specific_angular_momentum.powi(2) / (G * remnant_mass))
    } else { None };
    let outcome = if ratio < 0.1 { ImpactOutcomeKind::LowEnergyMerger }
        else if ratio < 1.0 { ImpactOutcomeKind::PartialDisruption }
        else { ImpactOutcomeKind::CatastrophicDisruption };
    Ok(GiantImpactOutcome {
        id: input.id.clone(), total_mass_before_kg: total, reduced_mass_kg: reduced,
        mutual_escape_speed_mps: escape_speed, impact_specific_energy_j_per_kg: specific_energy,
        disruption_energy_ratio: ratio, impact_angular_momentum_kg_m2_per_second: angular_momentum,
        remnant_mass_kg: remnant_mass, debris_mass_kg: debris_mass,
        bound_debris_fraction: bound_fraction, unbound_debris_mass_kg: debris_mass * (1.0-bound_fraction),
        specific_orbital_energy_j_per_kg: orbital_energy,
        specific_angular_momentum_m2_per_second: specific_angular_momentum,
        circularization_radius_m: circularization_radius, outcome,
        model_fidelity: "REDUCED_ORDER_NOT_SPH".into(),
        caveats: vec![
            "Collision kinematics, reduced mass, impact energy and impact angular momentum use supplied initial conditions.".into(),
            "Ejecta mass and velocity use a reduced-order closure; shock propagation, equation of state, melting, vaporization and fragment hydrodynamics are not solved.".into(),
            "Research-grade outcomes require SPH or a validated hydrocode before debris is passed downstream.".into(),
            "The model does not guarantee a satellite; zero satellites is a valid downstream result.".into(),
        ],
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImpactDebrisInput {
    pub id: String,
    pub parent_mass_kg: f64,
    pub parent_radius_m: f64,
    pub parent_semi_major_axis_m: f64,
    pub stellar_mass_kg: f64,
    pub satellite_bulk_density_kg_m3: f64,
    pub debris_mass_kg: f64,
    pub bound_debris_fraction: f64,
    pub specific_angular_momentum_m2_per_second: f64,
    pub specific_orbital_energy_j_per_kg: f64,
    pub satellite_accretion_efficiency: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImpactDebrisSatellite {
    pub id: String,
    pub mass_kg: f64,
    pub physical_radius_m: f64,
    pub semi_major_axis_m: f64,
    pub orbital_period_seconds: f64,
    pub specific_orbital_angular_momentum_m2_per_second: f64,
    pub origin: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ImpactDebrisSnapshot {
    pub id: String,
    pub hill_radius_m: f64,
    pub stable_outer_radius_m: f64,
    pub fluid_roche_limit_m: f64,
    pub circularization_radius_m: Option<f64>,
    pub initial_debris_mass_kg: f64,
    pub bound_debris_mass_kg: f64,
    pub unbound_debris_mass_kg: f64,
    pub reaccreted_mass_kg: f64,
    pub ring_mass_kg: f64,
    pub satellite_mass_kg: f64,
    pub residual_debris_mass_kg: f64,
    pub unstable_debris_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub satellite: Option<ImpactDebrisSatellite>,
    pub caveats: Vec<String>,
}

pub fn form_satellite_from_impact_debris(input: &ImpactDebrisInput) -> Result<ImpactDebrisSnapshot, String> {
    if input.id.trim().is_empty() { return Err("id must not be empty.".into()); }
    positive(input.parent_mass_kg, "parentMassKg")?;
    positive(input.parent_radius_m, "parentRadiusM")?;
    positive(input.parent_semi_major_axis_m, "parentSemiMajorAxisM")?;
    positive(input.stellar_mass_kg, "stellarMassKg")?;
    positive(input.satellite_bulk_density_kg_m3, "satelliteBulkDensityKgM3")?;
    non_negative(input.debris_mass_kg, "debrisMassKg")?;
    fraction(input.bound_debris_fraction, "boundDebrisFraction")?;
    positive(input.specific_angular_momentum_m2_per_second, "specificAngularMomentumM2PerSecond")?;
    if !input.specific_orbital_energy_j_per_kg.is_finite() {
        return Err("specificOrbitalEnergyJPerKg must be finite.".into());
    }
    let efficiency = input.satellite_accretion_efficiency.unwrap_or(DEFAULT_SATELLITE_EFFICIENCY);
    fraction(efficiency, "satelliteAccretionEfficiency")?;
    let parent_density = input.parent_mass_kg / ((4.0/3.0)*std::f64::consts::PI*input.parent_radius_m.powi(3));
    let hill = input.parent_semi_major_axis_m * (input.parent_mass_kg/(3.0*input.stellar_mass_kg)).cbrt();
    let stable_outer = 0.4 * hill;
    let roche = 2.44 * input.parent_radius_m * (parent_density/input.satellite_bulk_density_kg_m3).cbrt();
    let mu = G * input.parent_mass_kg;
    let mut bound = 0.0;
    let mut unbound = input.debris_mass_kg;
    let mut reaccreted = 0.0;
    let mut ring = 0.0;
    let mut satellite_mass = 0.0;
    let mut residual = 0.0;
    let mut unstable = 0.0;
    let mut circularization = None;
    let mut satellite = None;
    if input.specific_orbital_energy_j_per_kg < 0.0 {
        bound = input.debris_mass_kg * input.bound_debris_fraction;
        unbound = input.debris_mass_kg - bound;
        let radius = input.specific_angular_momentum_m2_per_second.powi(2) / mu;
        circularization = Some(radius);
        if radius <= input.parent_radius_m {
            reaccreted = bound;
        } else if radius < roche {
            ring = bound;
        } else if radius <= stable_outer {
            satellite_mass = bound * efficiency;
            residual = bound - satellite_mass;
            if satellite_mass > 0.0 {
                let physical_radius = (3.0*satellite_mass/(4.0*std::f64::consts::PI*input.satellite_bulk_density_kg_m3)).cbrt();
                satellite = Some(ImpactDebrisSatellite {
                    id: format!("{}-impact-moon", input.id), mass_kg: satellite_mass,
                    physical_radius_m: physical_radius, semi_major_axis_m: radius,
                    orbital_period_seconds: 2.0*std::f64::consts::PI*(radius.powi(3)/mu).sqrt(),
                    specific_orbital_angular_momentum_m2_per_second: input.specific_angular_momentum_m2_per_second,
                    origin: "giant-impact-debris".into(),
                });
            }
        } else { unstable = bound; }
    }
    let accounted = unbound + reaccreted + ring + satellite_mass + residual + unstable;
    Ok(ImpactDebrisSnapshot {
        id: input.id.clone(), hill_radius_m: hill, stable_outer_radius_m: stable_outer,
        fluid_roche_limit_m: roche, circularization_radius_m: circularization,
        initial_debris_mass_kg: input.debris_mass_kg, bound_debris_mass_kg: bound,
        unbound_debris_mass_kg: unbound, reaccreted_mass_kg: reaccreted, ring_mass_kg: ring,
        satellite_mass_kg: satellite_mass, residual_debris_mass_kg: residual,
        unstable_debris_mass_kg: unstable, mass_conservation_error_kg: input.debris_mass_kg-accounted,
        satellite, caveats: vec![
            "Impact hydrodynamics and ejecta reaccretion are not solved; debris properties are supplied by an upstream impact model.".into(),
            "One mean specific energy and angular momentum represent the debris; a distribution of circularization radii is not resolved.".into(),
            "The fluid Roche limit and 0.4-Hill boundary are first-order circular-orbit criteria; inclination, eccentricity, oblateness and stellar perturbations are omitted.".into(),
            "Satellite growth uses one accretion-efficiency parameter; debris collisions, fragmentation and long-term tides are deferred.".into(),
        ],
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct GiantImpactSatelliteResult {
    pub impact: GiantImpactOutcome,
    pub satellite_formation: ImpactDebrisSnapshot,
}

pub fn simulate_giant_impact_and_satellite(input: &GiantImpactInput) -> Result<GiantImpactSatelliteResult, String> {
    let impact = simulate_giant_impact(input)?;
    let combined_volume = (4.0/3.0)*std::f64::consts::PI
        *(input.target.radius_m.powi(3)+input.impactor.radius_m.powi(3));
    let remnant_radius = (3.0*combined_volume*impact.remnant_mass_kg
        /(4.0*std::f64::consts::PI*impact.total_mass_before_kg)).cbrt();
    let debris = ImpactDebrisInput {
        id: input.id.clone(), parent_mass_kg: impact.remnant_mass_kg, parent_radius_m: remnant_radius,
        parent_semi_major_axis_m: input.parent_semi_major_axis_m, stellar_mass_kg: input.stellar_mass_kg,
        satellite_bulk_density_kg_m3: input.debris_bulk_density_kg_m3,
        debris_mass_kg: impact.debris_mass_kg, bound_debris_fraction: impact.bound_debris_fraction,
        specific_angular_momentum_m2_per_second: impact.specific_angular_momentum_m2_per_second.max(1e-12),
        specific_orbital_energy_j_per_kg: impact.specific_orbital_energy_j_per_kg,
        satellite_accretion_efficiency: None,
    };
    let satellite_formation = form_satellite_from_impact_debris(&debris)?;
    Ok(GiantImpactSatelliteResult { impact, satellite_formation })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn impact() -> GiantImpactInput {
        GiantImpactInput {
            id: "test-impact".into(),
            target: ImpactBody { mass_kg: 5.9722e24, radius_m: 6.371e6 },
            impactor: ImpactBody { mass_kg: 7.35e22, radius_m: 1.737e6 },
            relative_speed_mps: 11_000.0, impact_parameter_fraction: 0.7,
            disruption_specific_energy_j_per_kg: 2.0e6,
            parent_semi_major_axis_m: 1.495978707e11, stellar_mass_kg: 1.98847e30,
            debris_bulk_density_kg_m3: 3000.0, ejecta_speed_fraction_of_escape: Some(0.3),
        }
    }
    #[test]
    fn impact_mass_ledger_closes_and_outcome_is_finite() {
        let result = simulate_giant_impact(&impact()).unwrap();
        assert!((result.total_mass_before_kg-result.remnant_mass_kg-result.debris_mass_kg).abs() < 1e10);
        assert!(result.mutual_escape_speed_mps.is_finite());
        assert!((0.0..=1.0).contains(&result.bound_debris_fraction));
    }
    #[test]
    fn bound_debris_is_partitioned_without_mass_creation() {
        let input = ImpactDebrisInput {
            id: "debris-test".into(), parent_mass_kg: 5.9722e24, parent_radius_m: 6.371e6,
            parent_semi_major_axis_m: 1.495978707e11, stellar_mass_kg: 1.98847e30,
            satellite_bulk_density_kg_m3: 3000.0, debris_mass_kg: 1e20,
            bound_debris_fraction: 0.7, specific_angular_momentum_m2_per_second: 1.2e11,
            specific_orbital_energy_j_per_kg: -1e6, satellite_accretion_efficiency: Some(0.65),
        };
        let result = form_satellite_from_impact_debris(&input).unwrap();
        assert!(result.mass_conservation_error_kg.abs() <= 1e5);
        assert!((result.bound_debris_mass_kg+result.unbound_debris_mass_kg-input.debris_mass_kg).abs() < 1e5);
    }
    #[test]
    fn unbound_debris_never_creates_a_satellite() {
        let mut input = ImpactDebrisInput {
            id: "unbound-test".into(), parent_mass_kg: 5.9722e24, parent_radius_m: 6.371e6,
            parent_semi_major_axis_m: 1.495978707e11, stellar_mass_kg: 1.98847e30,
            satellite_bulk_density_kg_m3: 3000.0, debris_mass_kg: 1e20,
            bound_debris_fraction: 1.0, specific_angular_momentum_m2_per_second: 1.2e11,
            specific_orbital_energy_j_per_kg: 1e6, satellite_accretion_efficiency: None,
        };
        input.bound_debris_fraction = 1.0;
        let result = form_satellite_from_impact_debris(&input).unwrap();
        assert!(result.satellite.is_none());
        assert_eq!(result.unbound_debris_mass_kg, input.debris_mass_kg);
    }
    #[test]
    fn invalid_impact_inputs_are_rejected() {
        let mut input = impact();
        input.impact_parameter_fraction = 1.1;
        assert!(simulate_giant_impact(&input).is_err());
    }
    #[test]
    fn coupled_impact_and_satellite_path_preserves_debris_ledger() {
        let result = simulate_giant_impact_and_satellite(&impact()).unwrap();
        assert!(result.satellite_formation.mass_conservation_error_kg.abs()
            <= result.satellite_formation.initial_debris_mass_kg.max(1.0)*1e-12);
    }
}
