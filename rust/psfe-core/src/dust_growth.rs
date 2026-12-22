//! Radial dust coagulation with fragmentation and drift barriers.
//!
//! This is a vertically integrated, one-population growth closure. It evolves
//! representative Stokes numbers but does not create planetesimals or alter
//! the dust mass. Those processes remain separate stages.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const BOLTZMANN: f64 = 1.380649e-23;
const PROTON_MASS: f64 = 1.67262192369e-27;
const GRAVITATIONAL_CONSTANT: f64 = 6.67430e-11;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DustGrowthInput {
    pub radial_edges_m: Vec<f64>,
    pub gas_surface_density_kg_m2: Vec<f64>,
    pub dust_surface_density_kg_m2: Vec<f64>,
    pub temperature_k: Vec<f64>,
    pub pressure_gradient: Vec<f64>,
    pub initial_stokes_number: Vec<f64>,
    pub stellar_mass_kg: f64,
    pub mean_molecular_weight: f64,
    pub alpha_viscosity: f64,
    pub duration_seconds: f64,
    pub fragmentation_velocity_m_per_second: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DustGrowthCell {
    pub stokes_number: f64,
    pub fragmentation_limit: f64,
    pub drift_limit: f64,
    pub growth_timescale_seconds: f64,
    pub growth_limited: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DustGrowthSnapshot {
    pub duration_seconds: f64,
    pub initial_dust_mass_kg: f64,
    pub final_dust_mass_kg: f64,
    pub maximum_stokes_number: f64,
    pub fragmentation_limited_cells: usize,
    pub drift_limited_cells: usize,
    pub cells: Vec<DustGrowthCell>,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

/// Evolve representative particle sizes in each annulus over a fixed interval.
pub fn evolve_dust(input: &DustGrowthInput) -> Result<DustGrowthSnapshot, String> {
    let n = input.gas_surface_density_kg_m2.len();
    if n == 0
        || input.dust_surface_density_kg_m2.len() != n
        || input.temperature_k.len() != n
        || input.pressure_gradient.len() != n
        || input.initial_stokes_number.len() != n
        || input.radial_edges_m.len() != n + 1
    {
        return Err("Dust-growth radial arrays must have matching cell counts and n+1 edges.".into());
    }
    positive(input.stellar_mass_kg, "stellarMassKg")?;
    positive(input.mean_molecular_weight, "meanMolecularWeight")?;
    positive(input.duration_seconds, "durationSeconds")?;
    positive(input.fragmentation_velocity_m_per_second, "fragmentationVelocityMPerSecond")?;
    if !input.alpha_viscosity.is_finite() || input.alpha_viscosity <= 0.0 || input.alpha_viscosity > 1.0 {
        return Err("alphaViscosity must be in (0, 1].".into());
    }
    for (i, edge) in input.radial_edges_m.iter().enumerate() {
        positive(*edge, &format!("radialEdgesM[{i}]"))?;
        if i > 0 && *edge <= input.radial_edges_m[i - 1] {
            return Err("radialEdgesM must be strictly increasing.".into());
        }
    }

    let mut cells = Vec::with_capacity(n);
    let mut initial_mass = 0.0;
    let mut max_stokes: f64 = 0.0;
    let mut fragmentation_limited = 0;
    let mut drift_limited = 0;

    for i in 0..n {
        let gas = input.gas_surface_density_kg_m2[i];
        let dust = input.dust_surface_density_kg_m2[i];
        let temperature = input.temperature_k[i];
        let pressure_slope = input.pressure_gradient[i];
        let initial_stokes = input.initial_stokes_number[i];
        if !gas.is_finite() || gas <= 0.0 || !dust.is_finite() || dust < 0.0 {
            return Err(format!("Surface densities in cell {i} are invalid."));
        }
        positive(temperature, &format!("temperatureK[{i}]"))?;
        if !pressure_slope.is_finite() || !initial_stokes.is_finite()
            || initial_stokes <= 0.0 || initial_stokes > 1.0
        {
            return Err(format!("Pressure gradient or Stokes number in cell {i} is invalid."));
        }

        let inner = input.radial_edges_m[i];
        let outer = input.radial_edges_m[i + 1];
        let area = PI * (outer * outer - inner * inner);
        initial_mass += dust * area;

        let radius = (inner * outer).sqrt();
        let omega = (GRAVITATIONAL_CONSTANT * input.stellar_mass_kg / radius.powi(3)).sqrt();
        let sound_speed = (BOLTZMANN * temperature
            / (input.mean_molecular_weight * PROTON_MASS)).sqrt();
        let dust_to_gas = (dust / gas).max(0.0);
        let growth_timescale = if dust_to_gas > 0.0 {
            1.0 / (dust_to_gas * omega)
        } else {
            f64::MAX
        };

        let fragmentation_limit = ((sound_speed.recip() * input.fragmentation_velocity_m_per_second).powi(2)
            / (3.0 * input.alpha_viscosity)).clamp(1e-6, 1.0);
        let drift_limit = (0.55 * dust_to_gas / pressure_slope.abs().max(1e-3)).clamp(1e-6, 1.0);
        let barrier = fragmentation_limit.min(drift_limit).min(1.0);
        let grown = if dust_to_gas > 0.0 {
            let exponent = (input.duration_seconds / growth_timescale).min(700.0);
            (initial_stokes.ln() + exponent).exp()
        } else {
            initial_stokes
        };
        let final_stokes = grown.min(barrier).clamp(1e-6, 1.0);
        let is_fragmentation_limited = fragmentation_limit <= drift_limit && grown >= fragmentation_limit;
        let is_drift_limited = drift_limit < fragmentation_limit && grown >= drift_limit;
        fragmentation_limited += usize::from(is_fragmentation_limited);
        drift_limited += usize::from(is_drift_limited);
        max_stokes = max_stokes.max(final_stokes);
        cells.push(DustGrowthCell {
            stokes_number: final_stokes,
            fragmentation_limit,
            drift_limit,
            growth_timescale_seconds: growth_timescale,
            growth_limited: grown >= barrier,
        });
    }

    Ok(DustGrowthSnapshot {
        duration_seconds: input.duration_seconds,
        initial_dust_mass_kg: initial_mass,
        final_dust_mass_kg: initial_mass,
        maximum_stokes_number: max_stokes,
        fragmentation_limited_cells: fragmentation_limited,
        drift_limited_cells: drift_limited,
        cells,
        caveats: vec![
            "Single representative particle population per annulus; no full size-distribution coagulation equation is solved.".into(),
            "Vertical settling, turbulent relative-velocity distributions, bouncing and porosity evolution are not modeled.".into(),
            "Fragmentation and drift barriers use explicit analytic closures; calibration against a higher-fidelity coagulation solver remains required.".into(),
            "Dust mass is conserved exactly in this growth-only stage; planetesimal conversion is a separate stage.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> DustGrowthInput {
        DustGrowthInput {
            radial_edges_m: vec![1.0e10, 2.0e10, 4.0e10],
            gas_surface_density_kg_m2: vec![100.0, 20.0],
            dust_surface_density_kg_m2: vec![1.0, 0.2],
            temperature_k: vec![200.0, 80.0],
            pressure_gradient: vec![-2.5, -2.7],
            initial_stokes_number: vec![1e-3, 1e-3],
            stellar_mass_kg: 1.98847e30,
            mean_molecular_weight: 2.34,
            alpha_viscosity: 1e-3,
            duration_seconds: 1.0e12,
            fragmentation_velocity_m_per_second: 10.0,
        }
    }

    #[test]
    fn growth_is_bounded_by_fragmentation_and_drift_barriers() {
        let result = evolve_dust(&input()).unwrap();
        assert_eq!(result.cells.len(), 2);
        for cell in result.cells {
            assert!(cell.stokes_number > 0.0);
            assert!(cell.stokes_number <= cell.fragmentation_limit);
            assert!(cell.stokes_number <= cell.drift_limit);
        }
    }

    #[test]
    fn growth_preserves_dust_mass_and_is_deterministic() {
        let first = evolve_dust(&input()).unwrap();
        let second = evolve_dust(&input()).unwrap();
        assert_eq!(first.final_dust_mass_kg, first.initial_dust_mass_kg);
        assert_eq!(
            serde_json::to_string(&first).unwrap(),
            serde_json::to_string(&second).unwrap()
        );
    }

    #[test]
    fn mismatched_mesh_and_non_physical_values_are_rejected() {
        let mut value = input();
        value.radial_edges_m.pop();
        assert!(evolve_dust(&value).is_err());
        let mut value = input();
        value.dust_surface_density_kg_m2[0] = -1.0;
        assert!(evolve_dust(&value).is_err());
    }
}
