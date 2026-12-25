use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const R: f64 = 8.314462618;
const G0: f64 = 6.67430e-11;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq, PartialOrd, Ord)]
#[serde(rename_all = "kebab-case")]
pub enum CloudSpecies {
    Water,
    CarbonDioxide,
    Methane,
    Ammonia,
    SulfurDioxide,
    HydrogenSulfide,
}

impl CloudSpecies {
    fn data(self) -> (f64, f64, f64, f64, f64, f64) {
        // Molar mass, triple-point T/P, effective latent heat, critical T, lower validity T.
        match self {
            Self::Water => (18.01528e-3, 273.16, 611.657, 2.50e6, 647.096, 150.0),
            Self::CarbonDioxide => (44.0095e-3, 216.592, 517950.0, 5.90e5, 304.13, 70.0),
            Self::Methane => (16.043e-3, 90.694, 11696.0, 5.10e5, 190.56, 35.0),
            Self::Ammonia => (17.031e-3, 195.40, 6060.0, 1.37e6, 405.5, 80.0),
            Self::SulfurDioxide => (64.066e-3, 197.7, 1.67e5, 3.50e5, 430.7, 100.0),
            Self::HydrogenSulfide => (34.081e-3, 187.7, 2.30e5, 5.50e5, 373.2, 80.0),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CloudMicrophysicsInput {
    pub body_id: String,
    pub layer_id: String,
    pub species: CloudSpecies,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub dry_gas_mass_kg: f64,
    pub dry_gas_mean_molecular_mass_kg_per_mol: f64,
    pub vapour_mass_kg: f64,
    pub suspended_condensate_mass_kg: f64,
    pub particle_number: f64,
    pub particle_material_density_kg_m3: f64,
    pub gas_dynamic_viscosity_pa_s: f64,
    pub layer_thickness_m: f64,
    pub gravity_m_s2: f64,
    pub timestep_seconds: f64,
    pub phase_relaxation_time_seconds: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CloudMicrophysicsSnapshot {
    pub body_id: String,
    pub layer_id: String,
    pub species: CloudSpecies,
    pub saturation_vapour_pressure_pa: f64,
    pub initial_vapour_partial_pressure_pa: f64,
    pub initial_saturation_ratio: f64,
    pub condensation_or_evaporation_mass_kg: f64,
    pub final_vapour_mass_kg: f64,
    pub final_suspended_condensate_mass_kg: f64,
    pub precipitated_mass_kg: f64,
    pub final_particle_radius_m: f64,
    pub terminal_settling_velocity_m_s: f64,
    pub sedimented_fraction: f64,
    pub latent_energy_change_j: f64,
    pub mass_conservation_error_kg: f64,
    pub caveats: Vec<String>,
}

fn positive(x: f64, name: &str) -> Result<(), String> {
    if !x.is_finite() || x <= 0.0 {
        Err(format!("{name} must be finite and positive."))
    } else {
        Ok(())
    }
}
fn nonnegative(x: f64, name: &str) -> Result<(), String> {
    if !x.is_finite() || x < 0.0 {
        Err(format!("{name} must be finite and non-negative."))
    } else {
        Ok(())
    }
}

/// Advance one atmospheric layer by one reduced-order cloud microphysics timestep.
///
/// Condensation/evaporation relaxes toward saturation; suspended particles settle
/// with a Stokes-drag estimate. The layer is a closed volatile inventory except
/// for the explicitly reported downward precipitation flux.
pub fn evolve_cloud_microphysics(
    input: &CloudMicrophysicsInput,
) -> Result<CloudMicrophysicsSnapshot, String> {
    if input.body_id.trim().is_empty() || input.layer_id.trim().is_empty() {
        return Err("bodyId and layerId must not be empty.".into());
    }
    for (value, name) in [
        (input.pressure_pa, "pressurePa"),
        (input.temperature_k, "temperatureK"),
        (input.dry_gas_mass_kg, "dryGasMassKg"),
        (input.dry_gas_mean_molecular_mass_kg_per_mol, "dryGasMeanMolecularMassKgPerMol"),
        (input.particle_material_density_kg_m3, "particleMaterialDensityKgM3"),
        (input.gas_dynamic_viscosity_pa_s, "gasDynamicViscosityPaS"),
        (input.layer_thickness_m, "layerThicknessM"),
        (input.gravity_m_s2, "gravityMS2"),
        (input.timestep_seconds, "timestepSeconds"),
        (input.phase_relaxation_time_seconds, "phaseRelaxationTimeSeconds"),
    ] {
        positive(value, name)?;
    }
    for (value, name) in [
        (input.vapour_mass_kg, "vapourMassKg"),
        (input.suspended_condensate_mass_kg, "suspendedCondensateMassKg"),
        (input.particle_number, "particleNumber"),
    ] {
        nonnegative(value, name)?;
    }
    if input.suspended_condensate_mass_kg > 0.0 && input.particle_number <= 0.0 {
        return Err("Positive suspended condensate requires a positive particleNumber.".into());
    }

    let (molar_mass, triple_t, triple_p, latent_heat, critical_t, minimum_t) =
        input.species.data();
    if input.temperature_k < minimum_t {
        return Err("Temperature is outside the supported cloud saturation approximation.".into());
    }
    let saturation_pressure = if input.temperature_k >= critical_t {
        input.pressure_pa
    } else {
        let specific_gas_constant = R / molar_mass;
        let exponent = latent_heat / specific_gas_constant
            * (1.0 / triple_t - 1.0 / input.temperature_k);
        (triple_p.ln() + exponent).exp().min(input.pressure_pa)
    };

    let dry_moles = input.dry_gas_mass_kg / input.dry_gas_mean_molecular_mass_kg_per_mol;
    let vapour_moles = input.vapour_mass_kg / molar_mass;
    let partial_pressure =
        input.pressure_pa * vapour_moles / (dry_moles + vapour_moles);
    let saturation_ratio = if saturation_pressure > 0.0 {
        partial_pressure / saturation_pressure
    } else {
        0.0
    };
    let saturation_vapour_mass = if saturation_pressure < input.pressure_pa {
        dry_moles * saturation_pressure / (input.pressure_pa - saturation_pressure)
            * molar_mass
    } else {
        f64::INFINITY
    };

    let relaxation_fraction =
        1.0 - (-input.timestep_seconds / input.phase_relaxation_time_seconds).exp();
    let phase_transfer = if input.temperature_k >= critical_t {
        0.0
    } else if input.vapour_mass_kg > saturation_vapour_mass {
        -((input.vapour_mass_kg - saturation_vapour_mass) * relaxation_fraction)
    } else {
        (saturation_vapour_mass - input.vapour_mass_kg)
            .min(input.suspended_condensate_mass_kg)
            * relaxation_fraction
    };
    // Positive transfer denotes evaporation; negative denotes condensation.
    let vapour_after_phase = (input.vapour_mass_kg + phase_transfer).max(0.0);
    let cloud_after_phase =
        (input.suspended_condensate_mass_kg - phase_transfer).max(0.0);

    let particle_mass = if input.particle_number > 0.0 {
        cloud_after_phase / input.particle_number
    } else {
        0.0
    };
    let particle_radius = if particle_mass > 0.0 {
        (3.0 * particle_mass
            / (4.0 * PI * input.particle_material_density_kg_m3))
            .cbrt()
    } else {
        0.0
    };

    let gas_density = input.pressure_pa
        * input.dry_gas_mean_molecular_mass_kg_per_mol
        / (R * input.temperature_k);
    let terminal_velocity = if particle_radius > 0.0 {
        (2.0 / 9.0)
            * (input.particle_material_density_kg_m3 - gas_density).max(0.0)
            * input.gravity_m_s2
            * particle_radius.powi(2)
            / input.gas_dynamic_viscosity_pa_s
    } else {
        0.0
    }
    .clamp(0.0, 50.0);
    let sedimented_fraction =
        1.0 - (-terminal_velocity * input.timestep_seconds / input.layer_thickness_m).exp();
    let precipitation = cloud_after_phase * sedimented_fraction;
    let final_cloud = cloud_after_phase - precipitation;
    let final_vapour = vapour_after_phase;
    let initial_inventory = input.vapour_mass_kg + input.suspended_condensate_mass_kg;
    let final_inventory = final_vapour + final_cloud + precipitation;
    let mass_error = initial_inventory - final_inventory;
    let latent_energy = -phase_transfer * latent_heat;

    Ok(CloudMicrophysicsSnapshot {
        body_id: input.body_id.clone(),
        layer_id: input.layer_id.clone(),
        species: input.species,
        saturation_vapour_pressure_pa: saturation_pressure,
        initial_vapour_partial_pressure_pa: partial_pressure,
        initial_saturation_ratio: saturation_ratio,
        condensation_or_evaporation_mass_kg: -phase_transfer,
        final_vapour_mass_kg: final_vapour,
        final_suspended_condensate_mass_kg: final_cloud,
        precipitated_mass_kg: precipitation,
        final_particle_radius_m: if input.particle_number > 0.0 && final_cloud > 0.0 {
            (3.0 * (final_cloud / input.particle_number)
                / (4.0 * PI * input.particle_material_density_kg_m3))
                .cbrt()
        } else {
            0.0
        },
        terminal_settling_velocity_m_s: terminal_velocity,
        sedimented_fraction,
        latent_energy_change_j: latent_energy,
        mass_conservation_error_kg: mass_error,
        caveats: vec![
            "This is a single-layer, reduced-order timestep model; vertical transport between adjacent layers must be orchestrated by the caller using precipitatedMassKg.".into(),
            "Phase adjustment uses a relaxation timescale and a constant-latent-heat Clausius-Clapeyron saturation approximation; it is not a nucleation or detailed droplet-growth solver.".into(),
            "Particle number is prescribed and held fixed; coalescence, aggregation, fragmentation, size distributions and aerosol activation are not resolved.".into(),
            "Settling uses a capped Stokes-drag estimate; non-continuum corrections, turbulent drag, updrafts and precipitation re-evaporation are omitted.".into(),
            "Latent energy is reported but is not coupled back into the layer temperature in this stage.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample() -> CloudMicrophysicsInput {
        CloudMicrophysicsInput {
            body_id: "cloud-world".into(),
            layer_id: "lower-troposphere".into(),
            species: CloudSpecies::Water,
            pressure_pa: 100_000.0,
            temperature_k: 280.0,
            dry_gas_mass_kg: 1.0e6,
            dry_gas_mean_molecular_mass_kg_per_mol: 0.029,
            vapour_mass_kg: 1.0e5,
            suspended_condensate_mass_kg: 2.0e4,
            particle_number: 1.0e12,
            particle_material_density_kg_m3: 1000.0,
            gas_dynamic_viscosity_pa_s: 1.8e-5,
            layer_thickness_m: 2000.0,
            gravity_m_s2: 9.81,
            timestep_seconds: 600.0,
            phase_relaxation_time_seconds: 1200.0,
        }
    }

    #[test]
    fn conserves_vapour_cloud_and_precipitation_inventory() {
        let result = evolve_cloud_microphysics(&sample()).unwrap();
        assert!(result.mass_conservation_error_kg.abs() < 1.0e-8);
        assert!((result.final_vapour_mass_kg
            + result.final_suspended_condensate_mass_kg
            + result.precipitated_mass_kg
            - 1.2e5).abs() < 1.0e-8);
    }

    #[test]
    fn supersaturation_condenses_and_releases_latent_heat() {
        let result = evolve_cloud_microphysics(&sample()).unwrap();
        assert!(result.condensation_or_evaporation_mass_kg > 0.0);
        assert!(result.latent_energy_change_j > 0.0);
    }

    #[test]
    fn sedimentation_is_nonnegative_and_bounded() {
        let result = evolve_cloud_microphysics(&sample()).unwrap();
        assert!((0.0..=1.0).contains(&result.sedimented_fraction));
        assert!(result.precipitated_mass_kg >= 0.0);
        assert!(result.final_suspended_condensate_mass_kg >= 0.0);
    }

    #[test]
    fn longer_timestep_does_not_reduce_sedimentation_fraction() {
        let mut short = sample();
        short.timestep_seconds = 100.0;
        let mut long = sample();
        long.timestep_seconds = 1000.0;
        let a = evolve_cloud_microphysics(&short).unwrap();
        let b = evolve_cloud_microphysics(&long).unwrap();
        assert!(b.sedimented_fraction >= a.sedimented_fraction);
    }

    #[test]
    fn undersaturated_layer_can_evaporate_existing_cloud() {
        let mut input = sample();
        input.temperature_k = 300.0;
        input.vapour_mass_kg = 0.01;
        let result = evolve_cloud_microphysics(&input).unwrap();
        assert!(result.condensation_or_evaporation_mass_kg < 0.0);
        assert!(result.final_vapour_mass_kg > input.vapour_mass_kg);
    }

    #[test]
    fn rejects_cloud_mass_without_particles() {
        let mut input = sample();
        input.particle_number = 0.0;
        assert!(evolve_cloud_microphysics(&input).is_err());
    }
}
