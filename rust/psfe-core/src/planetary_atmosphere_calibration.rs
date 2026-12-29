//! Composition-resolved, hydrostatic grey-atmosphere calibration for static PSFE passports.
//! Uses pressure broadening, cloud-particle extinction and a dry-adiabatic envelope.
//! This is a calibrated broadband closure, not a line-by-line climate code.
use serde::{Deserialize, Serialize};
use crate::planetary_atmosphere::{AtmosphericConstituent, AtmosphericConstituentFraction};

const G: f64 = 6.67430e-11;
const R_UNIVERSAL: f64 = 8.314462618;
const SIGMA: f64 = 5.670374419e-8;
const DEFAULT_LAYERS: usize = 16;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericCalibrationInput {
    pub body_id: String,
    pub body_mass_kg: f64,
    pub body_radius_m: f64,
    pub atmosphere_mass_kg: f64,
    pub equilibrium_temperature_k: f64,
    pub surface_boundary_available: bool,
    pub composition: Vec<AtmosphericConstituentFraction>,
    pub cloud_condensate_mass_fraction: Option<f64>,
    pub cloud_particle_radius_m: Option<f64>,
    pub cloud_particle_density_kg_m3: Option<f64>,
    pub layer_count: Option<usize>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericCalibrationLayer {
    pub index: usize,
    pub top_pressure_pa: f64,
    pub bottom_pressure_pa: f64,
    pub top_temperature_k: f64,
    pub bottom_temperature_k: f64,
    pub top_altitude_m: f64,
    pub bottom_altitude_m: f64,
    pub mean_density_kg_m3: f64,
    pub scale_height_m: f64,
    pub mean_molecular_mass_kg_per_mol: f64,
    pub radiative_optical_depth: f64,
    pub convective_adjustment_applied: bool,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct AtmosphericCalibrationSnapshot {
    pub body_id: String,
    pub atmosphere_present: bool,
    pub pressure_boundary_is_reference: bool,
    pub surface_pressure_pa: f64,
    pub surface_gravity_m_s2: f64,
    pub atmospheric_column_mass_kg_m2: f64,
    pub mean_molecular_mass_kg_per_mol: f64,
    pub dry_adiabatic_exponent: f64,
    pub gas_optical_depth: f64,
    pub cloud_optical_depth: f64,
    pub collision_induced_optical_depth: f64,
    pub total_optical_depth: f64,
    pub pressure_broadening_factor: f64,
    pub equilibrium_temperature_k: f64,
    pub estimated_surface_temperature_k: Option<f64>,
    pub outgoing_effective_flux_w_m2: f64,
    pub layers: Vec<AtmosphericCalibrationLayer>,
    pub mass_closure_error_kg: f64,
    pub caveats: Vec<String>,
}
fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 { return Err(format!("{name} must be finite and positive.")); }
    Ok(())
}
fn non_negative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 { return Err(format!("{name} must be finite and non-negative.")); }
    Ok(())
}
fn fraction(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) { return Err(format!("{name} must be in [0, 1].")); }
    Ok(())
}
fn species_cp(species: AtmosphericConstituent) -> f64 {
    match species {
        AtmosphericConstituent::Hydrogen => 14_300.0, AtmosphericConstituent::Helium => 5_193.0,
        AtmosphericConstituent::WaterVapour => 1_850.0, AtmosphericConstituent::CarbonDioxide => 850.0,
        AtmosphericConstituent::Nitrogen => 1_040.0, AtmosphericConstituent::Oxygen => 918.0,
        AtmosphericConstituent::CarbonMonoxide => 1_040.0, AtmosphericConstituent::Methane => 2_220.0,
        AtmosphericConstituent::Ammonia => 2_060.0, AtmosphericConstituent::SulfurDioxide => 640.0,
        AtmosphericConstituent::Argon => 520.0, AtmosphericConstituent::Neon => 1_030.0,
        AtmosphericConstituent::Ozone => 800.0, AtmosphericConstituent::HydrogenSulfide => 1_000.0,
        AtmosphericConstituent::OrganicHazes => 1_000.0, AtmosphericConstituent::MineralAerosols => 800.0,
    }
}
fn grey_mass_opacity(species: AtmosphericConstituent) -> f64 {
    match species {
        AtmosphericConstituent::Hydrogen | AtmosphericConstituent::Helium => 2.0e-4,
        AtmosphericConstituent::WaterVapour => 1.0e-1,
        AtmosphericConstituent::CarbonDioxide => 8.0e-2,
        AtmosphericConstituent::Nitrogen | AtmosphericConstituent::Oxygen
            | AtmosphericConstituent::Argon | AtmosphericConstituent::Neon => 2.0e-5,
        AtmosphericConstituent::CarbonMonoxide => 3.0e-2,
        AtmosphericConstituent::Methane => 1.2e-1,
        AtmosphericConstituent::Ammonia => 1.0e-1,
        AtmosphericConstituent::SulfurDioxide => 1.5e-1,
        AtmosphericConstituent::HydrogenSulfide => 1.0e-1,
        AtmosphericConstituent::Ozone => 1.5e-1,
        AtmosphericConstituent::OrganicHazes => 2.0e-1,
        AtmosphericConstituent::MineralAerosols => 5.0e-2,
    }
}
pub fn calibrate_atmosphere(input: &AtmosphericCalibrationInput) -> Result<AtmosphericCalibrationSnapshot, String> {
    if input.body_id.trim().is_empty() { return Err("bodyId must not be empty.".into()); }
    positive(input.body_mass_kg, "bodyMassKg")?;
    positive(input.body_radius_m, "bodyRadiusM")?;
    non_negative(input.atmosphere_mass_kg, "atmosphereMassKg")?;
    positive(input.equilibrium_temperature_k, "equilibriumTemperatureK")?;
    let cloud_fraction = input.cloud_condensate_mass_fraction.unwrap_or(0.0);
    fraction(cloud_fraction, "cloudCondensateMassFraction")?;
    let cloud_radius = input.cloud_particle_radius_m.unwrap_or(1.0e-5);
    let cloud_density = input.cloud_particle_density_kg_m3.unwrap_or(1_000.0);
    positive(cloud_radius, "cloudParticleRadiusM")?;
    positive(cloud_density, "cloudParticleDensityKgM3")?;
    let layer_count = input.layer_count.unwrap_or(DEFAULT_LAYERS);
    if !(4..=64).contains(&layer_count) { return Err("layerCount must be in 4..=64.".into()); }

    let gravity = G * input.body_mass_kg / input.body_radius_m.powi(2);
    let area = 4.0 * std::f64::consts::PI * input.body_radius_m.powi(2);
    let pressure_boundary_is_reference = !input.surface_boundary_available && input.atmosphere_mass_kg > 0.0;
    let pressure = if input.atmosphere_mass_kg > 0.0 {
        if pressure_boundary_is_reference { 1.0e5 } else { input.atmosphere_mass_kg * gravity / area }
    } else { 0.0 };
    if input.atmosphere_mass_kg == 0.0 || pressure < 1.0 {
        if input.atmosphere_mass_kg == 0.0 && !input.composition.is_empty() {
            return Err("An airless body cannot have atmospheric composition entries.".into());
        }
        return Ok(AtmosphericCalibrationSnapshot {
            body_id: input.body_id.clone(), atmosphere_present: false, pressure_boundary_is_reference, surface_pressure_pa: pressure,
            surface_gravity_m_s2: gravity, atmospheric_column_mass_kg_m2: if gravity > 0.0 { pressure / gravity } else { 0.0 },
            mean_molecular_mass_kg_per_mol: 0.0, dry_adiabatic_exponent: 0.0,
            gas_optical_depth: 0.0, cloud_optical_depth: 0.0, collision_induced_optical_depth: 0.0, total_optical_depth: 0.0,
            pressure_broadening_factor: 1.0, equilibrium_temperature_k: input.equilibrium_temperature_k,
            estimated_surface_temperature_k: if input.surface_boundary_available { Some(input.equilibrium_temperature_k) } else { None },
            outgoing_effective_flux_w_m2: SIGMA * input.equilibrium_temperature_k.powi(4),
            layers: Vec::new(), mass_closure_error_kg: 0.0,
            caveats: vec!["Airless or trace-atmosphere body: below 1 Pa, residual gas is retained in the mass/pressure ledger but omitted from the resolved thermal profile.".into()],
        });
    }
    if input.composition.is_empty() { return Err("A non-zero atmosphere requires explicit constituent fractions.".into()); }
    if !pressure.is_finite() || pressure <= 0.0 { return Err("Derived surface pressure is non-finite or non-positive.".into()); }

    let mut seen = std::collections::BTreeSet::new();
    let mut fraction_sum = 0.0;
    let mut inverse_molar_mass = 0.0;
    let mut cp = 0.0;
    let mut mass_opacity = 0.0;
    for item in &input.composition {
        if !seen.insert(item.constituent) { return Err("Atmospheric composition contains duplicate constituents.".into()); }
        fraction(item.mass_fraction, "composition.massFraction")?;
        fraction_sum += item.mass_fraction;
        inverse_molar_mass += item.mass_fraction / item.constituent.molar_mass_kg_per_mol();
        cp += item.mass_fraction * species_cp(item.constituent);
        mass_opacity += item.mass_fraction * grey_mass_opacity(item.constituent);
    }
    if (fraction_sum - 1.0).abs() > 1.0e-6 || inverse_molar_mass <= 0.0 || cp <= 0.0 {
        return Err("Atmospheric constituent mass fractions must sum to one and contain positive gas mass.".into());
    }
    let mean_molar_mass = 1.0 / inverse_molar_mass;
    let specific_gas_constant = R_UNIVERSAL / mean_molar_mass;
    let adiabatic_exponent = (specific_gas_constant / cp).clamp(0.02, 0.5);
    let column_mass = pressure / gravity;
    let pressure_broadening = (pressure / 1.0e5).max(0.01).powf(0.15).clamp(0.5, 4.0);
    let raw_gas_depth = column_mass * mass_opacity * 0.125 * pressure_broadening;
    let gas_depth = raw_gas_depth.ln_1p().clamp(0.0, 20.0);
    // Spherical-particle extinction: tau = 3 Q_ext Sigma / (4 rho r), Q_ext≈2.
    let cloud_column_mass = column_mass * cloud_fraction;
    let raw_cloud_depth = 1.5 * cloud_column_mass / (cloud_density * cloud_radius);
    let cloud_depth = raw_cloud_depth.ln_1p().clamp(0.0, 20.0);
    let co2_fraction = input.composition.iter()
        .find(|item| item.constituent == AtmosphericConstituent::CarbonDioxide)
        .map(|item| item.mass_fraction).unwrap_or(0.0);
    let hhe_fraction = input.composition.iter()
        .filter(|item| matches!(item.constituent, AtmosphericConstituent::Hydrogen | AtmosphericConstituent::Helium))
        .map(|item| item.mass_fraction).sum::<f64>();
    // CIA mass opacity is approximately proportional to local gas density.
    // Integrating it through a hydrostatic column therefore adds one pressure
    // factor to the column mass (P/g), giving a leading P^2 rather than P^3
    // dependence at fixed temperature. The coefficients remain reduced-order
    // broadband calibrations, not a spectroscopic CIA table. The CO2
    // coefficient is normalized to preserve the previous Venus-reference
    // optical depth at its ~90-bar column while removing the extra pressure
    // power; this keeps the reference calibration stable without retaining P^3.
    let pressure_ratio = pressure / 1.0e5;
    let collision_induced_depth = (column_mass
        * (1.35e-6 * co2_fraction.powi(2) + 2.0e-10 * hhe_fraction.powi(2))
        * pressure_ratio).clamp(0.0, 200.0);
    let total_depth = (gas_depth + cloud_depth + collision_induced_depth).clamp(0.0, 220.0);
    let surface_temperature = if input.surface_boundary_available {
        Some(input.equilibrium_temperature_k * (1.0 + 0.75 * total_depth).powf(0.25))
    } else { None };
    let lower_boundary_temperature = surface_temperature.unwrap_or(input.equilibrium_temperature_k);

    let mut layers = Vec::with_capacity(layer_count);
    let mut altitude = 0.0;
    let mut spherical_hydrostatic_fallback_used = false;
    for index in 0..layer_count {
        let bottom_fraction = 10.0_f64.powf(-6.0 * index as f64 / layer_count as f64);
        let top_fraction = 10.0_f64.powf(-6.0 * (index + 1) as f64 / layer_count as f64);
        let bottom_pressure = pressure * bottom_fraction;
        let top_pressure = pressure * top_fraction;
        let tau_top = (raw_gas_depth * top_fraction).ln_1p().clamp(0.0, 20.0)
            + (raw_cloud_depth * top_fraction).ln_1p().clamp(0.0, 20.0)
            + collision_induced_depth * top_fraction.powi(2);
        let tau_bottom = (raw_gas_depth * bottom_fraction).ln_1p().clamp(0.0, 20.0)
            + (raw_cloud_depth * bottom_fraction).ln_1p().clamp(0.0, 20.0)
            + collision_induced_depth * bottom_fraction.powi(2);
        let radiative_top = input.equilibrium_temperature_k * (1.0 + 0.75 * tau_top).powf(0.25);
        let radiative_bottom = input.equilibrium_temperature_k * (1.0 + 0.75 * tau_bottom).powf(0.25);
        let convective_top = lower_boundary_temperature * top_fraction.powf(adiabatic_exponent);
        let convective_bottom = lower_boundary_temperature * bottom_fraction.powf(adiabatic_exponent);
        let top_temperature = radiative_top.max(convective_top).max(10.0);
        let bottom_temperature = radiative_bottom.max(convective_bottom).max(10.0);
        let mean_temperature = 0.5 * (top_temperature + bottom_temperature);
        // Integrate hydrostatic thickness using the body's spherical gravity field.
        // A constant surface-g approximation underestimates the height of extended,
        // low-gravity atmospheres (especially H/He envelopes and large moons).
        let log_pressure_ratio = (bottom_pressure / top_pressure).ln();
        let constant_gravity_thickness = specific_gas_constant * mean_temperature
            / gravity * log_pressure_ratio;
        let mut thickness = constant_gravity_thickness;
        let mut local_gravity = gravity;
        let mut spherical_converged = false;
        for _ in 0..24 {
            let midpoint_radius = input.body_radius_m + altitude + 0.5 * thickness;
            let midpoint_gravity = G * input.body_mass_kg / midpoint_radius.powi(2);
            let updated_thickness = specific_gas_constant * mean_temperature
                / midpoint_gravity * log_pressure_ratio;
            // Very extended atmospheres can have no finite hydrostatic solution
            // in this simplified isothermal layer closure (the escape regime).
            // Preserve a finite diagnostic profile with surface-g gravity and
            // expose the limitation instead of rejecting an otherwise diverse body.
            if !updated_thickness.is_finite() || updated_thickness <= 0.0
                || updated_thickness > thickness * 4.0
            {
                spherical_hydrostatic_fallback_used = true;
                thickness = constant_gravity_thickness;
                local_gravity = gravity;
                break;
            }
            let relative_change = (updated_thickness - thickness).abs()
                / updated_thickness.abs().max(1.0);
            thickness = updated_thickness;
            local_gravity = midpoint_gravity;
            if relative_change < 1.0e-11 {
                spherical_converged = true;
                break;
            }
        }
        if !spherical_converged && local_gravity != gravity {
            spherical_hydrostatic_fallback_used = true;
            thickness = constant_gravity_thickness;
            local_gravity = gravity;
        }
        let scale_height = specific_gas_constant * mean_temperature / local_gravity;
        let log_mean_pressure = (bottom_pressure - top_pressure) / log_pressure_ratio;
        let density = log_mean_pressure / (specific_gas_constant * mean_temperature);
        if !thickness.is_finite() || thickness <= 0.0 || !density.is_finite() || density <= 0.0 {
            return Err(format!("Atmospheric calibration produced an invalid hydrostatic layer {index}."));
        }
        let top_altitude = altitude + thickness;
        layers.push(AtmosphericCalibrationLayer {
            index, top_pressure_pa: top_pressure, bottom_pressure_pa: bottom_pressure,
            top_temperature_k: top_temperature, bottom_temperature_k: bottom_temperature,
            top_altitude_m: top_altitude, bottom_altitude_m: altitude,
            mean_density_kg_m3: density, scale_height_m: scale_height,
            mean_molecular_mass_kg_per_mol: mean_molar_mass,
            radiative_optical_depth: tau_bottom - tau_top,
            convective_adjustment_applied: convective_top > radiative_top || convective_bottom > radiative_bottom,
        });
        altitude = top_altitude;
    }
    let represented_mass = area * pressure / gravity;
    Ok(AtmosphericCalibrationSnapshot {
        body_id: input.body_id.clone(), atmosphere_present: true, pressure_boundary_is_reference, surface_pressure_pa: pressure,
        surface_gravity_m_s2: gravity, atmospheric_column_mass_kg_m2: column_mass,
        mean_molecular_mass_kg_per_mol: mean_molar_mass, dry_adiabatic_exponent: adiabatic_exponent,
        gas_optical_depth: gas_depth, cloud_optical_depth: cloud_depth,
        collision_induced_optical_depth: collision_induced_depth, total_optical_depth: total_depth, pressure_broadening_factor: pressure_broadening,
        equilibrium_temperature_k: input.equilibrium_temperature_k,
        estimated_surface_temperature_k: surface_temperature,
        outgoing_effective_flux_w_m2: SIGMA * input.equilibrium_temperature_k.powi(4),
        layers, mass_closure_error_kg: if pressure_boundary_is_reference { 0.0 } else { input.atmosphere_mass_kg - represented_mass },
        caveats: vec![
            "Greenhouse calibration uses composition-weighted grey broadband opacity, pressure broadening, dense-gas collision-induced absorption and a hydrostatic pressure column; it is not wavelength-resolved line-by-line radiative transfer.".into(),
            "Vertical temperatures use a grey radiative profile constrained by a dry adiabat. Moist convection, latent-heat transport, circulation and seasonal/cloud feedback are not solved.".into(),
            "Hydrostatic layer thickness integrates the spherical inverse-square gravity field iteratively at each layer midpoint; atmospheric self-gravity is negligible in this column closure.".into(),
            if spherical_hydrostatic_fallback_used { "At least one layer was too extended or weakly bound for the spherical hydrostatic iteration to converge; that layer retains a finite surface-gravity approximation and should be interpreted together with atmospheric escape diagnostics.".into() } else { "Spherical hydrostatic integration converged for all resolved layers.".into() },
            if pressure_boundary_is_reference { "Bodies without a solid lower boundary use a 1-bar reference level; the entire gas envelope mass is not interpreted as a solid-surface pressure column.".into() } else { "For solid-surface bodies, the hydrostatic column is derived from the retained atmospheric mass and surface gravity.".into() },
            if pressure > 1.0e8 || collision_induced_depth >= 199.999 {
                "The lower-boundary pressure exceeds 100 MPa or collision-induced opacity reached its reduced-order ceiling; non-ideal dense-fluid equations of state, pressure-induced phase changes and high-pressure CIA spectroscopy are unresolved, so deep-boundary temperature is diagnostic rather than a precision prediction.".into()
            } else {
                "The pressure column remains within the current reduced-order dense-gas calibration range; non-ideal high-pressure fluid effects may still matter for unusually massive envelopes.".into()
            },
            "Cloud extinction uses geometric-optics spherical-particle cross sections with explicit effective radius and density; particle-size distributions, sedimentation and cloud coverage are represented only by the provisional bulk rainout closure.".into(),
            "The model is calibrated for static procedural classification. It does not evolve weather or atmospheric chemistry during gameplay.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn earth() -> AtmosphericCalibrationInput {
        AtmosphericCalibrationInput {
            body_id: "earth-reference".into(), body_mass_kg: 5.9722e24, body_radius_m: 6.371e6,
            atmosphere_mass_kg: 5.15e18, equilibrium_temperature_k: 255.0,
            surface_boundary_available: true,
            composition: vec![
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Nitrogen, mass_fraction: 0.9894 },
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::WaterVapour, mass_fraction: 0.01 },
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::CarbonDioxide, mass_fraction: 0.0006 },
            ],
            cloud_condensate_mass_fraction: Some(0.0), cloud_particle_radius_m: None,
            cloud_particle_density_kg_m3: None, layer_count: Some(16),
        }
    }
    #[test]
    fn terrestrial_reference_closes_pressure_column_and_greenhouse_calibration() {
        let result = calibrate_atmosphere(&earth()).unwrap();
        let temperature = result.estimated_surface_temperature_k.unwrap();
        assert!((280.0..=300.0).contains(&temperature), "Earth reference surface temperature was {temperature} K");
        assert!((result.surface_pressure_pa - 101_000.0).abs() / 101_000.0 < 0.03);
        assert_eq!(result.layers.len(), 16);
        assert!(result.mass_closure_error_kg.abs() / 5.15e18 < 1.0e-12);
    }
    #[test]
    fn thin_co2_atmosphere_has_a_weaker_greenhouse_than_dense_co2() {
        let mut thin = earth();
        thin.body_mass_kg = 6.417e23; thin.body_radius_m = 3.3895e6;
        thin.atmosphere_mass_kg = 2.5e16; thin.equilibrium_temperature_k = 210.0;
        thin.composition = vec![
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::CarbonDioxide, mass_fraction: 0.95 },
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Nitrogen, mass_fraction: 0.05 },
        ];
        let mut dense = thin.clone();
        dense.body_id = "dense-co2".into(); dense.atmosphere_mass_kg = 4.8e20;
        dense.body_mass_kg = 4.867e24; dense.body_radius_m = 6.052e6; dense.equilibrium_temperature_k = 230.0;
        let a = calibrate_atmosphere(&thin).unwrap();
        let b = calibrate_atmosphere(&dense).unwrap();
        assert!(b.total_optical_depth > a.total_optical_depth);
        assert!(b.estimated_surface_temperature_k.unwrap() > a.estimated_surface_temperature_k.unwrap());
    }


    #[test]
    fn gas_giant_uses_a_one_bar_reference_boundary_without_a_fake_surface_temperature() {
        let input = AtmosphericCalibrationInput {
            body_id: "jupiter-reference".into(), body_mass_kg: 1.89813e27,
            body_radius_m: 6.9911e7, atmosphere_mass_kg: 1.0e26,
            equilibrium_temperature_k: 125.0, surface_boundary_available: false,
            composition: vec![
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Hydrogen, mass_fraction: 0.75 },
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Helium, mass_fraction: 0.25 },
            ],
            cloud_condensate_mass_fraction: Some(0.0), cloud_particle_radius_m: None,
            cloud_particle_density_kg_m3: None, layer_count: Some(16),
        };
        let result = calibrate_atmosphere(&input).unwrap();
        assert!(result.pressure_boundary_is_reference);
        assert!((result.surface_pressure_pa - 1.0e5).abs() < 1.0e-8);
        assert!(result.estimated_surface_temperature_k.is_none());
        assert_eq!(result.layers.len(), 16);
        assert_eq!(result.mass_closure_error_kg, 0.0);
        assert!(result.layers.iter().all(|layer| layer.mean_density_kg_m3.is_finite()));
    }
    #[test]
    fn dense_venus_like_co2_column_reaches_a_high_greenhouse_reference_band() {
        let input = AtmosphericCalibrationInput {
            body_id: "venus-reference".into(), body_mass_kg: 4.867e24,
            body_radius_m: 6.052e6, atmosphere_mass_kg: 4.8e20,
            equilibrium_temperature_k: 230.0, surface_boundary_available: true,
            composition: vec![
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::CarbonDioxide, mass_fraction: 0.965 },
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Nitrogen, mass_fraction: 0.035 },
            ],
            cloud_condensate_mass_fraction: Some(0.0), cloud_particle_radius_m: None,
            cloud_particle_density_kg_m3: None, layer_count: Some(16),
        };
        let result = calibrate_atmosphere(&input).unwrap();
        let surface = result.estimated_surface_temperature_k.unwrap();
        assert!((650.0..=800.0).contains(&surface), "Venus-like reference surface temperature was {surface} K");
        assert!(result.collision_induced_optical_depth > 100.0);
    }
    #[test]
    fn mercury_like_trace_exosphere_is_not_promoted_to_a_resolved_atmosphere() {
        let result = calibrate_atmosphere(&AtmosphericCalibrationInput {
            body_id: "mercury-like-trace-exosphere".into(),
            body_mass_kg: 3.301e23,
            body_radius_m: 2.4397e6,
            atmosphere_mass_kg: 1.0e5,
            equilibrium_temperature_k: 440.0,
            surface_boundary_available: true,
            composition: vec![
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::CarbonDioxide, mass_fraction: 0.95 },
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Nitrogen, mass_fraction: 0.05 },
            ],
            cloud_condensate_mass_fraction: Some(0.0),
            cloud_particle_radius_m: None,
            cloud_particle_density_kg_m3: None,
            layer_count: Some(16),
        }).unwrap();
        assert!(result.surface_pressure_pa < 1.0);
        assert!(!result.atmosphere_present);
        assert!(result.layers.is_empty());
        assert_eq!(result.estimated_surface_temperature_k, Some(440.0));
        assert!(result.caveats.iter().any(|c| c.contains("trace-atmosphere")));
    }

    #[test]
    fn super_earth_reference_closes_a_dense_co2_surface_column() {
        let earth_result = calibrate_atmosphere(&earth()).unwrap();
        let result = calibrate_atmosphere(&AtmosphericCalibrationInput {
            body_id: "super-earth-reference".into(),
            body_mass_kg: 5.0e25,
            body_radius_m: 1.1e7,
            atmosphere_mass_kg: 5.0e19,
            equilibrium_temperature_k: 280.0,
            surface_boundary_available: true,
            composition: vec![
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::CarbonDioxide, mass_fraction: 0.95 },
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Nitrogen, mass_fraction: 0.05 },
            ],
            cloud_condensate_mass_fraction: Some(0.0),
            cloud_particle_radius_m: None,
            cloud_particle_density_kg_m3: None,
            layer_count: Some(16),
        }).unwrap();
        assert!((result.surface_pressure_pa - 906_911.9567295926).abs() / 906_911.9567295926 < 1.0e-10);
        assert!(result.surface_gravity_m_s2 > 25.0);
        let surface_temperature = result.estimated_surface_temperature_k.unwrap();
        assert!((350.0..=550.0).contains(&surface_temperature),
            "super-Earth reference surface temperature was {surface_temperature} K");
        assert_eq!(result.layers.len(), 16);
        assert!(result.mass_closure_error_kg.abs() / 5.0e19 < 1.0e-12);
        assert!(result.layers[0].scale_height_m < earth_result.layers[0].scale_height_m,
            "higher gravity and heavier CO2/N2 should produce a thinner reference scale height");
    }

    #[test]
    fn cia_optical_depth_has_quadratic_pressure_scaling_before_saturation() {
        let mut low = earth();
        low.body_id = "hhe-low-pressure".into();
        low.atmosphere_mass_kg = 1.0e19;
        low.composition = vec![
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Hydrogen, mass_fraction: 0.75 },
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Helium, mass_fraction: 0.25 },
        ];
        let mut high = low.clone();
        high.body_id = "hhe-ten-times-pressure".into();
        high.atmosphere_mass_kg *= 10.0;
        let low_result = calibrate_atmosphere(&low).unwrap();
        let high_result = calibrate_atmosphere(&high).unwrap();
        let ratio = high_result.collision_induced_optical_depth
            / low_result.collision_induced_optical_depth;
        assert!((ratio - 100.0).abs() / 100.0 < 1.0e-8,
            "CIA column optical depth should scale approximately as P^2 before saturation, got {ratio}");
    }

    #[test]
    fn high_pressure_dense_atmosphere_reports_non_ideal_eos_limit() {
        let result = calibrate_atmosphere(&AtmosphericCalibrationInput {
            body_id: "dense-envelope".into(),
            body_mass_kg: 5.9722e24,
            body_radius_m: 6.371e6,
            atmosphere_mass_kg: 6.0e21,
            equilibrium_temperature_k: 200.0,
            surface_boundary_available: true,
            composition: vec![
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Hydrogen, mass_fraction: 0.75 },
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Helium, mass_fraction: 0.25 },
            ],
            cloud_condensate_mass_fraction: Some(0.0),
            cloud_particle_radius_m: None,
            cloud_particle_density_kg_m3: None,
            layer_count: Some(16),
        }).unwrap();
        assert!(result.surface_pressure_pa > 1.0e8);
        assert!(result.collision_induced_optical_depth > 0.0 && result.collision_induced_optical_depth < 200.0,
            "quadratic-pressure H/He CIA should remain below the reduced-order ceiling at this reference pressure");
        assert!(result.caveats.iter().any(|c| c.contains("non-ideal dense-fluid equations of state")));
    }

    #[test]
    fn composition_changes_opacity_and_cloud_particles_add_extinction() {
        let mut input = earth();
        let dry = calibrate_atmosphere(&input).unwrap();
        input.composition = vec![
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Hydrogen, mass_fraction: 0.75 },
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Helium, mass_fraction: 0.25 },
        ];
        let hhe = calibrate_atmosphere(&input).unwrap();
        assert!(dry.total_optical_depth > hhe.total_optical_depth);
        input = earth(); input.cloud_condensate_mass_fraction = Some(1.0e-8);
        let cloudy = calibrate_atmosphere(&input).unwrap();
        assert!(cloudy.cloud_optical_depth > 0.0);
        assert!(cloudy.total_optical_depth > dry.total_optical_depth);
    }
    #[test]
    fn airless_body_has_no_synthetic_atmospheric_layers() {
        let result = calibrate_atmosphere(&AtmosphericCalibrationInput {
            body_id: "airless".into(), body_mass_kg: 1.0e23, body_radius_m: 2.0e6,
            atmosphere_mass_kg: 0.0, equilibrium_temperature_k: 180.0,
            surface_boundary_available: true, composition: vec![],
            cloud_condensate_mass_fraction: None, cloud_particle_radius_m: None,
            cloud_particle_density_kg_m3: None, layer_count: None,
        }).unwrap();
        assert!(!result.atmosphere_present);
        assert!(result.layers.is_empty());
        assert_eq!(result.estimated_surface_temperature_k, Some(180.0));
    }
    #[test]
    fn rejects_non_closing_species_inventory() {
        let mut input = earth(); input.composition.pop();
        assert!(calibrate_atmosphere(&input).is_err());
    }

    #[test]
    fn broad_planet_and_satellite_reference_matrix_is_numerically_well_behaved() {
        let make = |id: &str, mass: f64, radius: f64, atmosphere: f64, temperature: f64,
                    surface: bool, composition: Vec<AtmosphericConstituentFraction>| {
            AtmosphericCalibrationInput {
                body_id: id.into(),
                body_mass_kg: mass,
                body_radius_m: radius,
                atmosphere_mass_kg: atmosphere,
                equilibrium_temperature_k: temperature,
                surface_boundary_available: surface,
                composition,
                cloud_condensate_mass_fraction: Some(0.0),
                cloud_particle_radius_m: None,
                cloud_particle_density_kg_m3: None,
                layer_count: Some(12),
            }
        };
        let co2_n2 = vec![
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::CarbonDioxide, mass_fraction: 0.95 },
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Nitrogen, mass_fraction: 0.05 },
        ];
        let n2_ch4 = vec![
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Nitrogen, mass_fraction: 0.97 },
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Methane, mass_fraction: 0.03 },
        ];
        let hhe = vec![
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Hydrogen, mass_fraction: 0.74 },
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Helium, mass_fraction: 0.26 },
        ];
        let cases = vec![
            make("mercury-like", 3.301e23, 2.4397e6, 1.0e5, 440.0, true, co2_n2.clone()),
            make("venus-like", 4.867e24, 6.052e6, 4.8e20, 230.0, true, co2_n2.clone()),
            make("earth-like", 5.9722e24, 6.371e6, 5.15e18, 255.0, true, vec![
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Nitrogen, mass_fraction: 0.9894 },
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::WaterVapour, mass_fraction: 0.01 },
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::CarbonDioxide, mass_fraction: 0.0006 },
            ]),
            make("super-earth", 5.0e25, 1.1e7, 5.0e19, 280.0, true, co2_n2.clone()),
            make("mini-neptune", 1.0e25, 2.0e7, 5.0e23, 180.0, false, hhe.clone()),
            make("neptune-like", 1.024e26, 2.462e7, 1.0e25, 72.0, false, hhe.clone()),
            make("gas-giant", 1.89813e27, 6.9911e7, 1.0e26, 125.0, false, hhe.clone()),
            make("ice-giant", 8.681e25, 2.536e7, 8.0e24, 80.0, false, hhe),
            make("moon-airless", 7.342e22, 1.7374e6, 1.0e5, 110.0, true, co2_n2.clone()),
            make("io-thin-atmosphere", 8.932e22, 1.8216e6, 1.0e8, 110.0, true, vec![
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::SulfurDioxide, mass_fraction: 1.0 },
            ]),
            make("titan", 1.3452e23, 2.5747e6, 1.4e20, 94.0, true, n2_ch4),
            make("europa-trace-atmosphere", 4.8e22, 1.5608e6, 1.0e7, 102.0, true, vec![
                AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Oxygen, mass_fraction: 1.0 },
            ]),
        ];

        let mut resolved_temperatures = Vec::new();
        for input in cases {
            let result = calibrate_atmosphere(&input)
                .unwrap_or_else(|error| panic!("{} calibration failed: {error}", input.body_id));
            assert!(result.surface_gravity_m_s2.is_finite() && result.surface_gravity_m_s2 > 0.0);
            assert!(result.surface_pressure_pa.is_finite() && result.surface_pressure_pa >= 0.0);
            assert!(result.total_optical_depth.is_finite() && result.total_optical_depth >= 0.0);
            assert!(result.outgoing_effective_flux_w_m2.is_finite()
                && result.outgoing_effective_flux_w_m2 > 0.0);
            assert!(result.layers.iter().all(|layer| {
                layer.top_pressure_pa.is_finite()
                    && layer.bottom_pressure_pa.is_finite()
                    && layer.top_temperature_k.is_finite()
                    && layer.bottom_temperature_k.is_finite()
                    && layer.mean_density_kg_m3.is_finite()
                    && layer.mean_density_kg_m3 > 0.0
            }));
            if input.surface_boundary_available {
                if let Some(temperature) = result.estimated_surface_temperature_k {
                    assert!(temperature.is_finite() && temperature > 0.0);
                    resolved_temperatures.push(temperature);
                }
            } else {
                assert!(result.pressure_boundary_is_reference);
                assert!(result.estimated_surface_temperature_k.is_none());
                assert!((result.surface_pressure_pa - 1.0e5).abs() < 1.0e-8);
            }
        }
        let spread = resolved_temperatures.iter().copied().fold(f64::NEG_INFINITY, f64::max)
            - resolved_temperatures.iter().copied().fold(f64::INFINITY, f64::min);
        assert!(spread > 100.0, "distinct surface classes collapsed to one thermal result");
    }

    #[test]
    fn extended_atmosphere_uses_spherical_gravity_instead_of_constant_surface_g() {
        let mut input = earth();
        input.body_id = "extended-low-gravity-world".into();
        input.body_mass_kg = 2.0e24;
        input.body_radius_m = 3.0e6;
        input.atmosphere_mass_kg = 2.0e20;
        input.equilibrium_temperature_k = 420.0;
        input.composition = vec![
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Hydrogen, mass_fraction: 0.75 },
            AtmosphericConstituentFraction { constituent: AtmosphericConstituent::Helium, mass_fraction: 0.25 },
        ];
        let result = calibrate_atmosphere(&input).unwrap();
        let surface_gravity = G * input.body_mass_kg / input.body_radius_m.powi(2);
        let gas_constant = R_UNIVERSAL / result.mean_molecular_mass_kg_per_mol;
        let constant_gravity_height = result.layers.iter().map(|layer| {
            let mean_temperature = 0.5 * (layer.top_temperature_k + layer.bottom_temperature_k);
            gas_constant * mean_temperature / surface_gravity
                * (layer.bottom_pressure_pa / layer.top_pressure_pa).ln()
        }).sum::<f64>();
        let spherical_height = result.layers.last().unwrap().top_altitude_m;
        assert!(spherical_height > constant_gravity_height,
            "spherical height {spherical_height} should exceed constant-g height {constant_gravity_height}");
        assert!(result.layers.iter().all(|layer| layer.scale_height_m.is_finite() && layer.scale_height_m > 0.0));
    }


}
