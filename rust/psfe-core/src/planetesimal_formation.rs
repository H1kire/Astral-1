//! Streaming-instability-inspired conversion of concentrated pebbles to planetesimals.
//!
//! This is a local threshold closure, not a resolved streaming-instability
//! hydrodynamics calculation. It identifies candidate annuli and requests a
//! bounded conversion fraction; the disk solver performs the conservative transfer.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const SECONDS_PER_YEAR: f64 = 365.25 * 86_400.0;

#[derive(Clone, Debug)]
pub struct PlanetesimalFormationInput {
    pub radial_edges_m: Vec<f64>,
    pub gas_surface_density_kg_m2: Vec<f64>,
    pub dust_surface_density_kg_m2: Vec<f64>,
    pub stokes_number: Vec<f64>,
    pub pressure_gradient: Vec<f64>,
    pub alpha_viscosity: f64,
    pub duration_seconds: f64,
    pub midplane_metallicity_threshold: f64,
    pub minimum_stokes_number: f64,
    pub maximum_stokes_number: f64,
    pub conversion_timescale_seconds: f64,
    pub minimum_pressure_gradient: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanetesimalCell {
    pub midplane_metallicity: f64,
    pub eligible: bool,
    pub requested_planetesimal_mass_kg: f64,
    pub remaining_dust_surface_density_kg_m2: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlanetesimalFormationSnapshot {
    pub duration_seconds: f64,
    pub initial_solid_mass_kg: f64,
    pub requested_planetesimal_mass_kg: f64,
    pub remaining_solid_mass_kg: f64,
    pub eligible_cell_count: usize,
    pub cells: Vec<PlanetesimalCell>,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

/// Calculate candidate-cell conversion requests without mutating the disk.
pub fn form_planetesimals(
    input: &PlanetesimalFormationInput,
) -> Result<PlanetesimalFormationSnapshot, String> {
    let n = input.gas_surface_density_kg_m2.len();
    if n == 0
        || input.dust_surface_density_kg_m2.len() != n
        || input.stokes_number.len() != n
        || input.pressure_gradient.len() != n
        || input.radial_edges_m.len() != n + 1
    {
        return Err("Planetesimal formation arrays must have matching cells and n+1 radial edges.".into());
    }
    positive(input.duration_seconds, "durationSeconds")?;
    positive(input.alpha_viscosity, "alphaViscosity")?;
    positive(input.midplane_metallicity_threshold, "midplaneMetallicityThreshold")?;
    positive(input.minimum_stokes_number, "minimumStokesNumber")?;
    positive(input.maximum_stokes_number, "maximumStokesNumber")?;
    positive(input.conversion_timescale_seconds, "conversionTimescaleSeconds")?;
    if input.maximum_stokes_number <= input.minimum_stokes_number {
        return Err("maximumStokesNumber must exceed minimumStokesNumber.".into());
    }
    if !input.minimum_pressure_gradient.is_finite() {
        return Err("minimumPressureGradient must be finite.".into());
    }
    for (i, edge) in input.radial_edges_m.iter().enumerate() {
        positive(*edge, &format!("radialEdgesM[{i}]"))?;
        if i > 0 && *edge <= input.radial_edges_m[i - 1] {
            return Err("radialEdgesM must be strictly increasing.".into());
        }
    }

    let conversion_fraction = 1.0 - (-input.duration_seconds / input.conversion_timescale_seconds).exp();
    let mut initial_mass = 0.0;
    let mut requested_mass = 0.0;
    let mut eligible_count = 0;
    let mut cells = Vec::with_capacity(n);

    for i in 0..n {
        let gas = input.gas_surface_density_kg_m2[i];
        let dust = input.dust_surface_density_kg_m2[i];
        let stokes = input.stokes_number[i];
        let gradient = input.pressure_gradient[i];
        if !gas.is_finite() || gas <= 0.0 || !dust.is_finite() || dust < 0.0 {
            return Err(format!("Gas/dust surface density in cell {i} is invalid."));
        }
        if !stokes.is_finite() || stokes <= 0.0 || stokes > 1.0 || !gradient.is_finite() {
            return Err(format!("Stokes number or pressure gradient in cell {i} is invalid."));
        }

        let area = PI * (input.radial_edges_m[i + 1].powi(2) - input.radial_edges_m[i].powi(2));
        let cell_mass = dust * area;
        initial_mass += cell_mass;

        // Settling closure: H_d/H_g ~= sqrt(alpha/(alpha + St)).
        let midplane_metallicity = (dust / gas)
            * ((input.alpha_viscosity + stokes) / input.alpha_viscosity).sqrt();
        // A weak/positive pressure slope is used as a proxy for a local
        // concentration/trap region, matching the legacy model's explicit cut.
        let eligible = stokes >= input.minimum_stokes_number
            && stokes <= input.maximum_stokes_number
            && midplane_metallicity >= input.midplane_metallicity_threshold
            && gradient >= input.minimum_pressure_gradient;

        let converted_surface_density = if eligible {
            eligible_count += 1;
            dust * conversion_fraction
        } else {
            0.0
        };
        let converted_mass = converted_surface_density * area;
        requested_mass += converted_mass;
        cells.push(PlanetesimalCell {
            midplane_metallicity,
            eligible,
            requested_planetesimal_mass_kg: converted_mass,
            remaining_dust_surface_density_kg_m2: dust - converted_surface_density,
        });
    }

    Ok(PlanetesimalFormationSnapshot {
        duration_seconds: input.duration_seconds,
        initial_solid_mass_kg: initial_mass,
        requested_planetesimal_mass_kg: requested_mass,
        remaining_solid_mass_kg: initial_mass - requested_mass,
        eligible_cell_count: eligible_count,
        cells,
        caveats: vec![
            "This is a local threshold closure inspired by streaming instability, not a resolved multi-fluid streaming-instability simulation.".into(),
            "Midplane enrichment assumes H_d/H_g = sqrt(alpha/(alpha + St)); vertical structure and turbulent diffusion are not solved.".into(),
            "The pressure-gradient cut is a proxy for a concentration region; pressure bumps and ring formation are not dynamically generated in this stage.".into(),
            "The conversion timescale is a phenomenological closure and requires calibration against resolved simulations.".into(),
            "Planetesimal sizes, velocity dispersion, gravitational collapse and individual orbits are not calculated.".into(),
        ],
    })
}

pub fn default_conversion_timescale_seconds() -> f64 {
    1.0e5 * SECONDS_PER_YEAR
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> PlanetesimalFormationInput {
        PlanetesimalFormationInput {
            radial_edges_m: vec![1.0e10, 2.0e10, 3.0e10],
            gas_surface_density_kg_m2: vec![100.0, 100.0],
            dust_surface_density_kg_m2: vec![5.0, 0.1],
            stokes_number: vec![0.05, 0.05],
            pressure_gradient: vec![-0.2, -2.5],
            alpha_viscosity: 1e-3,
            duration_seconds: 1.0e5 * SECONDS_PER_YEAR,
            midplane_metallicity_threshold: 0.02,
            minimum_stokes_number: 1e-3,
            maximum_stokes_number: 1.0,
            conversion_timescale_seconds: default_conversion_timescale_seconds(),
            minimum_pressure_gradient: -0.5,
        }
    }

    #[test]
    fn only_enriched_cells_with_concentration_proxy_convert() {
        let result = form_planetesimals(&input()).unwrap();
        assert_eq!(result.eligible_cell_count, 1);
        assert!(result.cells[0].eligible);
        assert!(!result.cells[1].eligible);
        assert!(result.requested_planetesimal_mass_kg > 0.0);
    }

    #[test]
    fn conversion_is_bounded_and_mass_conserving() {
        let result = form_planetesimals(&input()).unwrap();
        assert!(result.requested_planetesimal_mass_kg <= result.initial_solid_mass_kg);
        let reconstructed = result.requested_planetesimal_mass_kg + result.remaining_solid_mass_kg;
        assert!((reconstructed - result.initial_solid_mass_kg).abs()
            <= result.initial_solid_mass_kg * 1e-12);
        assert!(result.cells.iter().all(|cell| cell.remaining_dust_surface_density_kg_m2 >= 0.0));
    }

    #[test]
    fn zero_eligible_cells_produce_zero_planetesimals() {
        let mut value = input();
        value.pressure_gradient.fill(-3.0);
        let result = form_planetesimals(&value).unwrap();
        assert_eq!(result.eligible_cell_count, 0);
        assert_eq!(result.requested_planetesimal_mass_kg, 0.0);
    }

    #[test]
    fn invalid_mesh_and_parameters_are_rejected() {
        let mut value = input();
        value.radial_edges_m.pop();
        assert!(form_planetesimals(&value).is_err());
        let mut value = input();
        value.alpha_viscosity = 0.0;
        assert!(form_planetesimals(&value).is_err());
    }
}
