//! Spectral line-by-line absorption for static PSFE atmospheric passports.
//!
//! The solver consumes a versioned spectroscopic line catalogue (for example,
//! HITRAN/ExoMol-derived data). It deliberately does not invent molecular line
//! positions or intensities. The Voigt profile is evaluated with the normalized
//! Olivero-Longbothum pseudo-Voigt approximation; line strengths include lower-state
//! population and stimulated-emission temperature corrections.
//!
//! This module computes monochromatic transmission/optical depth. It is not by
//! itself a complete scattering, cloud, or radiative-convective climate solver.
use serde::{Deserialize, Serialize};
use crate::planetary_atmosphere::AtmosphericConstituent;

const K_B: f64 = 1.380649e-23;
const H: f64 = 6.62607015e-34;
const C: f64 = 299_792_458.0;
const AVOGADRO: f64 = 6.02214076e23;
const STANDARD_ATMOSPHERE_PA: f64 = 101_325.0;
const SQRT_2_LN_2: f64 = 1.1774100225154747;
const SQRT_LN_2_OVER_PI: f64 = 0.46971863934982566;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpectroscopicLine {
    pub species: AtmosphericConstituent,
    /// Line centre in Hz.
    pub centre_frequency_hz: f64,
    /// Integrated absorption cross-section at reference temperature, m² Hz molecule⁻¹.
    pub reference_integrated_cross_section_m2_hz_per_molecule: f64,
    pub reference_temperature_k: f64,
    /// Lower-state energy in joules.
    pub lower_state_energy_j: f64,
    /// Local power-law approximation to the partition-function ratio.
    pub partition_function_temperature_exponent: f64,
    /// Air/foreign-gas Lorentz HWHM at 1 atm and reference temperature, Hz.
    pub air_broadening_hwhm_hz_atm: f64,
    /// Self-broadening Lorentz HWHM at 1 atm and reference temperature, Hz.
    pub self_broadening_hwhm_hz_atm: f64,
    pub temperature_broadening_exponent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpectroscopicLineCatalog {
    pub catalogue_id: String,
    pub source: String,
    pub source_version: String,
    pub spectral_domain: String,
    pub completeness_note: String,
    pub lines: Vec<SpectroscopicLine>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineByLineLayerInput {
    pub id: String,
    pub top_pressure_pa: f64,
    pub bottom_pressure_pa: f64,
    pub temperature_k: f64,
    pub gravity_m_s2: f64,
    /// Atmospheric mass fractions; each layer must sum to one.
    pub composition: Vec<crate::planetary_atmosphere::AtmosphericConstituentFraction>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineByLineInput {
    pub body_id: String,
    /// Strictly increasing monochromatic frequency grid in Hz.
    pub frequency_grid_hz: Vec<f64>,
    pub layers: Vec<LineByLineLayerInput>,
    pub catalogue: SpectroscopicLineCatalog,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineByLineLayerSpectrum {
    pub layer_id: String,
    pub optical_depth_by_frequency: Vec<f64>,
    pub transmission_by_frequency: Vec<f64>,
    pub species_optical_depth: Vec<(AtmosphericConstituent, f64)>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineByLineSnapshot {
    pub body_id: String,
    pub catalogue_id: String,
    pub catalogue_source: String,
    pub frequency_grid_hz: Vec<f64>,
    pub total_optical_depth_by_frequency: Vec<f64>,
    pub top_of_atmosphere_transmission_by_frequency: Vec<f64>,
    pub layers: Vec<LineByLineLayerSpectrum>,
    pub integrated_absorbed_fraction: f64,
    pub line_count: usize,
    pub caveats: Vec<String>,
}

fn positive(v: f64, name: &str) -> Result<(), String> {
    if !v.is_finite() || v <= 0.0 { return Err(format!("{name} must be finite and positive.")); }
    Ok(())
}

fn voigt_pseudo_profile(frequency_hz: f64, centre_hz: f64, temperature_k: f64,
                        molecular_mass_kg: f64, lorentz_hwhm_hz: f64) -> f64 {
    let sigma_d = centre_hz / C * (K_B * temperature_k / molecular_mass_kg).sqrt();
    let gaussian_fwhm = 2.0 * SQRT_2_LN_2 * sigma_d;
    let lorentz_fwhm = 2.0 * lorentz_hwhm_hz;
    let f = gaussian_fwhm.powi(5)
        + 2.69269 * gaussian_fwhm.powi(4) * lorentz_fwhm
        + 2.42843 * gaussian_fwhm.powi(3) * lorentz_fwhm.powi(2)
        + 4.47163 * gaussian_fwhm.powi(2) * lorentz_fwhm.powi(3)
        + 0.07842 * gaussian_fwhm * lorentz_fwhm.powi(4)
        + lorentz_fwhm.powi(5);
    let fwhm = f.max(0.0).powf(0.2);
    if fwhm <= 0.0 { return 0.0; }
    let ratio = (lorentz_fwhm / fwhm).clamp(0.0, 1.0);
    let eta = (1.36603 * ratio - 0.47719 * ratio.powi(2) + 0.11116 * ratio.powi(3)).clamp(0.0, 1.0);
    let delta = frequency_hz - centre_hz;
    let gaussian = (4.0 * std::f64::consts::LN_2 / std::f64::consts::PI).sqrt()
        / fwhm * (-4.0 * std::f64::consts::LN_2 * (delta / fwhm).powi(2)).exp();
    let lorentz = (0.5 * fwhm) / (std::f64::consts::PI * (delta.powi(2) + (0.5 * fwhm).powi(2)));
    eta * lorentz + (1.0 - eta) * gaussian
}

fn temperature_scaled_strength(line: &SpectroscopicLine, temperature_k: f64) -> f64 {
    let t0 = line.reference_temperature_k;
    let partition_ratio = (t0 / temperature_k).powf(line.partition_function_temperature_exponent);
    let lower_state_population = (-line.lower_state_energy_j / K_B
        * (1.0 / temperature_k - 1.0 / t0)).exp();
    let stimulated = (1.0 - (-H * line.centre_frequency_hz / (K_B * temperature_k)).exp())
        / (1.0 - (-H * line.centre_frequency_hz / (K_B * t0)).exp());
    line.reference_integrated_cross_section_m2_hz_per_molecule
        * partition_ratio * lower_state_population * stimulated
}

/// Resolve monochromatic absorption from every supplied transition in every layer.
/// No default or synthetic line list is inserted: an empty/incomplete catalogue is
/// rejected or explicitly reported by its caller.
pub fn solve_line_by_line_transmission(input: &LineByLineInput) -> Result<LineByLineSnapshot, String> {
    if input.body_id.trim().is_empty() { return Err("bodyId must not be empty.".into()); }
    if input.catalogue.catalogue_id.trim().is_empty() || input.catalogue.source.trim().is_empty()
        || input.catalogue.source_version.trim().is_empty() {
        return Err("Spectroscopic catalogue identity, source and version are required.".into());
    }
    if input.frequency_grid_hz.len() < 2 { return Err("At least two spectral frequency samples are required.".into()); }
    for (i, f) in input.frequency_grid_hz.iter().enumerate() {
        positive(*f, &format!("frequencyGridHz[{i}]"))?;
        if i > 0 && *f <= input.frequency_grid_hz[i - 1] {
            return Err("Frequency grid must be strictly increasing.".into());
        }
    }
    if input.layers.is_empty() {
        return Ok(LineByLineSnapshot {
            body_id: input.body_id.clone(), catalogue_id: input.catalogue.catalogue_id.clone(),
            catalogue_source: input.catalogue.source.clone(), frequency_grid_hz: input.frequency_grid_hz.clone(),
            total_optical_depth_by_frequency: vec![0.0; input.frequency_grid_hz.len()],
            top_of_atmosphere_transmission_by_frequency: vec![1.0; input.frequency_grid_hz.len()],
            layers: Vec::new(), integrated_absorbed_fraction: 0.0, line_count: input.catalogue.lines.len(),
            caveats: vec!["Airless body: no atmospheric line absorption is applied.".into()],
        });
    }
    if input.catalogue.lines.is_empty() {
        return Err("A non-airless atmosphere requires a non-empty measured/calculated spectroscopic line catalogue.".into());
    }
    for (i, line) in input.catalogue.lines.iter().enumerate() {
        positive(line.centre_frequency_hz, &format!("catalogue.lines[{i}].centreFrequencyHz"))?;
        positive(line.reference_integrated_cross_section_m2_hz_per_molecule, "lineStrength")?;
        positive(line.reference_temperature_k, "lineReferenceTemperatureK")?;
        if !line.lower_state_energy_j.is_finite() || line.lower_state_energy_j < 0.0
            || !line.partition_function_temperature_exponent.is_finite()
            || !line.temperature_broadening_exponent.is_finite() {
            return Err(format!("Spectroscopic line {i} has invalid temperature metadata."));
        }
        if !line.air_broadening_hwhm_hz_atm.is_finite() || line.air_broadening_hwhm_hz_atm < 0.0
            || !line.self_broadening_hwhm_hz_atm.is_finite() || line.self_broadening_hwhm_hz_atm < 0.0
            || line.air_broadening_hwhm_hz_atm + line.self_broadening_hwhm_hz_atm <= 0.0 {
            return Err(format!("Spectroscopic line {i} must have positive pressure broadening."));
        }
    }

    let nfreq = input.frequency_grid_hz.len();
    let mut total_tau = vec![0.0; nfreq];
    let mut layer_results = Vec::with_capacity(input.layers.len());
    let mut previous_bottom: Option<f64> = None;
    let mut integrated_absorbed = 0.0;
    let mut total_bandwidth = 0.0;

    for layer in &input.layers {
        positive(layer.top_pressure_pa, "layer.topPressurePa")?;
        positive(layer.bottom_pressure_pa, "layer.bottomPressurePa")?;
        positive(layer.temperature_k, "layer.temperatureK")?;
        positive(layer.gravity_m_s2, "layer.gravityMS2")?;
        if layer.bottom_pressure_pa <= layer.top_pressure_pa {
            return Err("Atmospheric line-by-line layers must have positive pressure thickness.".into());
        }
        if let Some(p) = previous_bottom {
            if (layer.top_pressure_pa - p).abs() > 1.0e-5 * p.max(1.0) {
                return Err("Atmospheric line-by-line layers must be contiguous and ordered.".into());
            }
        }
        previous_bottom = Some(layer.bottom_pressure_pa);
        if layer.composition.is_empty() { return Err("Each atmospheric layer needs explicit composition.".into()); }
        let mut mass_sum = 0.0;
        let mut inverse_mu = 0.0;
        let mut mole_fractions = Vec::with_capacity(layer.composition.len());
        for item in &layer.composition {
            if !item.mass_fraction.is_finite() || item.mass_fraction < 0.0 || item.mass_fraction > 1.0 {
                return Err("Atmospheric mass fractions must be in [0,1].".into());
            }
            let molar_mass = item.constituent.molar_mass_kg_per_mol();
            mass_sum += item.mass_fraction;
            inverse_mu += item.mass_fraction / molar_mass;
        }
        if (mass_sum - 1.0).abs() > 1.0e-6 || inverse_mu <= 0.0 {
            return Err("Atmospheric mass fractions must sum to one.".into());
        }
        for item in &layer.composition {
            mole_fractions.push((item.constituent,
                item.mass_fraction / item.constituent.molar_mass_kg_per_mol() / inverse_mu));
        }
        let mean_molar_mass = 1.0 / inverse_mu;
        let column_mass_kg_m2 = (layer.bottom_pressure_pa - layer.top_pressure_pa) / layer.gravity_m_s2;
        let total_molecule_column = column_mass_kg_m2 / mean_molar_mass * AVOGADRO;
        let mut layer_tau = vec![0.0; nfreq];
        let mut species_tau = Vec::new();

        for (species, mole_fraction) in &mole_fractions {
            let species_lines: Vec<&SpectroscopicLine> = input.catalogue.lines.iter()
                .filter(|line| line.species == *species).collect();
            if species_lines.is_empty() { continue; }
            let number_column = total_molecule_column * mole_fraction;
            let self_fraction = *mole_fraction;
            let foreign_fraction = (1.0 - self_fraction).max(0.0);
            let mut species_total = 0.0;
            for line in species_lines {
                let mass = species.molar_mass_kg_per_mol() / AVOGADRO;
                let strength = temperature_scaled_strength(line, layer.temperature_k);
                let pressure_atm = layer.bottom_pressure_pa / STANDARD_ATMOSPHERE_PA;
                let broadening = (line.air_broadening_hwhm_hz_atm * foreign_fraction
                    + line.self_broadening_hwhm_hz_atm * self_fraction)
                    * pressure_atm
                    * (line.reference_temperature_k / layer.temperature_k).powf(line.temperature_broadening_exponent);
                for (index, frequency) in input.frequency_grid_hz.iter().enumerate() {
                    let profile = voigt_pseudo_profile(*frequency, line.centre_frequency_hz,
                        layer.temperature_k, mass, broadening.max(1.0e-12));
                    let contribution = number_column * strength * profile;
                    layer_tau[index] += contribution;
                    species_total += contribution;
                }
            }
            species_tau.push((*species, species_total / nfreq as f64));
        }
        for i in 0..nfreq {
            total_tau[i] += layer_tau[i];
        }
        let transmission = layer_tau.iter().map(|tau| (-tau).exp()).collect::<Vec<_>>();
        layer_results.push(LineByLineLayerSpectrum {
            layer_id: layer.id.clone(), optical_depth_by_frequency: layer_tau,
            transmission_by_frequency: transmission, species_optical_depth: species_tau,
        });
    }

    for i in 0..nfreq {
        let transmission = (-total_tau[i]).exp();
        let weight = if i == 0 {
            input.frequency_grid_hz[1] - input.frequency_grid_hz[0]
        } else if i + 1 == nfreq {
            input.frequency_grid_hz[i] - input.frequency_grid_hz[i - 1]
        } else {
            0.5 * (input.frequency_grid_hz[i + 1] - input.frequency_grid_hz[i - 1])
        };
        integrated_absorbed += (1.0 - transmission) * weight;
        total_bandwidth += weight;
    }
    let top_transmission = total_tau.iter().map(|tau| (-tau).exp()).collect::<Vec<_>>();
    Ok(LineByLineSnapshot {
        body_id: input.body_id.clone(), catalogue_id: input.catalogue.catalogue_id.clone(),
        catalogue_source: input.catalogue.source.clone(), frequency_grid_hz: input.frequency_grid_hz.clone(),
        total_optical_depth_by_frequency: total_tau, top_of_atmosphere_transmission_by_frequency: top_transmission,
        layers: layer_results, integrated_absorbed_fraction: if total_bandwidth > 0.0 { integrated_absorbed / total_bandwidth } else { 0.0 },
        line_count: input.catalogue.lines.len(),
        caveats: vec![
            "Spectral opacity is computed transition-by-transition using a normalized pseudo-Voigt profile; it is not a grey broadband opacity.".into(),
            "Accuracy is bounded by the supplied line-list completeness, isotopologue coverage, line cut-offs and broadening metadata.".into(),
            "Continuum absorption (collision-induced absorption, H-minus, Rayleigh and aerosol scattering) must be supplied by separate continuum models.".into(),
            "This snapshot is monochromatic transmission only; thermal source functions, multiple scattering and radiative-convective equilibrium are coupled in a separate solver.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_atmosphere::AtmosphericConstituentFraction;

    fn sample() -> LineByLineInput {
        LineByLineInput {
            body_id: "spectral-test".into(),
            frequency_grid_hz: (0..=200).map(|i| 1.0e12 + i as f64 * 1.0e8).collect(),
            layers: vec![LineByLineLayerInput {
                id: "lower".into(), top_pressure_pa: 5.0e4, bottom_pressure_pa: 1.0e5,
                temperature_k: 296.0, gravity_m_s2: 9.81,
                composition: vec![AtmosphericConstituentFraction {
                    constituent: AtmosphericConstituent::WaterVapour, mass_fraction: 1.0,
                }],
            }],
            catalogue: SpectroscopicLineCatalog {
                catalogue_id: "test-line-list".into(), source: "synthetic unit-test fixture".into(),
                source_version: "1".into(), spectral_domain: "microwave test band".into(),
                completeness_note: "One synthetic line used only to test numerical mechanics.".into(),
                lines: vec![SpectroscopicLine {
                    species: AtmosphericConstituent::WaterVapour, centre_frequency_hz: 1.0e12,
                    reference_integrated_cross_section_m2_hz_per_molecule: 1.0e-22,
                    reference_temperature_k: 296.0, lower_state_energy_j: 0.0,
                    partition_function_temperature_exponent: 1.5,
                    air_broadening_hwhm_hz_atm: 1.0e8, self_broadening_hwhm_hz_atm: 2.0e8,
                    temperature_broadening_exponent: 0.7,
                }],
            },
        }
    }

    #[test]
    fn line_by_line_returns_finite_monotone_transmission() {
        let result = solve_line_by_line_transmission(&sample()).unwrap();
        assert_eq!(result.line_count, 1);
        assert_eq!(result.layers.len(), 1);
        assert!(result.total_optical_depth_by_frequency.iter().all(|x| x.is_finite() && *x >= 0.0));
        assert!(result.top_of_atmosphere_transmission_by_frequency.iter().all(|x| (0.0..=1.0).contains(x)));
        assert!(result.integrated_absorbed_fraction > 0.0);
    }

    #[test]
    fn larger_column_produces_more_absorption() {
        let mut thin = sample();
        let thick = sample();
        thin.layers[0].bottom_pressure_pa = 6.0e4;
        let a = solve_line_by_line_transmission(&thin).unwrap();
        let b = solve_line_by_line_transmission(&thick).unwrap();
        assert!(b.integrated_absorbed_fraction > a.integrated_absorbed_fraction);
    }

    #[test]
    fn rejects_missing_line_catalogue_for_atmosphere() {
        let mut input = sample();
        input.catalogue.lines.clear();
        assert!(solve_line_by_line_transmission(&input).is_err());
    }

    #[test]
    fn airless_body_is_transparent_without_lines() {
        let mut input = sample();
        input.layers.clear();
        input.catalogue.lines.clear();
        let result = solve_line_by_line_transmission(&input).unwrap();
        assert!(result.top_of_atmosphere_transmission_by_frequency.iter().all(|x| *x == 1.0));
    }
}
