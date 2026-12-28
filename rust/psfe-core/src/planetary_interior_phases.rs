//! Generation-time pressure/temperature phase screening for differentiated planetary interiors.
//!
//! Boundaries are intentionally reduced-order, Earth-like reference envelopes.
//! They are not a mineral thermodynamic database or a self-consistent EOS.
use serde::{Deserialize, Serialize};
use crate::planetary_physics::{InteriorLayerKind, InteriorRadialSample, InteriorModelSnapshot};

const GIGAPASCAL: f64 = 1.0e9;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum InteriorPhaseKind {
    SolidIronAlloy,
    LiquidIronAlloy,
    OlivinePyroxeneAssemblage,
    WadsleyiteBearingAssemblage,
    RingwooditeBearingAssemblage,
    BridgmaniteFerropericlaseAssemblage,
    PostPerovskiteBearingAssemblage,
    LowPressureWaterIce,
    LiquidWater,
    HighPressureWaterIceVi,
    HighPressureWaterIceVii,
    SuperionicWater,
    DenseVolatileFluid,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InteriorPhaseSample {
    pub radius_m: f64,
    pub layer: InteriorLayerKind,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub reference_density_kg_m3: f64,
    pub phase_density_multiplier: f64,
    pub phase_adjusted_density_kg_m3: f64,
    pub dominant_phase: InteriorPhaseKind,
    pub transition_margin_pa: Option<f64>,
    pub confidence: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlanetaryInteriorPhaseProfile {
    pub body_id: String,
    pub samples: Vec<InteriorPhaseSample>,
    pub phase_counts: Vec<InteriorPhaseCount>,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InteriorPhaseCount {
    pub phase: InteriorPhaseKind,
    pub sample_count: usize,
}

fn validate_sample(sample: &InteriorRadialSample) -> Result<(), String> {
    for (value, name) in [
        (sample.radius_m, "radiusM"),
        (sample.density_kg_m3, "densityKgM3"),
        (sample.temperature_k, "temperatureK"),
    ] {
        if !value.is_finite() || value <= 0.0 {
            return Err(format!("Interior profile {name} must be finite and positive."));
        }
    }
    if !sample.pressure_pa.is_finite() || sample.pressure_pa < 0.0 {
        return Err("Interior profile pressurePa must be finite and non-negative.".into());
    }
    Ok(())
}

fn silicate_phase(pressure: f64, temperature: f64) -> (InteriorPhaseKind, f64, f64) {
    // Approximate pressure boundaries shift with temperature. The slopes are
    // broad game-scale Clapeyron-style corrections, not calibrated phase curves.
    let wadsleyite = (13.5 * GIGAPASCAL + 2.5e6 * (temperature - 1600.0)).max(1.0);
    let ringwoodite = (18.0 * GIGAPASCAL + 2.0e6 * (temperature - 1800.0)).max(wadsleyite + 1.0);
    let bridgmanite = (23.5 * GIGAPASCAL + 3.0e6 * (temperature - 2000.0)).max(ringwoodite + 1.0);
    let post_perovskite = (125.0 * GIGAPASCAL + 3.0e6 * (temperature - 2500.0)).max(bridgmanite + 1.0);

    if pressure < wadsleyite {
        (InteriorPhaseKind::OlivinePyroxeneAssemblage, 1.0, wadsleyite - pressure)
    } else if pressure < ringwoodite {
        (InteriorPhaseKind::WadsleyiteBearingAssemblage, 1.035, ringwoodite - pressure)
    } else if pressure < bridgmanite {
        (InteriorPhaseKind::RingwooditeBearingAssemblage, 1.07, bridgmanite - pressure)
    } else if pressure < post_perovskite {
        (InteriorPhaseKind::BridgmaniteFerropericlaseAssemblage, 1.13, post_perovskite - pressure)
    } else {
        (InteriorPhaseKind::PostPerovskiteBearingAssemblage, 1.16, pressure - post_perovskite)
    }
}

/// Resolve the reduced-order silicate phase and its first-order density correction.
pub fn evaluate_silicate_mantle_phase(
    pressure_pa: f64,
    temperature_k: f64,
) -> (InteriorPhaseKind, f64, f64) {
    silicate_phase(pressure_pa, temperature_k)
}

fn volatile_phase(pressure: f64, temperature: f64) -> (InteriorPhaseKind, f64, Option<f64>) {
    const WATER_TRIPLE_POINT_PRESSURE_PA: f64 = 611.657;
    const WATER_TRIPLE_POINT_TEMPERATURE_K: f64 = 273.16;
    const WATER_CRITICAL_TEMPERATURE_K: f64 = 647.096;
    let p_gpa = pressure / GIGAPASCAL;
    let melting_temperature_k = if p_gpa < 0.6 {
        WATER_TRIPLE_POINT_TEMPERATURE_K
    } else if p_gpa < 2.1 {
        WATER_TRIPLE_POINT_TEMPERATURE_K
            + (p_gpa - 0.6) * (355.0 - WATER_TRIPLE_POINT_TEMPERATURE_K) / 1.5
    } else {
        355.0 + (p_gpa - 2.1) * 18.0
    };

    if p_gpa >= 50.0 && temperature >= 1500.0 {
        (InteriorPhaseKind::SuperionicWater, 1.30, Some(pressure - 50.0 * GIGAPASCAL))
    } else if pressure >= WATER_TRIPLE_POINT_PRESSURE_PA
        && temperature >= melting_temperature_k
        && temperature < WATER_CRITICAL_TEMPERATURE_K
    {
        // Reduced-order liquid-water screening; detailed water free-energy surfaces
        // and tidal heating are intentionally not inferred by this phase classifier.
        (InteriorPhaseKind::LiquidWater, 0.97, Some(pressure - WATER_TRIPLE_POINT_PRESSURE_PA))
    } else if p_gpa >= 2.1 && temperature < 1500.0 {
        (InteriorPhaseKind::HighPressureWaterIceVii, 1.25, Some(pressure - 2.1 * GIGAPASCAL))
    } else if p_gpa >= 0.6 && temperature < 1000.0 {
        (InteriorPhaseKind::HighPressureWaterIceVi, 1.15, Some(pressure - 0.6 * GIGAPASCAL))
    } else if temperature >= 1000.0 {
        (InteriorPhaseKind::DenseVolatileFluid, 0.95, None)
    } else {
        (InteriorPhaseKind::LowPressureWaterIce, 1.0, Some(0.6 * GIGAPASCAL - pressure))
    }
}

fn resolve_sample(sample: &InteriorRadialSample) -> InteriorPhaseSample {
    let (phase, multiplier, margin, confidence) = match &sample.layer {
        InteriorLayerKind::IronCore => {
            // Pure-iron melting curve proxy; alloying shifts the true boundary.
            let melting_temperature = 1811.0 + 1.0e-8 * sample.pressure_pa;
            if sample.temperature_k >= melting_temperature {
                (InteriorPhaseKind::LiquidIronAlloy, 0.985, sample.temperature_k - melting_temperature, "low")
            } else {
                (InteriorPhaseKind::SolidIronAlloy, 1.0, melting_temperature - sample.temperature_k, "low")
            }
        }
        InteriorLayerKind::SilicateMantle => {
            let (phase, multiplier, margin) = silicate_phase(sample.pressure_pa, sample.temperature_k);
            (phase, multiplier, margin, "approximate")
        }
        InteriorLayerKind::VolatileRichLayer => {
            let (phase, multiplier, margin) = volatile_phase(sample.pressure_pa, sample.temperature_k);
            (phase, multiplier, margin.unwrap_or(0.0), "approximate")
        }
    };
    InteriorPhaseSample {
        radius_m: sample.radius_m,
        layer: sample.layer.clone(),
        pressure_pa: sample.pressure_pa,
        temperature_k: sample.temperature_k,
        reference_density_kg_m3: sample.density_kg_m3,
        phase_density_multiplier: multiplier,
        phase_adjusted_density_kg_m3: sample.density_kg_m3 * multiplier,
        dominant_phase: phase,
        transition_margin_pa: Some(margin),
        confidence: confidence.into(),
    }
}

/// Resolve an immutable phase/density diagnostic profile during PSFE generation.
pub fn resolve_planetary_interior_phase_profile(
    interior: &InteriorModelSnapshot,
) -> Result<PlanetaryInteriorPhaseProfile, String> {
    if interior.id.trim().is_empty() {
        return Err("Interior phase profile body ID must not be empty.".into());
    }
    if interior.radial_profile.is_empty() {
        return Err("Interior phase profile requires at least one radial sample.".into());
    }
    for sample in &interior.radial_profile {
        validate_sample(sample)?;
    }
    if !interior.radial_profile.windows(2).all(|pair| pair[0].radius_m < pair[1].radius_m) {
        return Err("Interior radial samples must be ordered from centre to surface.".into());
    }

    let samples: Vec<_> = interior.radial_profile.iter().map(resolve_sample).collect();
    let mut counts = std::collections::BTreeMap::<InteriorPhaseKind, usize>::new();
    for sample in &samples {
        *counts.entry(sample.dominant_phase).or_insert(0) += 1;
    }
    let phase_counts = counts.into_iter().map(|(phase, sample_count)| InteriorPhaseCount {
        phase, sample_count,
    }).collect();

    Ok(PlanetaryInteriorPhaseProfile {
        body_id: interior.id.clone(),
        samples,
        phase_counts,
        caveats: vec![
            "Silicate boundaries are approximate Earth-like pressure-temperature envelopes; composition, water content and iron fraction shift real phase curves.".into(),
            "Iron solid/liquid assignment uses a pure-iron melting proxy; alloy composition and latent-heat equilibrium are not solved.".into(),
            "Water-ice VI/VII and superionic thresholds are broad screening criteria, not a water phase diagram.".into(),
            "Phase density multipliers are first-order corrections applied by the generation-time silicate-mantle solver; they are not calibrated mineral free-energy jumps.".into(),
            "This is a static generation-time profile; no interior phase evolution is run during gameplay.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(layer: InteriorLayerKind, pressure_gpa: f64, temperature_k: f64) -> InteriorRadialSample {
        InteriorRadialSample {
            radius_m: 1.0e6,
            enclosed_mass_kg: 1.0e23,
            density_kg_m3: 4000.0,
            pressure_pa: pressure_gpa * GIGAPASCAL,
            temperature_k,
            layer,
        }
    }

    #[test]
    fn silicate_mantle_resolves_pressure_dependent_phase_sequence() {
        let phases = [0.0, 15.0, 20.0, 50.0, 140.0].map(|p| {
            resolve_sample(&sample(InteriorLayerKind::SilicateMantle, p, 2000.0)).dominant_phase
        });
        assert_eq!(phases, [
            InteriorPhaseKind::OlivinePyroxeneAssemblage,
            InteriorPhaseKind::WadsleyiteBearingAssemblage,
            InteriorPhaseKind::RingwooditeBearingAssemblage,
            InteriorPhaseKind::BridgmaniteFerropericlaseAssemblage,
            InteriorPhaseKind::PostPerovskiteBearingAssemblage,
        ]);
    }

    #[test]
    fn volatile_layer_resolves_high_pressure_water_states() {
        assert_eq!(resolve_sample(&sample(InteriorLayerKind::VolatileRichLayer, 1.0, 280.0)).dominant_phase,
            InteriorPhaseKind::HighPressureWaterIceVi);
        assert_eq!(resolve_sample(&sample(InteriorLayerKind::VolatileRichLayer, 10.0, 300.0)).dominant_phase,
            InteriorPhaseKind::HighPressureWaterIceVii);
        assert_eq!(resolve_sample(&sample(InteriorLayerKind::VolatileRichLayer, 60.0, 2000.0)).dominant_phase,
            InteriorPhaseKind::SuperionicWater);
        assert_eq!(resolve_sample(&sample(InteriorLayerKind::VolatileRichLayer, 3.0, 2000.0)).dominant_phase,
            InteriorPhaseKind::DenseVolatileFluid);
    }

    #[test]
    fn volatile_phase_screen_distinguishes_ice_and_liquid_water() {
        assert_eq!(
            resolve_sample(&sample(InteriorLayerKind::VolatileRichLayer, 0.01, 300.0)).dominant_phase,
            InteriorPhaseKind::LiquidWater,
        );
        assert_eq!(
            resolve_sample(&sample(InteriorLayerKind::VolatileRichLayer, 0.01, 200.0)).dominant_phase,
            InteriorPhaseKind::LowPressureWaterIce,
        );
        assert_eq!(
            resolve_sample(&sample(InteriorLayerKind::VolatileRichLayer, 1.0, 280.0)).dominant_phase,
            InteriorPhaseKind::HighPressureWaterIceVi,
        );
        assert_eq!(
            resolve_sample(&sample(InteriorLayerKind::VolatileRichLayer, 1.0, 310.0)).dominant_phase,
            InteriorPhaseKind::LiquidWater,
        );
    }

    #[test]
    fn phase_density_adjustment_is_finite_and_positive() {
        let result = resolve_sample(&sample(InteriorLayerKind::SilicateMantle, 30.0, 2000.0));
        assert!(result.phase_adjusted_density_kg_m3.is_finite());
        assert!(result.phase_adjusted_density_kg_m3 > result.reference_density_kg_m3);
    }

    #[test]
    fn iron_phase_proxy_distinguishes_solid_and_liquid_states() {
        assert_eq!(resolve_sample(&sample(InteriorLayerKind::IronCore, 100.0, 2500.0)).dominant_phase,
            InteriorPhaseKind::SolidIronAlloy);
        assert_eq!(resolve_sample(&sample(InteriorLayerKind::IronCore, 100.0, 5000.0)).dominant_phase,
            InteriorPhaseKind::LiquidIronAlloy);
    }

    #[test]
    fn invalid_or_unsorted_radial_profiles_are_rejected() {
        let profile = InteriorModelSnapshot {
            id: "test".into(), total_mass_kg: 1.0e24, solid_mass_kg: 1.0e24,
            gas_envelope_mass_kg: 0.0, physical_radius_m: 1.0e6, bulk_density_kg_m3: 1000.0,
            surface_pressure_pa: 0.0, central_pressure_pa: 1.0e10, central_temperature_k: 2000.0, layers: Vec::new(),
            radial_profile: vec![sample(InteriorLayerKind::SilicateMantle, 20.0, 2000.0),
                sample(InteriorLayerKind::IronCore, 10.0, 1000.0)],
            mass_conservation_error_kg: 0.0, compression_iterations: 1, caveats: Vec::new(),
        };
        assert!(resolve_planetary_interior_phase_profile(&profile).is_err());
    }
}
