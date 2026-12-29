//! Spectral line-by-line absorption for static PSFE atmospheric passports.
//!
//! This engine consumes versioned HITRAN/ExoMol-derived transition catalogues.
//! It never fabricates line positions, intensities, isotope abundances or partition
//! functions. HITRAN 160-character records can be converted with the parser below.
//! The line shape is a normalized pseudo-Voigt approximation; continuum absorption,
//! scattering and thermal source functions are separate coupled stages.
use serde::{Deserialize, Serialize};
use crate::planetary_atmosphere::AtmosphericConstituent;

const K_B: f64 = 1.380649e-23;
const H: f64 = 6.62607015e-34;
const C: f64 = 299_792_458.0;
const PI: f64 = std::f64::consts::PI;
const AVOGADRO: f64 = 6.02214076e23;
const STANDARD_ATMOSPHERE_PA: f64 = 101_325.0;
const SQRT_2_LN_2: f64 = 1.1774100225154747;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PartitionFunctionSample {
    pub temperature_k: f64,
    pub partition_function: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpectroscopicSpeciesMetadata {
    pub species: AtmosphericConstituent,
    pub isotopologue_id: String,
    pub molecular_mass_kg: f64,
    /// Target isotopologue abundance in the modeled atmosphere, not necessarily terrestrial.
    pub target_isotopic_abundance_fraction: f64,
    /// Tabulated Q(T), normally from HITRAN/TIPS or the ExoMol .pf file.
    pub partition_function: Vec<PartitionFunctionSample>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PerturberBroadeningCoefficient {
    pub perturber: AtmosphericConstituent,
    /// Lorentz HWHM per atm of this collider at the line reference temperature.
    pub hwhm_hz_atm: f64,
    pub reference_temperature_k: f64,
    pub temperature_exponent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpectroscopicLine {
    pub species: AtmosphericConstituent,
    pub isotopologue_id: String,
    pub centre_frequency_hz: f64,
    /// Integrated cross-section in m² Hz per molecule at reference temperature.
    pub reference_integrated_cross_section_m2_hz_per_molecule: f64,
    pub reference_temperature_k: f64,
    pub lower_state_energy_j: f64,
    /// The abundance already included in the source line intensity (HITRAN convention).
    pub reference_isotopic_abundance_fraction: f64,
    pub air_broadening_hwhm_hz_atm: f64,
    pub self_broadening_hwhm_hz_atm: f64,
    pub temperature_broadening_exponent: f64,
    pub pressure_shift_hz_atm: Option<f64>,
    /// Optional collider-specific data (e.g. H₂/He broadening for giant-planet atmospheres).
    /// If empty, the air coefficient is used for all foreign colliders and flagged.
    #[serde(default)]
    pub perturber_broadening: Vec<PerturberBroadeningCoefficient>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpectroscopicLineCatalog {
    pub catalogue_id: String,
    pub source: String,
    pub source_version: String,
    pub spectral_domain: String,
    pub completeness_note: String,
    pub species: Vec<SpectroscopicSpeciesMetadata>,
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
    /// Non-line continuum optical depth on the same frequency grid (e.g. CIA/clouds).
    pub continuum_optical_depth_by_frequency: Vec<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineByLineInput {
    pub body_id: String,
    /// Strictly increasing monochromatic frequency grid in Hz.
    pub frequency_grid_hz: Vec<f64>,
    /// Incident stellar spectral flux at the top of the modeled column, W m⁻² Hz⁻¹.
    pub incident_spectral_flux_w_m2_hz: Vec<f64>,
    pub surface_temperature_k: Option<f64>,
    pub additional_caveats: Vec<String>,
    pub layers: Vec<LineByLineLayerInput>,
    pub catalogue: SpectroscopicLineCatalog,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineByLineLayerSpectrum {
    pub layer_id: String,
    pub optical_depth_by_frequency: Vec<f64>,
    pub transmission_by_frequency: Vec<f64>,
    pub species_mean_optical_depth: Vec<(AtmosphericConstituent, f64)>,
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
    pub incident_band_flux_w_m2: f64,
    pub absorbed_band_flux_w_m2: f64,
    pub outgoing_thermal_band_flux_w_m2: f64,
    pub downward_thermal_band_flux_w_m2: f64,
    pub outgoing_thermal_spectrum_w_m2_hz: Vec<f64>,
    pub downward_thermal_spectrum_w_m2_hz: Vec<f64>,
    pub integrated_absorbed_fraction: f64,
    pub line_count: usize,
    pub applied_line_count: usize,
    pub used_foreign_broadening_fallback: bool,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HitranRecordContext {
    pub molecule_id: u8,
    pub isotopologue_number: u8,
    pub species: AtmosphericConstituent,
    pub reference_isotopic_abundance_fraction: f64,
}

fn positive(v: f64, name: &str) -> Result<(), String> {
    if !v.is_finite() || v <= 0.0 { return Err(format!("{name} must be finite and positive.")); }
    Ok(())
}

fn non_negative(v:f64,name:&str)->Result<(),String>{
    if !v.is_finite() || v<0.0 {return Err(format!("{name} must be finite and non-negative."));}
    Ok(())
}

fn fraction(v: f64, name: &str) -> Result<(), String> {
    if !v.is_finite() || !(0.0..=1.0).contains(&v) {
        return Err(format!("{name} must be finite and in [0,1]."));
    }
    Ok(())
}

/// Convert a standard HITRAN 160-character .par record into SI line parameters.
/// The species mapping and terrestrial source isotope abundance are explicit inputs.
pub fn parse_hitran_160_character_record(
    record: &str,
    isotopologue_id: &str,
    context: HitranRecordContext,
) -> Result<SpectroscopicLine, String> {
    if record.len() < 67 { return Err("HITRAN .par record must contain at least 67 ASCII characters.".into()); }
    if isotopologue_id.trim().is_empty() { return Err("isotopologueId must not be empty.".into()); }
    fraction(context.reference_isotopic_abundance_fraction, "referenceIsotopicAbundanceFraction")?;
    if context.reference_isotopic_abundance_fraction <= 0.0 {
        return Err("HITRAN reference isotopic abundance must be positive.".into());
    }
    let molecule_id = record.get(0..2).ok_or("HITRAN molecule ID is missing.")?
        .trim().parse::<u8>().map_err(|_|"HITRAN molecule ID is invalid.")?;
    let isotopologue_number = record.get(2..3).ok_or("HITRAN isotopologue number is missing.")?
        .trim().parse::<u8>().map_err(|_|"HITRAN isotopologue number is invalid.")?;
    if molecule_id != context.molecule_id || isotopologue_number != context.isotopologue_number {
        return Err(format!("HITRAN record molecule/isotope {molecule_id}/{isotopologue_number} does not match requested {}/{}.",
            context.molecule_id,context.isotopologue_number));
    }
    let parse = |start: usize, end: usize, name: &str| -> Result<f64, String> {
        record.get(start..end).ok_or_else(|| format!("HITRAN record is missing {name}."))?
            .trim().parse::<f64>().map_err(|_| format!("HITRAN field {name} is not numeric."))
    };
    // HITRAN layout: molecule[0:2], isotope[2:3], nu[3:15], S[15:25],
    // Einstein-A[25:35], gamma_air[35:40], gamma_self[40:45],
    // E_lower[45:55], n_air[55:59], delta_air[59:67].
    let wavenumber_cm = parse(3, 15, "line position")?;
    let intensity_cm_per_molecule = parse(15, 25, "line intensity")?;
    let gamma_air_cm_atm = parse(35, 40, "air width")?;
    let gamma_self_cm_atm = parse(40, 45, "self width")?;
    let lower_energy_cm = parse(45, 55, "lower-state energy")?;
    let temperature_exponent = parse(55, 59, "air temperature exponent")?;
    let pressure_shift_cm_atm = parse(59, 67, "air pressure shift")?;
    for (value, name) in [
        (wavenumber_cm, "line position"), (intensity_cm_per_molecule, "line intensity"),
        (gamma_air_cm_atm, "air width"), (gamma_self_cm_atm, "self width"),
    ] { positive(value, name)?; }
    if !lower_energy_cm.is_finite() || lower_energy_cm < 0.0
        || !temperature_exponent.is_finite() || !pressure_shift_cm_atm.is_finite() {
        return Err("HITRAN line contains invalid lower-state or broadening metadata.".into());
    }
    // S_HITRAN is cm/molecule. d(nu_Hz) = 100*c*d(nu_cm^-1), and
    // sigma_m2 = 1e-4*sigma_cm2, hence integral S_SI = 1e-2*c*S_HITRAN.
    Ok(SpectroscopicLine {
        species: context.species,
        isotopologue_id: isotopologue_id.to_owned(),
        centre_frequency_hz: wavenumber_cm * 100.0 * C,
        reference_integrated_cross_section_m2_hz_per_molecule: intensity_cm_per_molecule * 1.0e-2 * C,
        reference_temperature_k: 296.0,
        lower_state_energy_j: lower_energy_cm * 100.0 * H * C,
        reference_isotopic_abundance_fraction: context.reference_isotopic_abundance_fraction,
        air_broadening_hwhm_hz_atm: gamma_air_cm_atm * 100.0 * C,
        self_broadening_hwhm_hz_atm: gamma_self_cm_atm * 100.0 * C,
        temperature_broadening_exponent: temperature_exponent,
        pressure_shift_hz_atm: Some(pressure_shift_cm_atm * 100.0 * C),
        perturber_broadening: Vec::new(),
    })
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExomolStateRecord {
    pub state_id: u64,
    pub energy_wavenumber_cm: f64,
    pub degeneracy: f64,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExomolTransitionRecord {
    pub upper_state_id: u64,
    pub lower_state_id: u64,
    pub einstein_a_s: f64,
}

/// Parse the first three whitespace-delimited columns of an ExoMol .states record.
pub fn parse_exomol_state_record(record: &str) -> Result<ExomolStateRecord,String> {
    let fields=record.split_whitespace().collect::<Vec<_>>();
    if fields.len()<3 { return Err("ExoMol .states record needs state ID, energy and degeneracy.".into()); }
    let state_id=fields[0].parse::<u64>().map_err(|_|"ExoMol state ID is invalid.")?;
    let energy=fields[1].parse::<f64>().map_err(|_|"ExoMol state energy is invalid.")?;
    let degeneracy=fields[2].parse::<f64>().map_err(|_|"ExoMol state degeneracy is invalid.")?;
    if !energy.is_finite() || energy<0.0 || !degeneracy.is_finite() || degeneracy<=0.0 {
        return Err("ExoMol state energy/degeneracy is outside its physical domain.".into());
    }
    Ok(ExomolStateRecord{state_id,energy_wavenumber_cm:energy,degeneracy})
}

/// Parse the first three whitespace-delimited columns of an ExoMol .trans record.
pub fn parse_exomol_transition_record(record: &str) -> Result<ExomolTransitionRecord,String> {
    let fields=record.split_whitespace().collect::<Vec<_>>();
    if fields.len()<3 { return Err("ExoMol .trans record needs upper ID, lower ID and Einstein A.".into()); }
    let upper=fields[0].parse::<u64>().map_err(|_|"ExoMol upper-state ID is invalid.")?;
    let lower=fields[1].parse::<u64>().map_err(|_|"ExoMol lower-state ID is invalid.")?;
    let einstein_a=fields[2].parse::<f64>().map_err(|_|"ExoMol Einstein A is invalid.")?;
    positive(einstein_a,"exomol.einsteinA")?;
    if upper==lower { return Err("ExoMol transition upper and lower state IDs must differ.".into()); }
    Ok(ExomolTransitionRecord{upper_state_id:upper,lower_state_id:lower,einstein_a_s:einstein_a})
}

/// Parse a two-column ExoMol .pf partition-function table.
pub fn parse_exomol_partition_function(text: &str) -> Result<Vec<PartitionFunctionSample>,String> {
    let mut samples=Vec::new();
    for (line_index,line) in text.lines().enumerate() {
        let trimmed=line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!') { continue; }
        let fields=trimmed.split_whitespace().collect::<Vec<_>>();
        if fields.len()<2 { continue; }
        let temperature=match fields[0].parse::<f64>() {
            Ok(value)=>value,
            Err(_) if samples.is_empty()=>continue,
            Err(_)=>return Err(format!("ExoMol .pf line {} has an invalid temperature.",line_index+1)),
        };
        let q=fields[1].parse::<f64>().map_err(|_|format!("ExoMol .pf line {} has an invalid Q(T).",line_index+1))?;
        positive(temperature,"exomol.partitionFunction.temperatureK")?;
        positive(q,"exomol.partitionFunction.Q")?;
        if samples.last().map(|sample:&PartitionFunctionSample|temperature<=sample.temperature_k).unwrap_or(false) {
            return Err("ExoMol .pf temperatures must be strictly increasing.".into());
        }
        samples.push(PartitionFunctionSample{temperature_k:temperature,partition_function:q});
    }
    if samples.len()<2 { return Err("ExoMol .pf file must contain at least two numeric samples.".into()); }
    Ok(samples)
}


/// One quantum-number-dependent entry from an ExoMol .broad file.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExomolBroadeningEntry {
    pub code: String,
    pub j_lower: u32,
    pub j_upper: Option<u32>,
    /// Lorentz HWHM in cm^-1/bar at the table reference temperature.
    pub hwhm_cm_inv_bar: f64,
    pub temperature_exponent: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ExomolBroadeningTable {
    pub perturber: AtmosphericConstituent,
    pub reference_temperature_k: f64,
    pub entries: Vec<ExomolBroadeningEntry>,
}

/// Parse ExoMol's hierarchical a1 (J''/J') and a0 (J'' only) broadening table.
pub fn parse_exomol_broadening_table(
    text: &str,
    perturber: AtmosphericConstituent,
    reference_temperature_k: f64,
) -> Result<ExomolBroadeningTable, String> {
    positive(reference_temperature_k, "exomol.broadening.referenceTemperatureK")?;
    let mut entries = Vec::new();
    for (line_index, line) in text.lines().enumerate() {
        let fields = line.split_whitespace().collect::<Vec<_>>();
        if fields.is_empty() || fields[0].starts_with('#') || fields[0].starts_with('!') {
            continue;
        }
        if fields.len() < 4 {
            return Err(format!("ExoMol .broad line {} has fewer than four fields.", line_index + 1));
        }
        let code = fields[0].to_owned();
        if code != "a0" && code != "a1" {
            continue;
        }
        let gamma = fields[1].parse::<f64>()
            .map_err(|_| format!("ExoMol .broad line {} has invalid gamma.", line_index + 1))?;
        let exponent = fields[2].parse::<f64>()
            .map_err(|_| format!("ExoMol .broad line {} has invalid temperature exponent.", line_index + 1))?;
        let j_lower = fields[3].parse::<u32>()
            .map_err(|_| format!("ExoMol .broad line {} has invalid lower J.", line_index + 1))?;
        let j_upper = if code == "a1" {
            Some(fields.get(4).ok_or_else(|| format!("ExoMol a1 broadening line {} requires upper J.", line_index + 1))?
                .parse::<u32>().map_err(|_| format!("ExoMol .broad line {} has invalid upper J.", line_index + 1))?)
        } else {
            None
        };
        if !gamma.is_finite() || gamma <= 0.0 || !exponent.is_finite() || exponent < 0.0 {
            return Err(format!("ExoMol .broad line {} has non-physical broadening data.", line_index + 1));
        }
        entries.push(ExomolBroadeningEntry {
            code, j_lower, j_upper, hwhm_cm_inv_bar: gamma, temperature_exponent: exponent,
        });
    }
    if !entries.iter().any(|entry| entry.code == "a0") {
        return Err("ExoMol .broad table requires at least one a0 J'' fallback entry.".into());
    }
    Ok(ExomolBroadeningTable { perturber, reference_temperature_k, entries })
}

fn exomol_broadening_for_transition(
    table: &ExomolBroadeningTable,
    j_lower: u32,
    j_upper: u32,
) -> Result<(PerturberBroadeningCoefficient, bool), String> {
    let exact = table.entries.iter().find(|entry|
        entry.code == "a1" && entry.j_lower == j_lower && entry.j_upper == Some(j_upper)
    );
    let lower_j = table.entries.iter().find(|entry|
        entry.code == "a0" && entry.j_lower == j_lower
    );
    let highest_j = table.entries.iter().filter(|entry| entry.code == "a0")
        .max_by_key(|entry| entry.j_lower);
    let (entry, used_high_j_fallback) = if let Some(entry) = exact {
        (entry, false)
    } else if let Some(entry) = lower_j {
        (entry, false)
    } else if let Some(entry) = highest_j {
        (entry, true)
    } else {
        return Err(format!("No ExoMol broadening entry for perturber {:?}, J''={j_lower}.", table.perturber));
    };
    // ExoMol gamma is cm^-1/bar at 1 bar; the solver stores Hz/atm.
    let hwhm_hz_atm = entry.hwhm_cm_inv_bar * 100.0 * C * 1.01325;
    Ok((PerturberBroadeningCoefficient {
        perturber: table.perturber,
        hwhm_hz_atm,
        reference_temperature_k: table.reference_temperature_k,
        temperature_exponent: entry.temperature_exponent,
    }, used_high_j_fallback))
}

/// Import ExoMolHR CSV line intensities together with the matching ExoMol .pf and
/// collider-specific .broad files. The CSV line strengths are converted from
/// cm^-1/(molecule cm^-2) to m² Hz/molecule without inventing line positions.
pub fn build_exomolhr_csv_catalogue(
    catalogue_id: &str,
    source_version: &str,
    spectral_domain: &str,
    completeness_note: &str,
    species: AtmosphericConstituent,
    isotopologue_id: &str,
    molecular_mass_kg_per_molecule: f64,
    target_isotopic_abundance_fraction: f64,
    reference_temperature_k: f64,
    partition_function_text: &str,
    h2_broadening_text: &str,
    he_broadening_text: &str,
    csv_text: &str,
) -> Result<SpectroscopicLineCatalog, String> {
    if catalogue_id.trim().is_empty() || isotopologue_id.trim().is_empty() {
        return Err("ExoMolHR catalogue and isotopologue IDs must not be empty.".into());
    }
    positive(molecular_mass_kg_per_molecule, "exomolhr.molecularMassKgPerMolecule")?;
    positive(target_isotopic_abundance_fraction, "exomolhr.targetIsotopicAbundanceFraction")?;
    positive(reference_temperature_k, "exomolhr.referenceTemperatureK")?;
    let partition_function = parse_exomol_partition_function(partition_function_text)?;
    let h2_table = parse_exomol_broadening_table(
        h2_broadening_text, AtmosphericConstituent::Hydrogen, 296.0,
    )?;
    let he_table = parse_exomol_broadening_table(
        he_broadening_text, AtmosphericConstituent::Helium, 296.0,
    )?;
    let mut lines = Vec::new();
    let mut high_j_fallback_count = 0usize;
    for (line_index, raw_line) in csv_text.lines().enumerate() {
        let trimmed = raw_line.trim();
        if trimmed.is_empty() { continue; }
        if line_index == 0 && trimmed.to_ascii_lowercase().starts_with("nu,") { continue; }
        let fields = trimmed.split(',').map(str::trim).collect::<Vec<_>>();
        if fields.len() < 10 {
            return Err(format!("ExoMolHR CSV line {} has fewer than ten columns.", line_index + 1));
        }
        let parse = |index: usize, label: &str| -> Result<f64, String> {
            fields[index].trim_matches('"').parse::<f64>()
                .map_err(|_| format!("ExoMolHR CSV line {} has invalid {label}.", line_index + 1))
        };
        let wavenumber_cm = parse(0, "wavenumber")?;
        let intensity_cm_per_molecule = parse(1, "integrated intensity")?;
        let lower_energy_cm = parse(5, "lower-state energy")?;
        let einstein_a_s = parse(4, "Einstein A")?;
        let j_upper = fields[8].parse::<u32>()
            .map_err(|_| format!("ExoMolHR CSV line {} has invalid upper J.", line_index + 1))?;
        let j_lower = fields[9].parse::<u32>()
            .map_err(|_| format!("ExoMolHR CSV line {} has invalid lower J.", line_index + 1))?;
        positive(wavenumber_cm, "exomolhr.wavenumberCm")?;
        positive(intensity_cm_per_molecule, "exomolhr.integratedIntensity")?;
        positive(einstein_a_s, "exomolhr.einsteinA")?;
        non_negative(lower_energy_cm, "exomolhr.lowerStateEnergyCm")?;
        let (h2, h2_fallback) = exomol_broadening_for_transition(&h2_table, j_lower, j_upper)?;
        let (he, he_fallback) = exomol_broadening_for_transition(&he_table, j_lower, j_upper)?;
        high_j_fallback_count += usize::from(h2_fallback || he_fallback);
        lines.push(SpectroscopicLine {
            species,
            isotopologue_id: isotopologue_id.to_owned(),
            centre_frequency_hz: wavenumber_cm * 100.0 * C,
            reference_integrated_cross_section_m2_hz_per_molecule: intensity_cm_per_molecule * C * 1.0e-2,
            reference_temperature_k,
            lower_state_energy_j: lower_energy_cm * 100.0 * H * C,
            reference_isotopic_abundance_fraction: 1.0,
            air_broadening_hwhm_hz_atm: 0.0,
            self_broadening_hwhm_hz_atm: 0.0,
            temperature_broadening_exponent: 0.0,
            pressure_shift_hz_atm: None,
            perturber_broadening: vec![h2, he],
        });
    }
    if lines.is_empty() {
        return Err("ExoMolHR CSV contains no usable spectral lines.".into());
    }
    lines.sort_by(|a, b| a.centre_frequency_hz.total_cmp(&b.centre_frequency_hz));
    let mut note = completeness_note.to_owned();
    note.push_str(" Line intensities are referenced to the supplied ExoMolHR temperature; H2/He broadening uses ExoMol .broad tables referenced to 296 K. Self-, N2-, O2- and CO2-broadening are not supplied by this catalogue.");
    if high_j_fallback_count > 0 {
        note.push_str(&format!(" {} lines used the highest available J'' a0 broadening fallback.", high_j_fallback_count));
    }
    let metadata = SpectroscopicSpeciesMetadata {
        species, isotopologue_id: isotopologue_id.to_owned(),
        molecular_mass_kg: molecular_mass_kg_per_molecule,
        target_isotopic_abundance_fraction,
        partition_function,
    };
    Ok(SpectroscopicLineCatalog {
        catalogue_id: catalogue_id.to_owned(),
        source: "ExoMolHR + ExoMol VT".into(),
        source_version: source_version.to_owned(),
        spectral_domain: spectral_domain.to_owned(),
        completeness_note: note,
        species: vec![metadata],
        lines,
    })
}

/// Convert an ExoMol transition (A coefficient plus upper/lower states) into the
/// integrated SI line strength used by the common line-by-line solver.
pub fn exomol_transition_to_spectroscopic_line(
    species: AtmosphericConstituent,
    isotopologue_id: &str,
    upper: ExomolStateRecord,
    lower: ExomolStateRecord,
    einstein_a_s: f64,
    metadata: &SpectroscopicSpeciesMetadata,
    reference_temperature_k: f64,
    air_broadening_hwhm_hz_atm: f64,
    self_broadening_hwhm_hz_atm: f64,
    temperature_broadening_exponent: f64,
    perturber_broadening: Vec<PerturberBroadeningCoefficient>,
) -> Result<SpectroscopicLine,String> {
    if metadata.species!=species || metadata.isotopologue_id!=isotopologue_id {
        return Err("ExoMol transition metadata does not match the requested species/isotopologue.".into());
    }
    positive(einstein_a_s,"exomol.einsteinA")?;
    positive(reference_temperature_k,"exomol.referenceTemperatureK")?;
    if !upper.degeneracy.is_finite() || upper.degeneracy<=0.0
        || !lower.energy_wavenumber_cm.is_finite() || lower.energy_wavenumber_cm<0.0
        || !upper.energy_wavenumber_cm.is_finite() || upper.energy_wavenumber_cm<=lower.energy_wavenumber_cm {
        return Err("ExoMol transition state energies or degeneracy are invalid.".into());
    }
    if !air_broadening_hwhm_hz_atm.is_finite() || air_broadening_hwhm_hz_atm<0.0
        || !self_broadening_hwhm_hz_atm.is_finite() || self_broadening_hwhm_hz_atm<0.0
        || !temperature_broadening_exponent.is_finite() {
        return Err("ExoMol broadening metadata is invalid.".into());
    }
    let wavenumber_cm=upper.energy_wavenumber_cm-lower.energy_wavenumber_cm;
    let q_ref=partition_function_at(metadata,reference_temperature_k)?;
    let c2_cm_k=H*C*100.0/K_B;
    let c_cm_s=C*100.0;
    let boltzmann=(-c2_cm_k*lower.energy_wavenumber_cm/reference_temperature_k).exp();
    let stimulated=1.0-(-c2_cm_k*wavenumber_cm/reference_temperature_k).exp();
    let strength_cm_per_molecule=einstein_a_s*upper.degeneracy*boltzmann*stimulated
        /(8.0*PI*c_cm_s*wavenumber_cm.powi(2)*q_ref);
    positive(strength_cm_per_molecule,"exomol.integratedLineStrength")?;
    Ok(SpectroscopicLine{
        species,isotopologue_id:isotopologue_id.to_owned(),
        centre_frequency_hz:wavenumber_cm*100.0*C,
        reference_integrated_cross_section_m2_hz_per_molecule:strength_cm_per_molecule*1.0e-2*C,
        reference_temperature_k,lower_state_energy_j:lower.energy_wavenumber_cm*100.0*H*C,
        // ExoMol line strengths are per isotopologue; natural abundance is applied
        // later through SpectroscopicSpeciesMetadata.targetIsotopicAbundanceFraction.
        reference_isotopic_abundance_fraction:1.0,
        air_broadening_hwhm_hz_atm,self_broadening_hwhm_hz_atm,
        temperature_broadening_exponent,pressure_shift_hz_atm:None,perturber_broadening,
    })
}

#[derive(Debug,Clone,Copy,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct LineByLineSpectralGridSpec {
    pub minimum_wavenumber_cm: f64,
    pub maximum_wavenumber_cm: f64,
    pub sample_count: usize,
}

#[derive(Debug,Clone,Copy,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct StellarBlackbodyBoundary {
    pub effective_temperature_k: f64,
    pub radius_m: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineByLineAtmosphereInventory {
    pub atmospheric_mass_kg: f64,
    pub species_mass_kg: crate::planetary_atmosphere::AtmosphericMassInventory,
}

pub fn build_line_by_line_input_from_calibration_inventory(
    body_id:&str,
    calibration:&crate::planetary_atmosphere_calibration::AtmosphericCalibrationSnapshot,
    atmosphere:&LineByLineAtmosphereInventory,
    surface_temperature_k:f64,
    stellar:StellarBlackbodyBoundary,
    orbital_distance_m:f64,
    catalogue:&SpectroscopicLineCatalog,
    grid:LineByLineSpectralGridSpec,
)->Result<LineByLineInput,String>{
    if body_id.trim().is_empty(){return Err("Line-by-line body ID must not be empty.".into());}
    positive(surface_temperature_k,"surfaceTemperatureK")?;
    positive(stellar.effective_temperature_k,"stellar.effectiveTemperatureK")?;
    positive(stellar.radius_m,"stellar.radiusM")?;
    positive(orbital_distance_m,"orbitalDistanceM")?;
    positive(grid.minimum_wavenumber_cm,"spectralGrid.minimumWavenumberCm")?;
    positive(grid.maximum_wavenumber_cm,"spectralGrid.maximumWavenumberCm")?;
    if grid.maximum_wavenumber_cm<=grid.minimum_wavenumber_cm || grid.sample_count<2 {
        return Err("Line-by-line spectral grid requires increasing wavenumber bounds and at least two samples.".into());
    }
    let frequency_grid_hz=(0..grid.sample_count).map(|index|{
        let fraction=index as f64/(grid.sample_count-1) as f64;
        (grid.minimum_wavenumber_cm
            +(grid.maximum_wavenumber_cm-grid.minimum_wavenumber_cm)*fraction)*100.0*C
    }).collect::<Vec<_>>();
    let geometric_dilution=(stellar.radius_m/orbital_distance_m).powi(2);
    let incident_spectral_flux_w_m2_hz=frequency_grid_hz.iter().map(|frequency|
        planck_hemispheric_flux_w_m2_hz(*frequency,stellar.effective_temperature_k)*geometric_dilution
    ).collect::<Vec<_>>();
    let inventory=&atmosphere.species_mass_kg;
    let total=atmosphere.atmospheric_mass_kg;
    let mut composition=Vec::new();
    if total>0.0 {
        let raw=[
            (crate::planetary_atmosphere::AtmosphericConstituent::Hydrogen,0.75*inventory.hydrogen_helium_kg/total),
            (crate::planetary_atmosphere::AtmosphericConstituent::Helium,0.25*inventory.hydrogen_helium_kg/total),
            (crate::planetary_atmosphere::AtmosphericConstituent::WaterVapour,inventory.water_vapour_kg/total),
            (crate::planetary_atmosphere::AtmosphericConstituent::CarbonDioxide,inventory.carbon_dioxide_kg/total),
            (crate::planetary_atmosphere::AtmosphericConstituent::Nitrogen,inventory.nitrogen_kg/total),
        ];
        let sum=raw.iter().map(|(_,fraction)|fraction.max(0.0)).sum::<f64>();
        if sum>0.0 {
            composition=raw.into_iter().filter_map(|(constituent,mass_fraction)|{
                let normalized=mass_fraction.max(0.0)/sum;
                (normalized>0.0).then_some(crate::planetary_atmosphere::AtmosphericConstituentFraction{
                    constituent,mass_fraction:normalized,
                })
            }).collect();
        }
    }
    let layers=if calibration.atmosphere_present {
        let mut calibration_layers=calibration.layers.iter().collect::<Vec<_>>();
        calibration_layers.sort_by(|a,b|a.top_pressure_pa.total_cmp(&b.top_pressure_pa));
        calibration_layers.into_iter().map(|layer|LineByLineLayerInput{
            id:format!("{body_id}-layer-{}",layer.index),
            top_pressure_pa:layer.top_pressure_pa,bottom_pressure_pa:layer.bottom_pressure_pa,
            temperature_k:0.5*(layer.top_temperature_k+layer.bottom_temperature_k),
            gravity_m_s2:calibration.surface_gravity_m_s2,composition:composition.clone(),
            continuum_optical_depth_by_frequency:vec![0.0;frequency_grid_hz.len()],
        }).collect()
    }else{Vec::new()};
    Ok(LineByLineInput{
        body_id:body_id.to_owned(),frequency_grid_hz,
        incident_spectral_flux_w_m2_hz,surface_temperature_k:Some(surface_temperature_k),
        additional_caveats:Vec::new(),layers,catalogue:catalogue.clone(),
    })
}

pub fn build_line_by_line_input_from_calibration(
    body_id:&str,
    calibration:&crate::planetary_atmosphere_calibration::AtmosphericCalibrationSnapshot,
    atmosphere:&crate::planetary_atmosphere::AtmosphereEvolutionSnapshot,
    surface_temperature_k:f64,
    stellar:StellarBlackbodyBoundary,
    orbital_distance_m:f64,
    catalogue:&SpectroscopicLineCatalog,
    grid:LineByLineSpectralGridSpec,
)->Result<LineByLineInput,String>{
    let inventory = LineByLineAtmosphereInventory {
        atmospheric_mass_kg: atmosphere.atmospheric_mass_kg,
        species_mass_kg: atmosphere.species_mass_kg.clone(),
    };
    build_line_by_line_input_from_calibration_inventory(
        body_id, calibration, &inventory, surface_temperature_k,
        stellar, orbital_distance_m, catalogue, grid,
    )
}

#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct HitranIsotopologueContext {
    pub record_context:HitranRecordContext,
    pub isotopologue_id:String,
}

#[derive(Debug,Clone,Copy,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct ExomolLineFilter {
    pub minimum_wavenumber_cm:f64,
    pub maximum_wavenumber_cm:f64,
    pub minimum_integrated_strength_m2_hz_per_molecule:f64,
    pub maximum_lines:Option<usize>,
}

#[derive(Debug,Clone,Copy,Serialize,Deserialize,PartialEq,Eq)]
#[serde(rename_all="kebab-case")]
pub struct CiaPair {
    pub first:crate::planetary_atmosphere::AtmosphericConstituent,
    pub second:crate::planetary_atmosphere::AtmosphericConstituent,
}

#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CollisionInducedAbsorptionDataset {
    pub pair_label:String,
    pub pair:CiaPair,
    pub minimum_wavenumber_cm:f64,
    pub maximum_wavenumber_cm:f64,
    pub temperature_k:f64,
    pub resolution_cm:f64,
    pub wavenumber_cm:Vec<f64>,
    pub coefficient_cm5_per_molecule2:Vec<f64>,
}

#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CollisionInducedAbsorptionCatalog {
    pub source:String,
    pub source_version:String,
    pub datasets:Vec<CollisionInducedAbsorptionDataset>,
}

pub fn parse_hitran_160_character_catalogue(
    text:&str,
    catalogue_id:&str,
    source:&str,
    source_version:&str,
    spectral_domain:&str,
    completeness_note:&str,
    species:Vec<SpectroscopicSpeciesMetadata>,
    contexts:&[HitranIsotopologueContext],
)->Result<SpectroscopicLineCatalog,String>{
    let mut lines=Vec::new();
    for (line_index,record) in text.lines().enumerate(){
        if record.trim().is_empty() || record.trim_start().starts_with('#'){continue;}
        if record.len()<3{return Err(format!("HITRAN catalogue line {} is shorter than its molecule/isotope header.",line_index+1));}
        let molecule_id=record.get(0..2).ok_or("HITRAN molecule ID is missing.")?
            .trim().parse::<u8>().map_err(|_|format!("HITRAN molecule ID is invalid on line {}.",line_index+1))?;
        let isotopologue_number=record.get(2..3).ok_or("HITRAN isotope number is missing.")?
            .trim().parse::<u8>().map_err(|_|format!("HITRAN isotope number is invalid on line {}.",line_index+1))?;
        let Some(context)=contexts.iter().find(|context|
            context.record_context.molecule_id==molecule_id
                && context.record_context.isotopologue_number==isotopologue_number) else {continue;};
        lines.push(parse_hitran_160_character_record(
            record,&context.isotopologue_id,context.record_context,
        ).map_err(|error|format!("HITRAN catalogue line {}: {error}",line_index+1))?);
    }
    if lines.is_empty(){return Err("HITRAN catalogue import produced no matching lines.".into());}
    lines.sort_by(|a,b|a.centre_frequency_hz.total_cmp(&b.centre_frequency_hz));
    Ok(SpectroscopicLineCatalog{
        catalogue_id:catalogue_id.to_owned(),source:source.to_owned(),source_version:source_version.to_owned(),
        spectral_domain:spectral_domain.to_owned(),completeness_note:completeness_note.to_owned(),species,lines,
    })
}

/// Build an ExoMol catalogue from one or more already range-filtered .trans
/// segments plus the matching .states and .pf files.
pub fn build_exomol_catalogue_from_text(
    catalogue_id:&str,
    source_version:&str,
    spectral_domain:&str,
    completeness_note:&str,
    species:AtmosphericConstituent,
    isotopologue_id:&str,
    mut metadata:SpectroscopicSpeciesMetadata,
    states_text:&str,
    transitions_text:&str,
    partition_function_text:&str,
    reference_temperature_k:f64,
    air_broadening_hwhm_hz_atm:f64,
    self_broadening_hwhm_hz_atm:f64,
    temperature_broadening_exponent:f64,
    perturber_broadening:Vec<PerturberBroadeningCoefficient>,
    filter:ExomolLineFilter,
)->Result<SpectroscopicLineCatalog,String>{
    non_negative(filter.minimum_wavenumber_cm,"exomol.filter.minimumWavenumberCm")?;
    positive(filter.maximum_wavenumber_cm,"exomol.filter.maximumWavenumberCm")?;
    if filter.maximum_wavenumber_cm<=filter.minimum_wavenumber_cm {
        return Err("ExoMol line filter maximum wavenumber must exceed its minimum.".into());
    }
    non_negative(filter.minimum_integrated_strength_m2_hz_per_molecule,"exomol.filter.minimumStrength")?;
    positive(reference_temperature_k,"exomol.referenceTemperatureK")?;
    if metadata.species!=species || metadata.isotopologue_id!=isotopologue_id {
        return Err("ExoMol species metadata does not match the requested isotopologue.".into());
    }
    metadata.partition_function=parse_exomol_partition_function(partition_function_text)?;
    let mut transitions=Vec::new();
    let mut required_states=std::collections::HashSet::new();
    for (line_index,line) in transitions_text.lines().enumerate(){
        let trimmed=line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!'){continue;}
        let transition=parse_exomol_transition_record(trimmed)
            .map_err(|error|format!("ExoMol transition line {}: {error}",line_index+1))?;
        required_states.insert(transition.upper_state_id);
        required_states.insert(transition.lower_state_id);
        transitions.push(transition);
    }
    if transitions.is_empty(){return Err("ExoMol transition segment contains no transitions.".into());}
    let mut states=std::collections::HashMap::new();
    for (line_index,line) in states_text.lines().enumerate(){
        let trimmed=line.trim();
        if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('!'){continue;}
        let state=parse_exomol_state_record(trimmed)
            .map_err(|error|format!("ExoMol state line {}: {error}",line_index+1))?;
        if required_states.contains(&state.state_id){states.insert(state.state_id,state);}
    }
    let mut lines=Vec::new();
    for transition in transitions {
        let Some(upper)=states.get(&transition.upper_state_id).copied() else {continue;};
        let Some(lower)=states.get(&transition.lower_state_id).copied() else {continue;};
        let wavenumber=upper.energy_wavenumber_cm-lower.energy_wavenumber_cm;
        if wavenumber<filter.minimum_wavenumber_cm || wavenumber>filter.maximum_wavenumber_cm {continue;}
        let line=exomol_transition_to_spectroscopic_line(
            species,isotopologue_id,upper,lower,transition.einstein_a_s,&metadata,
            reference_temperature_k,air_broadening_hwhm_hz_atm,self_broadening_hwhm_hz_atm,
            temperature_broadening_exponent,perturber_broadening.clone(),
        )?;
        if line.reference_integrated_cross_section_m2_hz_per_molecule
            < filter.minimum_integrated_strength_m2_hz_per_molecule {continue;}
        lines.push(line);
        if filter.maximum_lines.map(|limit|lines.len()>=limit).unwrap_or(false){break;}
    }
    if lines.is_empty(){return Err("ExoMol catalogue import produced no lines in the requested spectral window.".into());}
    lines.sort_by(|a,b|a.centre_frequency_hz.total_cmp(&b.centre_frequency_hz));
    Ok(SpectroscopicLineCatalog{
        catalogue_id:catalogue_id.to_owned(),source:"ExoMol".into(),source_version:source_version.to_owned(),
        spectral_domain:spectral_domain.to_owned(),completeness_note:completeness_note.to_owned(),
        species:vec![metadata],lines,
    })
}

fn parse_cia_pair(label:&str)->Result<CiaPair,String>{
    use crate::planetary_atmosphere::AtmosphericConstituent as A;
    let normalized=label.trim().replace('−',"-").replace(' ',"");
    let (first,second)=match normalized.as_str(){
        "H2-H2"=>(A::Hydrogen,A::Hydrogen),
        "H2-He"=>(A::Hydrogen,A::Helium),
        "H2-N2"=>(A::Hydrogen,A::Nitrogen),
        "N2-H2"=>(A::Nitrogen,A::Hydrogen),
        "H2-CH4"=>(A::Hydrogen,A::Methane),
        "CO2-H2"=>(A::CarbonDioxide,A::Hydrogen),
        "CO2-CO2"=>(A::CarbonDioxide,A::CarbonDioxide),
        "CO2-He"=>(A::CarbonDioxide,A::Helium),
        "N2-N2"=>(A::Nitrogen,A::Nitrogen),
        "N2-H2O"=>(A::Nitrogen,A::WaterVapour),
        "CO2-H2O"=>(A::CarbonDioxide,A::WaterVapour),
        _=>return Err(format!("Unsupported HITRAN CIA collision pair '{label}'.")),
    };
    Ok(CiaPair{first,second})
}

fn parse_cia_float(value:&str)->Result<f64,String>{
    value.trim().replace('D',"E").replace('d',"e").parse::<f64>()
        .map_err(|_|format!("Invalid HITRAN CIA numeric field '{value}'."))
}

pub fn parse_hitran_cia_catalogue(text:&str,source_version:&str)->Result<CollisionInducedAbsorptionCatalog,String>{
    let mut iterator=text.lines().peekable();
    let mut datasets=Vec::new();
    while let Some(header)=iterator.next(){
        if header.trim().is_empty() || header.trim_start().starts_with('#'){continue;}
        if header.len()<70{continue;}
        let pair_label=header.get(0..20).unwrap_or("").trim();
        let parsed_header=(||->Option<(f64,f64,usize,f64,f64)>{
            Some((
                parse_cia_float(header.get(20..30)?).ok()?,
                parse_cia_float(header.get(30..40)?).ok()?,
                header.get(40..47)?.trim().parse().ok()?,
                parse_cia_float(header.get(47..54)?).ok()?,
                parse_cia_float(header.get(64..70)?).ok()?,
            ))
        })();
        let Some((minimum,maximum,point_count,temperature,resolution))=parsed_header else {continue;};
        if point_count<2 || maximum<=minimum || temperature<=0.0 {
            return Err(format!("Invalid HITRAN CIA header for pair '{pair_label}'."));
        }
        let pair=parse_cia_pair(pair_label)?;
        let mut wavenumber_cm=Vec::with_capacity(point_count);
        let mut coefficient=Vec::with_capacity(point_count);
        while wavenumber_cm.len()<point_count {
            let data_line=iterator.next().ok_or_else(||format!(
                "HITRAN CIA dataset '{pair_label}' ended before all {point_count} points were read."
            ))?;
            let values=data_line.split_whitespace().take(2).collect::<Vec<_>>();
            if values.len()!=2{continue;}
            let wave=parse_cia_float(values[0])?;
            let value=parse_cia_float(values[1])?;
            if !wave.is_finite() || !value.is_finite() || value<0.0 {
                return Err("HITRAN CIA data contain non-finite or negative values.".into());
            }
            if wavenumber_cm.last().map(|previous|wave<=*previous).unwrap_or(false) {
                return Err("HITRAN CIA wavenumber samples must be strictly increasing.".into());
            }
            wavenumber_cm.push(wave);coefficient.push(value);
        }
        datasets.push(CollisionInducedAbsorptionDataset{
            pair_label:pair_label.to_owned(),pair,minimum_wavenumber_cm:minimum,
            maximum_wavenumber_cm:maximum,temperature_k:temperature,resolution_cm:resolution,
            wavenumber_cm,coefficient_cm5_per_molecule2:coefficient,
        });
    }
    if datasets.is_empty(){return Err("HITRAN CIA parser found no valid temperature/spectral datasets.".into());}
    Ok(CollisionInducedAbsorptionCatalog{source:"HITRAN CIA".into(),source_version:source_version.into(),datasets})
}

fn interpolate_cia_spectral(dataset:&CollisionInducedAbsorptionDataset,wavenumber_cm:f64)->Option<f64>{
    if wavenumber_cm<dataset.minimum_wavenumber_cm || wavenumber_cm>dataset.maximum_wavenumber_cm{return None;}
    let index=dataset.wavenumber_cm.partition_point(|value|*value<wavenumber_cm);
    if index==0{return dataset.coefficient_cm5_per_molecule2.first().copied();}
    if index>=dataset.wavenumber_cm.len(){return dataset.coefficient_cm5_per_molecule2.last().copied();}
    let x0=dataset.wavenumber_cm[index-1];let x1=dataset.wavenumber_cm[index];
    let y0=dataset.coefficient_cm5_per_molecule2[index-1];let y1=dataset.coefficient_cm5_per_molecule2[index];
    let fraction=(wavenumber_cm-x0)/(x1-x0);
    Some(y0+(y1-y0)*fraction)
}

fn interpolate_cia_coefficient(
    catalogue:&CollisionInducedAbsorptionCatalog,pair:CiaPair,temperature_k:f64,wavenumber_cm:f64,
)->Option<(f64,bool)>{
    let mut samples=catalogue.datasets.iter().filter(|dataset|dataset.pair==pair)
        .filter_map(|dataset|interpolate_cia_spectral(dataset,wavenumber_cm)
            .map(|coefficient|(dataset.temperature_k,coefficient,dataset.resolution_cm)))
        .collect::<Vec<_>>();
    if samples.is_empty(){return None;}
    samples.sort_by(|a,b|a.0.total_cmp(&b.0));
    let mut unique:Vec<(f64,f64,f64)>=Vec::new();
    for sample in samples{
        if let Some(last)=unique.last_mut(){
            if (last.0-sample.0).abs()<1.0e-9 {
                if sample.2<last.2{*last=sample;}
                continue;
            }
        }
        unique.push(sample);
    }
    let lower=unique.iter().filter(|sample|sample.0<=temperature_k).last().copied();
    let upper=unique.iter().find(|sample|sample.0>=temperature_k).copied();
    match (lower,upper){
        (Some(low),Some(high)) if (high.0-low.0).abs()>1.0e-9=>{
            let fraction=((temperature_k-low.0)/(high.0-low.0)).clamp(0.0,1.0);
            Some((low.1+(high.1-low.1)*fraction,false))
        },
        (Some(exact),_) if (exact.0-temperature_k).abs()<1.0e-9=>Some((exact.1,false)),
        (_,Some(exact)) if (exact.0-temperature_k).abs()<1.0e-9=>Some((exact.1,false)),
        (Some(nearest),None)=>Some((nearest.1,true)),
        (None,Some(nearest))=>Some((nearest.1,true)),
        _=>None,
    }
}

/// Convert HITRAN CIA coefficients (cm^5 molecule^-2) into per-layer optical depth.
pub fn build_cia_continuum_optical_depth(
    catalogue:&CollisionInducedAbsorptionCatalog,
    frequency_grid_hz:&[f64],
    layer:&LineByLineLayerInput,
)->Result<(Vec<f64>,Vec<String>),String>{
    positive(layer.top_pressure_pa,"cia.layer.topPressurePa")?;
    positive(layer.bottom_pressure_pa,"cia.layer.bottomPressurePa")?;
    positive(layer.temperature_k,"cia.layer.temperatureK")?;
    positive(layer.gravity_m_s2,"cia.layer.gravityMS2")?;
    if layer.bottom_pressure_pa<=layer.top_pressure_pa{return Err("CIA layer pressure thickness must be positive.".into());}
    let mut mass_sum=0.0;let mut inverse_mu=0.0;
    for item in &layer.composition{
        fraction(item.mass_fraction,"cia.layer.composition.massFraction")?;
        mass_sum+=item.mass_fraction;
        inverse_mu+=item.mass_fraction/item.constituent.molar_mass_kg_per_mol();
    }
    if (mass_sum-1.0).abs()>1.0e-6 || inverse_mu<=0.0{return Err("CIA layer mass fractions must sum to one.".into());}
    let mole_fractions=layer.composition.iter().map(|item|(
        item.constituent,item.mass_fraction/item.constituent.molar_mass_kg_per_mol()/inverse_mu
    )).collect::<Vec<_>>();
    let mole_fraction=|species:crate::planetary_atmosphere::AtmosphericConstituent|{
        mole_fractions.iter().find(|(candidate,_)|*candidate==species).map(|(_,fraction)|*fraction).unwrap_or(0.0)
    };
    let mean_molar_mass=1.0/inverse_mu;
    let mean_particle_mass=mean_molar_mass/AVOGADRO;
    let mean_pressure=(layer.top_pressure_pa*layer.bottom_pressure_pa).sqrt();
    let total_number_density_cm3=mean_pressure/(K_B*layer.temperature_k)/1.0e6;
    let scale_height_m=K_B*layer.temperature_k/(mean_particle_mass*layer.gravity_m_s2);
    let thickness_cm=scale_height_m*(layer.bottom_pressure_pa/layer.top_pressure_pa).ln()*100.0;
    let mut tau=vec![0.0;frequency_grid_hz.len()];
    let mut caveats=Vec::new();
    if mean_pressure>1.0e8{caveats.push("CIA number densities use an ideal-gas layer closure above 100 MPa; a non-ideal H2/He/volatile EOS is still required.".into());}
    let mut pairs=Vec::new();
    for dataset in &catalogue.datasets{if !pairs.contains(&dataset.pair){pairs.push(dataset.pair);}}
    for (index,frequency) in frequency_grid_hz.iter().enumerate(){
        let wavenumber=*frequency/(100.0*C);
        for pair in &pairs{
            let x_first=mole_fraction(pair.first);let x_second=mole_fraction(pair.second);
            if x_first<=0.0 || x_second<=0.0{continue;}
            let Some((coefficient,extrapolated))=interpolate_cia_coefficient(
                catalogue,*pair,layer.temperature_k,wavenumber,
            ) else {continue;};
            if extrapolated{
                caveats.push(format!("CIA pair {:?}-{:?} used nearest-temperature extrapolation outside its tabulated range.",pair.first,pair.second));
            }
            tau[index]+=coefficient*(total_number_density_cm3*x_first)
                *(total_number_density_cm3*x_second)*thickness_cm;
        }
    }
    caveats.sort();caveats.dedup();
    Ok((tau,caveats))
}

pub fn build_line_by_line_input_from_calibration_with_cia(
    body_id:&str,
    calibration:&crate::planetary_atmosphere_calibration::AtmosphericCalibrationSnapshot,
    atmosphere:&crate::planetary_atmosphere::AtmosphereEvolutionSnapshot,
    surface_temperature_k:f64,
    stellar:StellarBlackbodyBoundary,
    orbital_distance_m:f64,
    catalogue:&SpectroscopicLineCatalog,
    cia_catalogue:&CollisionInducedAbsorptionCatalog,
    grid:LineByLineSpectralGridSpec,
)->Result<LineByLineInput,String>{
    let mut input=build_line_by_line_input_from_calibration(
        body_id,calibration,atmosphere,surface_temperature_k,stellar,orbital_distance_m,catalogue,grid,
    )?;
    let frequency_grid=input.frequency_grid_hz.clone();
    for layer in &mut input.layers{
        let (continuum,caveats)=build_cia_continuum_optical_depth(cia_catalogue,&frequency_grid,layer)?;
        layer.continuum_optical_depth_by_frequency=continuum;
        input.additional_caveats.extend(caveats);
    }
    input.additional_caveats.push(format!(
        "HITRAN CIA {} continuum opacity was applied to this spectral band.",cia_catalogue.source_version
    ));
    input.additional_caveats.sort();input.additional_caveats.dedup();
    Ok(input)
}

fn partition_function_at(metadata: &SpectroscopicSpeciesMetadata, temperature_k: f64) -> Result<f64, String> {
    positive(temperature_k, "partitionFunction.temperatureK")?;
    if metadata.partition_function.len() < 2 {
        return Err(format!("Isotopologue '{}' needs at least two partition-function samples.", metadata.isotopologue_id));
    }
    let samples = &metadata.partition_function;
    for (index, sample) in samples.iter().enumerate() {
        positive(sample.temperature_k, "partitionFunction.sample.temperatureK")?;
        positive(sample.partition_function, "partitionFunction.sample.partitionFunction")?;
        if index > 0 && sample.temperature_k <= samples[index - 1].temperature_k {
            return Err("Partition-function samples must be strictly ordered by temperature.".into());
        }
    }
    if temperature_k < samples[0].temperature_k || temperature_k > samples[samples.len() - 1].temperature_k {
        return Err(format!(
            "Temperature {temperature_k:.3} K is outside the tabulated partition-function range [{:.3}, {:.3}] K for '{}'.",
            samples[0].temperature_k, samples[samples.len() - 1].temperature_k, metadata.isotopologue_id
        ));
    }
    let upper = samples.iter().position(|sample| sample.temperature_k >= temperature_k)
        .unwrap_or(samples.len() - 1);
    if upper == 0 { return Ok(samples[0].partition_function); }
    let a = &samples[upper - 1];
    let b = &samples[upper];
    let weight = (temperature_k.ln() - a.temperature_k.ln())
        / (b.temperature_k.ln() - a.temperature_k.ln());
    Ok((a.partition_function.ln()
        + weight * (b.partition_function.ln() - a.partition_function.ln())).exp())
}

fn temperature_scaled_strength(
    line: &SpectroscopicLine,
    metadata: &SpectroscopicSpeciesMetadata,
    temperature_k: f64,
) -> Result<f64, String> {
    let q_ref = partition_function_at(metadata, line.reference_temperature_k)?;
    let q_temperature = partition_function_at(metadata, temperature_k)?;
    let boltzmann = (-line.lower_state_energy_j / K_B
        * (1.0 / temperature_k - 1.0 / line.reference_temperature_k)).exp();
    let stimulated_temperature = 1.0 - (-H * line.centre_frequency_hz / (K_B * temperature_k)).exp();
    let stimulated_reference = 1.0 - (-H * line.centre_frequency_hz / (K_B * line.reference_temperature_k)).exp();
    let isotope_scale = metadata.target_isotopic_abundance_fraction
        / line.reference_isotopic_abundance_fraction;
    let strength = line.reference_integrated_cross_section_m2_hz_per_molecule
        * (q_ref / q_temperature) * boltzmann
        * (stimulated_temperature / stimulated_reference) * isotope_scale;
    if !strength.is_finite() || strength <= 0.0 {
        return Err(format!("Temperature-scaled line strength became invalid for '{}'.", line.isotopologue_id));
    }
    Ok(strength)
}

fn planck_hemispheric_flux_w_m2_hz(frequency_hz:f64,temperature_k:f64)->f64 {
    if temperature_k<=0.0 { return 0.0; }
    let x=H*frequency_hz/(K_B*temperature_k);
    if x>700.0 { return 0.0; }
    let denominator=if x<1.0e-6 { x } else { x.exp()-1.0 };
    if denominator<=0.0 { return 0.0; }
    PI*(2.0*H*frequency_hz.powi(3)/C.powi(2))/denominator
}

fn pseudo_voigt_profile(
    frequency_hz: f64,
    centre_hz: f64,
    temperature_k: f64,
    molecular_mass_kg: f64,
    lorentz_hwhm_hz: f64,
) -> f64 {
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

fn line_broadening_hwhm(
    line: &SpectroscopicLine,
    composition: &[(AtmosphericConstituent, f64)],
    pressure_pa: f64,
    temperature_k: f64,
) -> (f64, bool) {
    let pressure_atm = pressure_pa / STANDARD_ATMOSPHERE_PA;
    let self_fraction = composition.iter().find(|(species, _)| *species == line.species)
        .map(|(_, fraction)| *fraction).unwrap_or(0.0);
    let temperature_factor = (line.reference_temperature_k / temperature_k)
        .powf(line.temperature_broadening_exponent);
    let mut gamma = line.self_broadening_hwhm_hz_atm * pressure_atm * self_fraction * temperature_factor;
    let mut used_fallback = false;
    if line.perturber_broadening.is_empty() {
        gamma += line.air_broadening_hwhm_hz_atm * pressure_atm
            * (1.0 - self_fraction).max(0.0) * temperature_factor;
        used_fallback = true;
    } else {
        for (perturber, mole_fraction) in composition {
            if *perturber == line.species || *mole_fraction <= 0.0 { continue; }
            if let Some(coefficient) = line.perturber_broadening.iter()
                .find(|item| item.perturber == *perturber) {
                gamma += coefficient.hwhm_hz_atm * pressure_atm * mole_fraction
                    * (coefficient.reference_temperature_k / temperature_k).powf(coefficient.temperature_exponent);
            } else if line.air_broadening_hwhm_hz_atm > 0.0 {
                gamma += line.air_broadening_hwhm_hz_atm * pressure_atm * mole_fraction * temperature_factor;
                used_fallback = true;
            } else {
                // The catalogue has no measured coefficient for this atmospheric collider.
                // Do not silently treat the missing broadening as physically complete.
                used_fallback = true;
            }
        }
    }
    (gamma.max(1.0e-12), used_fallback)
}

/// Resolve monochromatic absorption transition-by-transition in each hydrostatic layer.
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct LineByLineSummarySnapshot {
    pub body_id:String,
    pub catalogue_id:String,
    pub catalogue_source:String,
    pub spectral_band_minimum_wavenumber_cm:f64,
    pub spectral_band_maximum_wavenumber_cm:f64,
    pub line_count:usize,
    pub applied_line_count:usize,
    pub mean_transmission:f64,
    pub maximum_optical_depth:f64,
    pub absorbed_band_flux_w_m2:f64,
    pub outgoing_thermal_band_flux_w_m2:f64,
    pub downward_thermal_band_flux_w_m2:f64,
    pub integrated_absorbed_fraction:f64,
    pub used_foreign_broadening_fallback:bool,
    pub caveats:Vec<String>,
}

impl LineByLineSnapshot {
    pub fn summary(&self)->LineByLineSummarySnapshot {
        let minimum=self.frequency_grid_hz.first().copied().unwrap_or(0.0)/(100.0*C);
        let maximum=self.frequency_grid_hz.last().copied().unwrap_or(0.0)/(100.0*C);
        let mean_transmission=if self.top_of_atmosphere_transmission_by_frequency.is_empty(){1.0}
            else{self.top_of_atmosphere_transmission_by_frequency.iter().sum::<f64>()
                /self.top_of_atmosphere_transmission_by_frequency.len() as f64};
        let maximum_optical_depth=self.total_optical_depth_by_frequency.iter().copied()
            .fold(0.0_f64,f64::max);
        LineByLineSummarySnapshot{
            body_id:self.body_id.clone(),catalogue_id:self.catalogue_id.clone(),
            catalogue_source:self.catalogue_source.clone(),
            spectral_band_minimum_wavenumber_cm:minimum,spectral_band_maximum_wavenumber_cm:maximum,
            line_count:self.line_count,applied_line_count:self.applied_line_count,
            mean_transmission,maximum_optical_depth,
            absorbed_band_flux_w_m2:self.absorbed_band_flux_w_m2,
            outgoing_thermal_band_flux_w_m2:self.outgoing_thermal_band_flux_w_m2,
            downward_thermal_band_flux_w_m2:self.downward_thermal_band_flux_w_m2,
            integrated_absorbed_fraction:self.integrated_absorbed_fraction,
            used_foreign_broadening_fallback:self.used_foreign_broadening_fallback,
            caveats:self.caveats.clone(),
        }
    }
}

pub fn solve_line_by_line_transmission(input: &LineByLineInput) -> Result<LineByLineSnapshot, String> {
    if input.body_id.trim().is_empty() { return Err("bodyId must not be empty.".into()); }
    if input.catalogue.catalogue_id.trim().is_empty() || input.catalogue.source.trim().is_empty()
        || input.catalogue.source_version.trim().is_empty() {
        return Err("Spectroscopic catalogue identity, source and version are required.".into());
    }
    if input.frequency_grid_hz.len() < 2 { return Err("At least two spectral frequency samples are required.".into()); }
    if input.incident_spectral_flux_w_m2_hz.len() != input.frequency_grid_hz.len() {
        return Err("Incident spectral flux must have the same length as the frequency grid.".into());
    }
    for (i, f) in input.frequency_grid_hz.iter().enumerate() {
        positive(*f, &format!("frequencyGridHz[{i}]"))?;
        if i > 0 && *f <= input.frequency_grid_hz[i - 1] {
            return Err("Frequency grid must be strictly increasing.".into());
        }
        let flux = input.incident_spectral_flux_w_m2_hz[i];
        if !flux.is_finite() || flux < 0.0 {
            return Err(format!("incidentSpectralFluxWm2Hz[{i}] must be finite and non-negative."));
        }
    }
    if input.layers.is_empty() {
        let mut incident_band_flux=0.0;
        let mut outgoing_spectrum=vec![0.0;input.frequency_grid_hz.len()];
        if let Some(surface_temperature)=input.surface_temperature_k {
            positive(surface_temperature,"surfaceTemperatureK")?;
            for (index,frequency) in input.frequency_grid_hz.iter().enumerate() {
                outgoing_spectrum[index]=planck_hemispheric_flux_w_m2_hz(*frequency,surface_temperature);
            }
        }
        for index in 0..input.frequency_grid_hz.len()-1 {
            let width=input.frequency_grid_hz[index+1]-input.frequency_grid_hz[index];
            incident_band_flux+=0.5*(input.incident_spectral_flux_w_m2_hz[index]
                +input.incident_spectral_flux_w_m2_hz[index+1])*width;
        }
        let mut outgoing_band_flux=0.0;
        for index in 0..outgoing_spectrum.len()-1 {
            let width=input.frequency_grid_hz[index+1]-input.frequency_grid_hz[index];
            outgoing_band_flux+=0.5*(outgoing_spectrum[index]+outgoing_spectrum[index+1])*width;
        }
        return Ok(LineByLineSnapshot {
            body_id: input.body_id.clone(), catalogue_id: input.catalogue.catalogue_id.clone(),
            catalogue_source: input.catalogue.source.clone(), frequency_grid_hz: input.frequency_grid_hz.clone(),
            total_optical_depth_by_frequency: vec![0.0; input.frequency_grid_hz.len()],
            top_of_atmosphere_transmission_by_frequency: vec![1.0; input.frequency_grid_hz.len()],
            layers: Vec::new(), incident_band_flux_w_m2: incident_band_flux, absorbed_band_flux_w_m2: 0.0,
            outgoing_thermal_band_flux_w_m2:outgoing_band_flux,downward_thermal_band_flux_w_m2:0.0,
            outgoing_thermal_spectrum_w_m2_hz:outgoing_spectrum,
            downward_thermal_spectrum_w_m2_hz:vec![0.0;input.frequency_grid_hz.len()],
            integrated_absorbed_fraction: 0.0, line_count: input.catalogue.lines.len(), applied_line_count:0,
            used_foreign_broadening_fallback: false,
            caveats: {
                let mut caveats=vec!["Airless or unresolved-trace body: no resolved atmospheric line absorption is applied; only the surface Planck spectrum is returned over the supplied band.".into()];
                caveats.extend(input.additional_caveats.clone());caveats
            },
        });
    }
    let surface_temperature_k=input.surface_temperature_k
        .ok_or("A non-airless line-by-line atmosphere requires a lower-boundary surface temperature.")?;
    positive(surface_temperature_k,"surfaceTemperatureK")?;
    if input.catalogue.lines.is_empty() {
        return Err("A non-airless atmosphere requires a measured/calculated spectroscopic line catalogue.".into());
    }
    for (i, species) in input.catalogue.species.iter().enumerate() {
        if species.isotopologue_id.trim().is_empty() { return Err(format!("catalogue.species[{i}] has an empty isotopologue ID.")); }
        positive(species.molecular_mass_kg, "species.molecularMassKg")?;
        fraction(species.target_isotopic_abundance_fraction, "species.targetIsotopicAbundanceFraction")?;
        if species.target_isotopic_abundance_fraction <= 0.0 {
            return Err("A represented isotopologue must have positive target abundance.".into());
        }
        let _ = partition_function_at(species, 296.0)?;
    }
    for (i, line) in input.catalogue.lines.iter().enumerate() {
        positive(line.centre_frequency_hz, &format!("catalogue.lines[{i}].centreFrequencyHz"))?;
        positive(line.reference_integrated_cross_section_m2_hz_per_molecule, "lineStrength")?;
        positive(line.reference_temperature_k, "lineReferenceTemperatureK")?;
        fraction(line.reference_isotopic_abundance_fraction, "line.referenceIsotopicAbundanceFraction")?;
        if line.reference_isotopic_abundance_fraction <= 0.0
            || !line.lower_state_energy_j.is_finite() || line.lower_state_energy_j < 0.0
            || !line.temperature_broadening_exponent.is_finite() {
            return Err(format!("Spectroscopic line {i} has invalid temperature/isotope metadata."));
        }
        if !line.air_broadening_hwhm_hz_atm.is_finite() || line.air_broadening_hwhm_hz_atm < 0.0
            || !line.self_broadening_hwhm_hz_atm.is_finite() || line.self_broadening_hwhm_hz_atm < 0.0 {
            return Err(format!("Spectroscopic line {i} has invalid pressure broadening."));
        }
        if !input.catalogue.species.iter().any(|item|
            item.species == line.species && item.isotopologue_id == line.isotopologue_id) {
            return Err(format!("No partition-function/mass metadata for line isotopologue '{}'.", line.isotopologue_id));
        }
        for coefficient in &line.perturber_broadening {
            if !coefficient.hwhm_hz_atm.is_finite() || coefficient.hwhm_hz_atm < 0.0
                || !coefficient.temperature_exponent.is_finite() {
                return Err("Collider-specific broadening coefficient is invalid.".into());
            }
        }
    }

    let nfreq = input.frequency_grid_hz.len();
    let mut total_tau = vec![0.0; nfreq];
    let mut layer_results = Vec::with_capacity(input.layers.len());
    let mut previous_bottom: Option<f64> = None;
    let mut applied_line_ids=std::collections::HashSet::new();
    let mut used_fallback = false;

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
        for item in &layer.composition {
            fraction(item.mass_fraction, "layer.composition.massFraction")?;
            mass_sum += item.mass_fraction;
            inverse_mu += item.mass_fraction / item.constituent.molar_mass_kg_per_mol();
        }
        if (mass_sum - 1.0).abs() > 1.0e-6 || inverse_mu <= 0.0 {
            return Err("Atmospheric mass fractions must sum to one.".into());
        }
        let mole_fractions = layer.composition.iter().map(|item| (
            item.constituent,
            item.mass_fraction / item.constituent.molar_mass_kg_per_mol() / inverse_mu,
        )).collect::<Vec<_>>();
        let mean_molar_mass = 1.0 / inverse_mu;
        let column_mass_kg_m2 = (layer.bottom_pressure_pa - layer.top_pressure_pa) / layer.gravity_m_s2;
        let total_molecule_column = column_mass_kg_m2 / mean_molar_mass * AVOGADRO;
        let mean_pressure_pa = (layer.top_pressure_pa * layer.bottom_pressure_pa).sqrt();
        if !layer.continuum_optical_depth_by_frequency.is_empty()
            && layer.continuum_optical_depth_by_frequency.len()!=nfreq {
            return Err("Continuum optical-depth grid must match the line-by-line frequency grid.".into());
        }
        if layer.continuum_optical_depth_by_frequency.iter().any(|tau|!tau.is_finite()||*tau<0.0) {
            return Err("Continuum optical depth must be finite and non-negative.".into());
        }
        let mut layer_tau = if layer.continuum_optical_depth_by_frequency.is_empty() {
            vec![0.0;nfreq]
        } else {layer.continuum_optical_depth_by_frequency.clone()};
        let mut species_tau = Vec::new();

        for (line_index,line) in input.catalogue.lines.iter().enumerate() {
            let metadata = input.catalogue.species.iter().find(|item|
                item.species == line.species && item.isotopologue_id == line.isotopologue_id)
                .expect("line metadata validated before layer loop");
            let species_mole_fraction = mole_fractions.iter()
                .find(|(species, _)| *species == line.species)
                .map(|(_, value)| *value).unwrap_or(0.0);
            if species_mole_fraction <= 0.0 { continue; }
            let number_column = total_molecule_column * species_mole_fraction
                * metadata.target_isotopic_abundance_fraction;
            let strength = temperature_scaled_strength(line, metadata, layer.temperature_k)?;
            let (lorentz_hwhm, fallback) = line_broadening_hwhm(
                line, &mole_fractions, mean_pressure_pa, layer.temperature_k,
            );
            used_fallback |= fallback;
            let pressure_shift = line.pressure_shift_hz_atm.unwrap_or(0.0)
                * mean_pressure_pa / STANDARD_ATMOSPHERE_PA;
            let shifted_centre = line.centre_frequency_hz + pressure_shift;
            if shifted_centre <= 0.0 { return Err("Pressure-shifted line centre is non-positive.".into()); }
            let doppler_sigma_hz=shifted_centre/C*(K_B*layer.temperature_k/metadata.molecular_mass_kg).sqrt();
            let wing_cutoff=(50.0*lorentz_hwhm).max(10.0*doppler_sigma_hz).max(1.0e3);
            let start=input.frequency_grid_hz.partition_point(|frequency|*frequency<shifted_centre-wing_cutoff);
            let end=input.frequency_grid_hz.partition_point(|frequency|*frequency<=shifted_centre+wing_cutoff);
            if start>=end {continue;}
            applied_line_ids.insert(line_index);
            let mut species_line_tau=0.0;
            for index in start..end {
                let profile=pseudo_voigt_profile(
                    input.frequency_grid_hz[index],shifted_centre,layer.temperature_k,
                    metadata.molecular_mass_kg,lorentz_hwhm,
                );
                let contribution=number_column*strength*profile;
                layer_tau[index]+=contribution;
                species_line_tau+=contribution;
            }
            let mean_line_tau=species_line_tau/nfreq as f64;
            if let Some((_,total))=species_tau.iter_mut().find(|(species,_)|*species==line.species) {
                *total+=mean_line_tau;
            }else{species_tau.push((line.species,mean_line_tau));}
        }
        let transmission = layer_tau.iter().map(|tau| (-tau).exp()).collect::<Vec<_>>();
        for i in 0..nfreq { total_tau[i] += layer_tau[i]; }
        layer_results.push(LineByLineLayerSpectrum {
            layer_id: layer.id.clone(), optical_depth_by_frequency: layer_tau,
            transmission_by_frequency: transmission, species_mean_optical_depth: species_tau,
        });
    }

    let applied_line_count=applied_line_ids.len();
    let transmission = total_tau.iter().map(|tau| (-tau).exp()).collect::<Vec<_>>();
    let mut incident_band_flux = 0.0;
    let mut absorbed_band_flux = 0.0;
    for i in 0..(nfreq - 1) {
        let width = input.frequency_grid_hz[i + 1] - input.frequency_grid_hz[i];
        let incident_a = input.incident_spectral_flux_w_m2_hz[i];
        let incident_b = input.incident_spectral_flux_w_m2_hz[i + 1];
        let transmitted_a = incident_a * transmission[i];
        let transmitted_b = incident_b * transmission[i + 1];
        incident_band_flux += 0.5 * (incident_a + incident_b) * width;
        absorbed_band_flux += 0.5 * ((incident_a - transmitted_a) + (incident_b - transmitted_b)) * width;
    }
    // LTE pure-absorption source-function sweep: upward from the surface and
    // downward from the top of the atmosphere, using each layer's Planck source.
    let mut outgoing_thermal_spectrum=vec![0.0;nfreq];
    let mut downward_thermal_spectrum=vec![0.0;nfreq];
    for frequency_index in 0..nfreq {
        let frequency=input.frequency_grid_hz[frequency_index];
        let mut upward=planck_hemispheric_flux_w_m2_hz(frequency,surface_temperature_k);
        for layer_index in (0..input.layers.len()).rev() {
            let tau=layer_results[layer_index].optical_depth_by_frequency[frequency_index];
            let trans=(-tau).exp();
            let source=planck_hemispheric_flux_w_m2_hz(frequency,input.layers[layer_index].temperature_k)*(1.0-trans);
            upward=upward*trans+source;
        }
        outgoing_thermal_spectrum[frequency_index]=upward;
        let mut downward=0.0;
        for layer_index in 0..input.layers.len() {
            let tau=layer_results[layer_index].optical_depth_by_frequency[frequency_index];
            let trans=(-tau).exp();
            let source=planck_hemispheric_flux_w_m2_hz(frequency,input.layers[layer_index].temperature_k)*(1.0-trans);
            downward=downward*trans+source;
        }
        downward_thermal_spectrum[frequency_index]=downward;
    }
    let mut outgoing_thermal_band_flux=0.0;
    let mut downward_thermal_band_flux=0.0;
    for index in 0..nfreq-1 {
        let width=input.frequency_grid_hz[index+1]-input.frequency_grid_hz[index];
        outgoing_thermal_band_flux+=0.5*(outgoing_thermal_spectrum[index]+outgoing_thermal_spectrum[index+1])*width;
        downward_thermal_band_flux+=0.5*(downward_thermal_spectrum[index]+downward_thermal_spectrum[index+1])*width;
    }
    Ok(LineByLineSnapshot {
        body_id: input.body_id.clone(), catalogue_id: input.catalogue.catalogue_id.clone(),
        catalogue_source: input.catalogue.source.clone(), frequency_grid_hz: input.frequency_grid_hz.clone(),
        total_optical_depth_by_frequency: total_tau, top_of_atmosphere_transmission_by_frequency: transmission,
        layers: layer_results, incident_band_flux_w_m2: incident_band_flux,
        absorbed_band_flux_w_m2: absorbed_band_flux,
        outgoing_thermal_band_flux_w_m2:outgoing_thermal_band_flux,
        downward_thermal_band_flux_w_m2:downward_thermal_band_flux,
        outgoing_thermal_spectrum_w_m2_hz:outgoing_thermal_spectrum,
        downward_thermal_spectrum_w_m2_hz:downward_thermal_spectrum,
        integrated_absorbed_fraction: if incident_band_flux > 0.0 {
            (absorbed_band_flux / incident_band_flux).clamp(0.0, 1.0)
        } else { 0.0 },
        line_count: input.catalogue.lines.len(), applied_line_count,
        used_foreign_broadening_fallback: used_fallback,
        caveats: {
            let mut caveats=vec![
                "Line strengths use tabulated partition functions, lower-state Boltzmann populations, stimulated-emission correction and explicit isotopologue abundance scaling.".into(),
                "Spectral line shapes use a normalized pseudo-Voigt approximation; speed-dependent Voigt/Hartmann-Tran profiles and line mixing are not yet included.".into(),
                "Accuracy is bounded by the supplied line-list completeness, isotopologue coverage, line cut-offs and collider-broadening data.".into(),
                "Continuum opacity is included only through caller-supplied per-layer optical-depth arrays; omitted CIA/continuum sources are not represented.".into(),
                "Thermal emission uses an LTE hemispheric Planck source sweep with pure absorption; scattering, angular quadrature and multiple-scattering transfer are not yet solved.".into(),
                "Thermal fluxes are integrated only over the supplied spectral band and must not be interpreted as bolometric outgoing radiation.".into(),
                if used_fallback {
                    "At least one foreign collider used an air-broadening fallback; H2/He-dominated atmospheres require collider-specific coefficients for calibrated widths.".into()
                } else {
                    "All foreign-gas line broadening used explicit collider-specific coefficients.".into()
                },
            ];
            caveats.extend(input.additional_caveats.clone());
            caveats.sort();caveats.dedup();caveats
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_atmosphere::{
        AtmosphericConstituent, AtmosphericConstituentFraction, AtmosphericMassInventory,
        AtmosphericSpeciesFractions, AtmosphereEvolutionSnapshot,
    };
    use crate::planetary_atmosphere_calibration::{calibrate_atmosphere,AtmosphericCalibrationInput};

    fn test_atmosphere_snapshot()->AtmosphereEvolutionSnapshot {
        AtmosphereEvolutionSnapshot{
            id:"line-by-line-adapter-test".into(),final_age_seconds:1.0e9,
            solid_mass_kg:5.9722e24,final_planet_mass_kg:5.97735e24,
            atmospheric_mass_kg:5.15e18,gas_envelope_mass_kg:0.0,secondary_atmosphere_mass_kg:5.15e18,
            species_mass_kg:AtmosphericMassInventory{
                hydrogen_helium_kg:0.0,water_vapour_kg:5.15e16,
                carbon_dioxide_kg:3.09e15,nitrogen_kg:5.08541e18,
            },
            gas_captured_kg:0.0,runaway_gas_captured_kg:0.0,runaway_accretion_started:false,
            critical_core_mass_kg:8.0*5.9722e24,runaway_start_time_seconds:None,
            final_envelope_opacity_factor:1.0,outgassing_fraction:0.0,outgassed_volatile_mass_kg:0.0,
            mass_escaped_kg:0.0,mass_stripped_by_impact_kg:0.0,mass_conservation_error_kg:0.0,
            equilibrium_temperature_k:255.0,surface_pressure_pa:1.0e5,atmospheric_scale_height_m:8.0e3,
            mean_molecular_mass_kg:28.0/1000.0/6.02214076e23,
            xuv_saturation_duration_seconds:100.0e6*31_557_600.0,
            jeans_parameter:AtmosphericSpeciesFractions{hydrogen_helium:0.0,water_vapour:0.01,
                carbon_dioxide:0.0006,nitrogen:0.9894},
            history:Vec::new(),integration_step_count:1,caveats:Vec::new(),
        }
    }

    fn sample() -> LineByLineInput {
        LineByLineInput {
            body_id: "spectral-test".into(),
            frequency_grid_hz: (0..=200).map(|i| 1.0e12 + i as f64 * 1.0e8).collect(),
            incident_spectral_flux_w_m2_hz: vec![1.0; 201],
            surface_temperature_k:Some(296.0),additional_caveats:Vec::new(),
            layers: vec![LineByLineLayerInput {
                id: "lower".into(), top_pressure_pa: 5.0e4, bottom_pressure_pa: 1.0e5,
                temperature_k: 296.0, gravity_m_s2: 9.81,
                composition: vec![AtmosphericConstituentFraction {
                    constituent: AtmosphericConstituent::WaterVapour, mass_fraction: 1.0,
                }],
                continuum_optical_depth_by_frequency:vec![0.0;201],
            }],
            catalogue: SpectroscopicLineCatalog {
                catalogue_id: "test-line-list".into(), source: "synthetic unit-test fixture".into(),
                source_version: "1".into(), spectral_domain: "microwave test band".into(),
                completeness_note: "One synthetic line used only to test numerical mechanics.".into(),
                species: vec![SpectroscopicSpeciesMetadata {
                    species: AtmosphericConstituent::WaterVapour, isotopologue_id: "H2O-161".into(),
                    molecular_mass_kg: 18.01528e-3 / AVOGADRO,
                    target_isotopic_abundance_fraction: 0.997,
                    partition_function: vec![
                        PartitionFunctionSample { temperature_k: 70.0, partition_function: 100.0 },
                        PartitionFunctionSample { temperature_k: 296.0, partition_function: 300.0 },
                        PartitionFunctionSample { temperature_k: 1000.0, partition_function: 1000.0 },
                    ],
                }],
                lines: vec![SpectroscopicLine {
                    species: AtmosphericConstituent::WaterVapour, isotopologue_id: "H2O-161".into(),
                    centre_frequency_hz: 1.0e12,
                    reference_integrated_cross_section_m2_hz_per_molecule: 1.0e-22,
                    reference_temperature_k: 296.0, lower_state_energy_j: 0.0,
                    reference_isotopic_abundance_fraction: 0.997,
                    air_broadening_hwhm_hz_atm: 1.0e8, self_broadening_hwhm_hz_atm: 2.0e8,
                    temperature_broadening_exponent: 0.7, pressure_shift_hz_atm: Some(0.0),
                    perturber_broadening: Vec::new(),
                }],
            },
        }
    }

    #[test]
    fn builds_body_specific_layers_and_stellar_blackbody_spectrum_from_calibration() {
        let atmosphere=test_atmosphere_snapshot();
        let calibration=calibrate_atmosphere(&AtmosphericCalibrationInput{
            body_id:atmosphere.id.clone(),body_mass_kg:5.9722e24,body_radius_m:6.371e6,
            atmosphere_mass_kg:atmosphere.atmospheric_mass_kg,equilibrium_temperature_k:255.0,
            surface_boundary_available:true,
            composition:vec![
                AtmosphericConstituentFraction{constituent:AtmosphericConstituent::Nitrogen,mass_fraction:0.9894},
                AtmosphericConstituentFraction{constituent:AtmosphericConstituent::WaterVapour,mass_fraction:0.01},
                AtmosphericConstituentFraction{constituent:AtmosphericConstituent::CarbonDioxide,mass_fraction:0.0006},
            ],
            cloud_condensate_mass_fraction:Some(0.0),cloud_particle_radius_m:None,
            cloud_particle_density_kg_m3:None,layer_count:Some(16),
        }).unwrap();
        let template=sample();
        let input=build_line_by_line_input_from_calibration(
            "adapter-earth",&calibration,&atmosphere,288.0,
            StellarBlackbodyBoundary{effective_temperature_k:5772.0,radius_m:6.957e8},
            1.495978707e11,&template.catalogue,
            LineByLineSpectralGridSpec{minimum_wavenumber_cm:30.0,maximum_wavenumber_cm:40.0,sample_count:201},
        ).unwrap();
        assert_eq!(input.layers.len(),16);
        assert_eq!(input.frequency_grid_hz.len(),201);
        assert!(input.incident_spectral_flux_w_m2_hz.iter().all(|flux|*flux>0.0));
        for layer in &input.layers {
            let sum=layer.composition.iter().map(|item|item.mass_fraction).sum::<f64>();
            assert!((sum-1.0).abs()<1.0e-9);
        }
        let result=solve_line_by_line_transmission(&input).unwrap();
        assert!(result.absorbed_band_flux_w_m2>0.0);
        assert!(result.outgoing_thermal_band_flux_w_m2>0.0);
    }

    #[test]
    fn parses_hitran_cia_headers_and_interpolates_temperature_sets() {
        let header=format!("{:<20}{:>10.3}{:>10.3}{:>7}{:>7.1}{:>10.3E}{:>6.2}{:<27}{:>3}",
            "H2-H2",20.0,40.0,3,300.0,2.0e-46,10.0,"synthetic CIA",1);
        assert_eq!(header.len(),100);
        let text=format!("{header}\n20.0 1.0e-46\n30.0 2.0e-46\n40.0 1.0e-46\n");
        let catalogue=parse_hitran_cia_catalogue(&text,"test-2024").unwrap();
        assert_eq!(catalogue.datasets.len(),1);
        assert_eq!(catalogue.datasets[0].pair.first,AtmosphericConstituent::Hydrogen);
        let value=interpolate_cia_coefficient(
            &catalogue,catalogue.datasets[0].pair,300.0,30.0,
        ).unwrap();
        assert!((value.0-2.0e-46).abs()/2.0e-46<1.0e-12);
        assert!(!value.1);
    }

    #[test]
    fn hitran_cia_generates_nonzero_hydrogen_pair_continuum_depth() {
        let header=format!("{:<20}{:>10.3}{:>10.3}{:>7}{:>7.1}{:>10.3E}{:>6.2}{:<27}{:>3}",
            "H2-H2",20.0,40.0,3,300.0,2.0e-46,10.0,"synthetic CIA",1);
        let text=format!("{header}\n20.0 1.0e-46\n30.0 2.0e-46\n40.0 1.0e-46\n");
        let catalogue=parse_hitran_cia_catalogue(&text,"test-2024").unwrap();
        let layer=LineByLineLayerInput{
            id:"cia-layer".into(),top_pressure_pa:1.0e5,bottom_pressure_pa:2.0e5,
            temperature_k:300.0,gravity_m_s2:9.81,
            composition:vec![
                AtmosphericConstituentFraction{constituent:AtmosphericConstituent::Hydrogen,mass_fraction:0.9},
                AtmosphericConstituentFraction{constituent:AtmosphericConstituent::Helium,mass_fraction:0.1},
            ],
            continuum_optical_depth_by_frequency:vec![0.0;3],
        };
        let frequency=vec![30.0*100.0*C;3];
        let (tau,caveats)=build_cia_continuum_optical_depth(&catalogue,&frequency,&layer).unwrap();
        assert!(tau.iter().all(|value|value.is_finite()&&*value>0.0));
        assert!(caveats.is_empty());
    }

    #[test]
    fn imports_a_hitran_text_segment_into_a_versioned_catalogue() {
        let record=format!("{:>2}{:>1}{:>12.6}{:>10.3E}{:>10.3E}{:>5.3}{:>5.3}{:>10.3}{:>4.2}{:>8.4}",
            1,1,1000.0,1.0e-20,1.0,0.07,0.10,50.0,0.70,-0.01);
        let template=sample();
        let context=HitranIsotopologueContext{
            record_context:HitranRecordContext{
                molecule_id:1,isotopologue_number:1,species:AtmosphericConstituent::WaterVapour,
                reference_isotopic_abundance_fraction:0.997,
            },
            isotopologue_id:"H2O-161".into(),
        };
        let catalogue=parse_hitran_160_character_catalogue(
            &record,"hitemp-water-smoke","HITEMP","2010","1000 cm-1","single-line parser smoke",
            template.catalogue.species.clone(),&[context],
        ).unwrap();
        assert_eq!(catalogue.lines.len(),1);
        assert_eq!(catalogue.lines[0].isotopologue_id,"H2O-161");
        assert_eq!(catalogue.source_version,"2010");
    }

    #[test]
    fn builds_exomol_catalogue_from_states_transitions_and_pf_text() {
        let metadata=sample().catalogue.species[0].clone();
        let catalogue=build_exomol_catalogue_from_text(
            "exomol-water-smoke","POKAZATEL-test","999-1001 cm-1","synthetic parser fixture",
            AtmosphericConstituent::WaterVapour,"H2O-161",metadata,
            "1 0.0 1\n2 1000.0 3\n","2 1 1.0e-4\n","# T Q\n70 100\n296 300\n1000 1000\n",
            296.0,0.0,0.0,0.7,Vec::new(),
            ExomolLineFilter{minimum_wavenumber_cm:999.0,maximum_wavenumber_cm:1001.0,
                minimum_integrated_strength_m2_hz_per_molecule:0.0,maximum_lines:None},
        ).unwrap();
        assert_eq!(catalogue.lines.len(),1);
        assert_eq!(catalogue.lines[0].isotopologue_id,"H2O-161");
        assert_eq!(catalogue.species[0].partition_function.len(),3);
    }

    #[test]
    fn parses_exomol_states_transitions_and_partition_functions() {
        let state=parse_exomol_state_record("200 1000.250 3 1 0 0").unwrap();
        assert_eq!(state.state_id,200);
        assert!((state.energy_wavenumber_cm-1000.25).abs()<1.0e-12);
        let transition=parse_exomol_transition_record("200 100 1.25e-4").unwrap();
        assert_eq!(transition.upper_state_id,200);
        assert_eq!(transition.lower_state_id,100);
        assert!((transition.einstein_a_s-1.25e-4).abs()<1.0e-15);
        let pf=parse_exomol_partition_function("# T Q\n70 100\n296 300\n1000 1000\n").unwrap();
        assert_eq!(pf.len(),3);
        assert_eq!(pf[1].temperature_k,296.0);
    }

    #[test]
    fn converts_exomol_transition_using_partition_function_and_isotope_scaling() {
        let metadata=sample().catalogue.species[0].clone();
        let line=exomol_transition_to_spectroscopic_line(
            AtmosphericConstituent::WaterVapour,"H2O-161",
            ExomolStateRecord{state_id:2,energy_wavenumber_cm:1000.0,degeneracy:3.0},
            ExomolStateRecord{state_id:1,energy_wavenumber_cm:0.0,degeneracy:1.0},
            1.0e-4,&metadata,296.0,0.0,0.0,0.7,Vec::new(),
        ).unwrap();
        assert!(line.centre_frequency_hz>0.0);
        assert!(line.reference_integrated_cross_section_m2_hz_per_molecule>0.0);
        assert_eq!(line.reference_isotopic_abundance_fraction,1.0);
        assert_eq!(line.isotopologue_id,"H2O-161");
    }

    #[test]
    fn hitran_parser_rejects_wrong_molecule_or_isotope_number() {
        let fields=format!("{:>2}{:>1}{:>12.6}{:>10.3E}{:>10.3E}{:>5.3}{:>5.3}{:>10.3}{:>4.2}{:>8.4}",
            2,1,1000.0,1.0e-20,1.0,0.07,0.10,50.0,0.70,-0.01);
        let context=HitranRecordContext{molecule_id:1,isotopologue_number:1,
            species:AtmosphericConstituent::WaterVapour,reference_isotopic_abundance_fraction:0.997};
        assert!(parse_hitran_160_character_record(&fields,"H2O-161",context).is_err());
    }

    #[test]
    fn lte_thermal_source_sweep_returns_finite_upward_and_downward_flux() {
        let result=solve_line_by_line_transmission(&sample()).unwrap();
        assert!(result.outgoing_thermal_band_flux_w_m2.is_finite());
        assert!(result.downward_thermal_band_flux_w_m2.is_finite());
        assert!(result.outgoing_thermal_band_flux_w_m2>0.0);
        assert!(result.downward_thermal_band_flux_w_m2>0.0);
        assert_eq!(result.outgoing_thermal_spectrum_w_m2_hz.len(),result.frequency_grid_hz.len());
    }

    #[test]
    fn line_by_line_returns_finite_transmission_and_flux_budget() {
        let result = solve_line_by_line_transmission(&sample()).unwrap();
        assert_eq!(result.line_count, 1);
        assert_eq!(result.layers.len(), 1);
        assert!(result.total_optical_depth_by_frequency.iter().all(|x| x.is_finite() && *x >= 0.0));
        assert!(result.top_of_atmosphere_transmission_by_frequency.iter().all(|x| (0.0..=1.0).contains(x)));
        assert!(result.integrated_absorbed_fraction > 0.0);
        assert!(result.absorbed_band_flux_w_m2 > 0.0);
        assert!(result.incident_band_flux_w_m2 > result.absorbed_band_flux_w_m2);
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
    fn rejects_missing_partition_function_and_line_data() {
        let mut input = sample();
        input.catalogue.species[0].partition_function.clear();
        assert!(solve_line_by_line_transmission(&input).is_err());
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

    #[test]
    fn parses_hitran_line_parameters_into_si_units() {
        let fields = format!(
            "{:>2}{:>1}{:>12.6}{:>10.3E}{:>10.3E}{:>5.3}{:>5.3}{:>10.3}{:>4.2}{:>8.4}",
            1, 1, 1000.0, 1.0e-20, 1.0, 0.07, 0.10, 50.0, 0.70, -0.01
        );
        let line = parse_hitran_160_character_record(
            &fields, "H2O-161",
            HitranRecordContext { molecule_id:1, isotopologue_number:1, species: AtmosphericConstituent::WaterVapour, reference_isotopic_abundance_fraction: 0.997 },
        ).unwrap();
        assert!((line.centre_frequency_hz - 1000.0 * 100.0 * C).abs() < 1.0);
        assert!((line.reference_integrated_cross_section_m2_hz_per_molecule - 1.0e-20 * 1.0e-2 * C).abs() < 1.0e-18);
        assert!((line.lower_state_energy_j - 50.0 * 100.0 * H * C).abs() < 1.0e-28);
        assert!(line.pressure_shift_hz_atm.unwrap() < 0.0);
    }
}


/// Calibration-backed request used by persisted planet and satellite passports.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineByLineCalibratedBodyRequest {
    pub body_id: String,
    pub calibration: crate::planetary_atmosphere_calibration::AtmosphericCalibrationSnapshot,
    pub atmosphere: LineByLineAtmosphereInventory,
    pub surface_temperature_k: Option<f64>,
    pub stellar: StellarBlackbodyBoundary,
    pub orbital_distance_m: f64,
    pub spectral_grid: LineByLineSpectralGridSpec,
}

/// Run line-by-line transfer directly from exported planet/moon atmospheric passports.
pub fn run_line_by_line_calibrated_body_batch(
    requests: &[LineByLineCalibratedBodyRequest],
    catalogue: &SpectroscopicLineCatalog,
) -> Vec<LineByLineBodyResult> {
    requests.iter().map(|request| {
        let surface_temperature = request.surface_temperature_k
            .or(request.calibration.estimated_surface_temperature_k)
            .unwrap_or(request.calibration.equilibrium_temperature_k);
        let built = build_line_by_line_input_from_calibration_inventory(
            &request.body_id, &request.calibration, &request.atmosphere,
            surface_temperature, request.stellar, request.orbital_distance_m,
            catalogue, request.spectral_grid,
        ).map(|mut input| {
            if request.calibration.atmosphere_present
                && request.calibration.surface_pressure_pa > 100.0 * STANDARD_ATMOSPHERE_PA {
                input.additional_caveats.push(
                    "Collider broadening is referenced near 1 bar and is extrapolated far beyond that reference in this high-pressure atmosphere; this spectrum is a screening result, not a validated dense-fluid line shape.".into()
                );
            }
            let represented = catalogue.species.iter().map(|item| item.species)
                .collect::<std::collections::BTreeSet<_>>();
            let missing = input.layers.iter().flat_map(|layer| layer.composition.iter())
                .filter(|item| item.mass_fraction > 1.0e-8
                    && !represented.contains(&item.constituent)
                    && item.constituent != crate::planetary_atmosphere::AtmosphericConstituent::Hydrogen
                    && item.constituent != crate::planetary_atmosphere::AtmosphericConstituent::Helium)
                .map(|item| format!("{:?}", item.constituent))
                .collect::<std::collections::BTreeSet<_>>();
            if !missing.is_empty() {
                input.additional_caveats.push(format!(
                    "Atmospheric absorbers not represented in this catalogue and omitted from line absorption: {}.",
                    missing.into_iter().collect::<Vec<_>>().join(", ")
                ));
            }
            input
        });
        match built.and_then(|input| solve_line_by_line_transmission(&input)) {
            Ok(snapshot) => {
                let status = if snapshot.layers.is_empty() {
                    "transparent-or-airless"
                } else {
                    "line-by-line-complete-for-catalogue-band"
                };
                LineByLineBodyResult {
                    body_id: request.body_id.clone(), status: status.into(),
                    caveats: snapshot.caveats.clone(), snapshot: Some(snapshot), error: None,
                }
            }
            Err(error) => LineByLineBodyResult {
                body_id: request.body_id.clone(), status: "failed".into(),
                snapshot: None, error: Some(error.clone()), caveats: vec![error],
            },
        }
    }).collect()
}

/// One generated body's irradiation and atmospheric passport for the shared spectral batch.
/// A missing/airless profile is still processed as a transparent body.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineByLineBodyRequest {
    pub body_id: String,
    #[serde(default)]
    pub atmospheric_profile: Option<crate::planetary_atmosphere::AtmosphericVerticalProfileSnapshot>,
    pub surface_temperature_k: Option<f64>,
    pub stellar: StellarBlackbodyBoundary,
    pub orbital_distance_m: f64,
    pub spectral_grid: LineByLineSpectralGridSpec,
}

/// Per-body result: one failed/incomplete atmosphere does not discard the rest of the batch.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct LineByLineBodyResult {
    pub body_id: String,
    pub status: String,
    pub snapshot: Option<LineByLineSnapshot>,
    pub error: Option<String>,
    pub caveats: Vec<String>,
}

fn build_line_by_line_input_from_vertical_profile(
    request: &LineByLineBodyRequest,
    catalogue: &SpectroscopicLineCatalog,
    cia_catalogue: &CollisionInducedAbsorptionCatalog,
) -> Result<LineByLineInput, String> {
    if request.body_id.trim().is_empty() {
        return Err("Line-by-line body ID must not be empty.".into());
    }
    positive(request.stellar.effective_temperature_k, "stellar.effectiveTemperatureK")?;
    positive(request.stellar.radius_m, "stellar.radiusM")?;
    positive(request.orbital_distance_m, "orbitalDistanceM")?;
    positive(request.spectral_grid.minimum_wavenumber_cm, "spectralGrid.minimumWavenumberCm")?;
    positive(request.spectral_grid.maximum_wavenumber_cm, "spectralGrid.maximumWavenumberCm")?;
    if request.spectral_grid.maximum_wavenumber_cm <= request.spectral_grid.minimum_wavenumber_cm
        || request.spectral_grid.sample_count < 2 {
        return Err("Line-by-line spectral grid requires increasing wavenumber bounds and at least two samples.".into());
    }
    if catalogue.lines.is_empty() && request.atmospheric_profile.as_ref()
        .map(|profile| profile.atmospheric_mass_kg > 0.0).unwrap_or(false) {
        return Err("An atmosphere-bearing body requires a measured/calculated spectroscopic line catalogue.".into());
    }

    let frequencies = (0..request.spectral_grid.sample_count).map(|index| {
        let fraction = index as f64 / (request.spectral_grid.sample_count - 1) as f64;
        (request.spectral_grid.minimum_wavenumber_cm
            + (request.spectral_grid.maximum_wavenumber_cm - request.spectral_grid.minimum_wavenumber_cm) * fraction)
            * 100.0 * C
    }).collect::<Vec<_>>();
    let dilution = (request.stellar.radius_m / request.orbital_distance_m).powi(2);
    let incident = frequencies.iter().map(|frequency|
        planck_hemispheric_flux_w_m2_hz(*frequency, request.stellar.effective_temperature_k) * dilution
    ).collect::<Vec<_>>();

    let mut caveats = vec![
        format!("Spectral coverage is limited to catalogue '{}' ({}; {}).", catalogue.catalogue_id, catalogue.source, catalogue.completeness_note),
        "This is a static generation-time LTE pure-absorption spectrum over the supplied spectral band, not a complete all-wavelength climate solution.".into(),
    ];
    let mut layers = Vec::new();
    let mut surface_temperature = request.surface_temperature_k;

    if let Some(profile) = &request.atmospheric_profile {
        if profile.body_id != request.body_id {
            return Err("Atmospheric profile body ID must match the line-by-line body ID.".into());
        }
        if !profile.atmospheric_mass_kg.is_finite() || profile.atmospheric_mass_kg < 0.0
            || !profile.surface_gravity_m_per_s2.is_finite() || profile.surface_gravity_m_per_s2 <= 0.0 {
            return Err("Atmospheric profile mass and gravity must be finite and physically valid.".into());
        }
        caveats.extend(profile.caveats.clone());
        if profile.atmospheric_mass_kg > 0.0 && profile.layers.is_empty() {
            return Err("An atmosphere-bearing profile must contain resolved vertical layers.".into());
        }
        if surface_temperature.is_none() {
            surface_temperature = profile.layers.first().map(|layer| layer.bottom_temperature_k);
        }
        // Profile layers are stored surface-to-top. The radiative solver expects top-to-surface.
        for layer in profile.layers.iter().rev() {
            let mut spectral_layer = LineByLineLayerInput {
                id: layer.id.clone(),
                top_pressure_pa: layer.top_pressure_pa,
                bottom_pressure_pa: layer.bottom_pressure_pa,
                temperature_k: layer.mean_temperature_k,
                gravity_m_s2: profile.surface_gravity_m_per_s2,
                composition: layer.composition.clone(),
                continuum_optical_depth_by_frequency: vec![0.0; frequencies.len()],
            };
            let (continuum, continuum_caveats) =
                build_cia_continuum_optical_depth(cia_catalogue, &frequencies, &spectral_layer)?;
            spectral_layer.continuum_optical_depth_by_frequency = continuum;
            caveats.extend(continuum_caveats);
            layers.push(spectral_layer);
        }

        let represented = catalogue.species.iter().map(|species| species.species).collect::<std::collections::BTreeSet<_>>();
        let mut unrepresented = std::collections::BTreeSet::new();
        for layer in &profile.layers {
            for constituent in &layer.composition {
                if constituent.mass_fraction > 1.0e-8 && !represented.contains(&constituent.constituent) {
                    unrepresented.insert(format!("{:?}", constituent.constituent));
                }
            }
        }
        if !unrepresented.is_empty() {
            caveats.push(format!(
                "Atmospheric absorbers absent from this spectroscopic catalogue and therefore not line-resolved: {}.",
                unrepresented.into_iter().collect::<Vec<_>>().join(", ")
            ));
        }
    }

    caveats.extend(request.spectral_grid.sample_count.checked_sub(1)
        .filter(|_| layers.is_empty())
        .map(|_| vec!["No resolved atmospheric layers were supplied; the body is treated as transparent in this spectral band.".into()])
        .unwrap_or_default());
    caveats.sort();
    caveats.dedup();

    Ok(LineByLineInput {
        body_id: request.body_id.clone(),
        frequency_grid_hz: frequencies,
        incident_spectral_flux_w_m2_hz: incident,
        surface_temperature_k: surface_temperature,
        additional_caveats: caveats,
        layers,
        catalogue: catalogue.clone(),
    })
}

/// Run the same measured line catalogue and CIA continuum over every supplied generated body.
/// Missing/airless atmospheres produce transparent spectra; individual errors remain visible
/// in their own result records rather than silently aborting the entire population.
pub fn run_line_by_line_body_batch(
    requests: &[LineByLineBodyRequest],
    catalogue: &SpectroscopicLineCatalog,
    cia_catalogue: &CollisionInducedAbsorptionCatalog,
) -> Vec<LineByLineBodyResult> {
    requests.iter().map(|request| {
        let result = build_line_by_line_input_from_vertical_profile(request, catalogue, cia_catalogue)
            .and_then(|input| solve_line_by_line_transmission(&input));
        match result {
            Ok(snapshot) => {
                let mut caveats = snapshot.caveats.clone();
                let status = if snapshot.layers.is_empty() { "transparent-or-airless" } else { "line-by-line-complete-for-catalogue-band" };
                caveats.sort();
                caveats.dedup();
                LineByLineBodyResult {
                    body_id: request.body_id.clone(), status: status.into(),
                    snapshot: Some(snapshot), error: None, caveats,
                }
            }
            Err(error) => LineByLineBodyResult {
                body_id: request.body_id.clone(), status: "failed".into(),
                snapshot: None, error: Some(error.clone()), caveats: vec![error],
            },
        }
    }).collect()

}



#[cfg(test)]
mod body_batch_tests {
    use super::*;

    fn test_catalogue() -> SpectroscopicLineCatalog {
        let metadata = SpectroscopicSpeciesMetadata {
            species: AtmosphericConstituent::WaterVapour,
            isotopologue_id: "H2O-test".into(),
            molecular_mass_kg: 18.01528e-3 / 6.02214076e23,
            target_isotopic_abundance_fraction: 1.0,
            partition_function: vec![
                PartitionFunctionSample { temperature_k: 70.0, partition_function: 100.0 },
                PartitionFunctionSample { temperature_k: 296.0, partition_function: 300.0 },
                PartitionFunctionSample { temperature_k: 1000.0, partition_function: 1000.0 },
            ],
        };
        SpectroscopicLineCatalog {
            catalogue_id: "test-water-band".into(),
            source: "unit-test".into(),
            source_version: "1".into(),
            spectral_domain: "999-1001 cm-1".into(),
            completeness_note: "Single synthetic line for software-path testing only; not a physical opacity dataset.".into(),
            species: vec![metadata],
            lines: vec![SpectroscopicLine {
                species: AtmosphericConstituent::WaterVapour,
                isotopologue_id: "H2O-test".into(),
                centre_frequency_hz: 1000.0 * 100.0 * C,
                reference_integrated_cross_section_m2_hz_per_molecule: 1.0e-23,
                reference_temperature_k: 296.0,
                lower_state_energy_j: 0.0,
                reference_isotopic_abundance_fraction: 1.0,
                air_broadening_hwhm_hz_atm: 1.0e9,
                self_broadening_hwhm_hz_atm: 1.0e9,
                temperature_broadening_exponent: 0.7,
                pressure_shift_hz_atm: None,
                perturber_broadening: Vec::new(),
            }],
        }
    }

    fn request(profile: Option<crate::planetary_atmosphere::AtmosphericVerticalProfileSnapshot>, body_id: &str) -> LineByLineBodyRequest {
        LineByLineBodyRequest {
            body_id: body_id.into(),
            atmospheric_profile: profile,
            surface_temperature_k: Some(300.0),
            stellar: StellarBlackbodyBoundary { effective_temperature_k: 5772.0, radius_m: 6.957e8 },
            orbital_distance_m: 1.495978707e11,
            spectral_grid: LineByLineSpectralGridSpec {
                minimum_wavenumber_cm: 999.0,
                maximum_wavenumber_cm: 1001.0,
                sample_count: 128,
            },
        }
    }

    #[test]
    fn generated_profile_is_converted_to_line_by_line_layers() {
        let profile = crate::planetary_atmosphere::AtmosphericVerticalProfileSnapshot {
            body_id: "batch-world".into(),
            atmosphere_regime: "substantial".into(),
            surface_pressure_pa: 1.0e5,
            atmospheric_mass_kg: 1.0e18,
            surface_gravity_m_per_s2: 10.0,
            mean_molecular_mass_kg_per_mol: 18.01528e-3,
            total_profile_thickness_m: 1.0e4,
            layers: vec![crate::planetary_atmosphere::AtmosphericVerticalLayerSnapshot {
                id: "batch-world-layer-0".into(),
                top_pressure_pa: 1.0e4,
                bottom_pressure_pa: 1.0e5,
                top_temperature_k: 250.0,
                bottom_temperature_k: 300.0,
                top_altitude_m: 1.0e4,
                bottom_altitude_m: 0.0,
                mean_temperature_k: 275.0,
                mean_molecular_mass_kg_per_mol: 18.01528e-3,
                mean_density_kg_m3: 0.5,
                scale_height_m: 8.0e3,
                cloud_condensate_mass_fraction: 0.0,
                composition: vec![crate::planetary_atmosphere::AtmosphericConstituentFraction {
                    constituent: AtmosphericConstituent::WaterVapour, mass_fraction: 1.0,
                }],
            }],
            caveats: Vec::new(),
        };
        let cia = CollisionInducedAbsorptionCatalog { source: "test".into(), source_version: "1".into(), datasets: Vec::new() };
        let results = run_line_by_line_body_batch(&[request(Some(profile), "batch-world")], &test_catalogue(), &cia);
        assert_eq!(results[0].status, "line-by-line-complete-for-catalogue-band");
        let snapshot = results[0].snapshot.as_ref().unwrap();
        assert_eq!(snapshot.layers.len(), 1);
        assert!(snapshot.applied_line_count > 0);
    }

    #[test]
    fn batch_keeps_airless_bodies_and_reports_bad_profiles_individually() {
        let cia = CollisionInducedAbsorptionCatalog { source: "test".into(), source_version: "1".into(), datasets: Vec::new() };
        let bad_profile = crate::planetary_atmosphere::AtmosphericVerticalProfileSnapshot {
            body_id: "wrong-id".into(), atmosphere_regime: "airless".into(),
            surface_pressure_pa: 0.0, atmospheric_mass_kg: 0.0,
            surface_gravity_m_per_s2: 1.0, mean_molecular_mass_kg_per_mol: 0.0,
            total_profile_thickness_m: 0.0, layers: Vec::new(), caveats: Vec::new(),
        };
        let results = run_line_by_line_body_batch(
            &[request(None, "airless"), request(Some(bad_profile), "broken")],
            &test_catalogue(), &cia,
        );
        assert_eq!(results[0].status, "transparent-or-airless");
        assert!(results[0].snapshot.is_some());
        assert_eq!(results[1].status, "failed");
        assert!(results[1].error.as_ref().unwrap().contains("body ID"));
    }

    #[test]
    fn exomolhr_csv_import_uses_real_partition_and_h2_he_broadening_tables() {
        let csv = "nu,S,unc,R,A,E,g1,g2,Jp,Jpp\n500.0,1.0e-20,0.0,1000000,1.0,100.0,3,1,1,0\n";
        let pf = "# T Q\n10 1.32837\n296 178.12212\n500 386.33332\n1000 1218.3192\n";
        let h2 = "a1 0.0916 0.790 0 1\na0 0.0916 0.790 0\n";
        let he = "a1 0.0219 0.462 0 1\na0 0.0219 0.462 0\n";
        let catalogue = build_exomolhr_csv_catalogue(
            "test-exomolhr-water", "unit-test", "450-600 cm-1",
            "Single transition fixture used only to test the import path.",
            AtmosphericConstituent::WaterVapour, "1H2-16O",
            18.01528e-3 / AVOGADRO, 0.997317, 500.0, pf, h2, he, csv,
        ).unwrap();
        assert_eq!(catalogue.lines.len(), 1);
        let line = &catalogue.lines[0];
        assert!((line.centre_frequency_hz - 500.0 * 100.0 * C).abs() < 1.0e-6);
        assert!((line.reference_integrated_cross_section_m2_hz_per_molecule - 1.0e-20 * C * 1.0e-2).abs() < 1.0e-30);
        assert_eq!(line.perturber_broadening.len(), 2);
        assert!(line.perturber_broadening.iter().all(|entry| (entry.reference_temperature_k - 296.0).abs() < 1.0e-9));
    }

    #[test]
    fn exomolhr_external_water_catalogue_is_built_when_ci_data_paths_are_set() {
        let paths = [
            "PSFE_EXOMOLHR_CSV_PATH", "PSFE_EXOMOLHR_PF_PATH",
            "PSFE_EXOMOLHR_H2_BROAD_PATH", "PSFE_EXOMOLHR_HE_BROAD_PATH",
        ];
        let resolved = paths.iter().map(|name| std::env::var(name)).collect::<Result<Vec<_>, _>>();
        let Ok(paths) = resolved else { return; };
        let csv = std::fs::read_to_string(&paths[0]).expect("read ExoMolHR CSV");
        let pf = std::fs::read_to_string(&paths[1]).expect("read ExoMol VT partition function");
        let h2 = std::fs::read_to_string(&paths[2]).expect("read ExoMol H2 broadening table");
        let he = std::fs::read_to_string(&paths[3]).expect("read ExoMol He broadening table");
        let catalogue = build_exomolhr_csv_catalogue(
            "exomolhr-h2o-450-600cm-1-500k", "ExoMolHR-2026-12-28",
            "450-600 cm-1 at 500 K",
            "Empirical ExoMolHR water transitions with ExoMol VT partition function and H2/He pressure broadening.",
            AtmosphericConstituent::WaterVapour, "1H2-16O",
            18.01528e-3 / AVOGADRO, 0.997317, 500.0, &pf, &h2, &he, &csv,
        ).expect("build real ExoMolHR water catalogue");
        assert!(catalogue.lines.len() > 100);
        assert!(catalogue.lines.iter().all(|line|
            line.centre_frequency_hz.is_finite()
            && line.reference_integrated_cross_section_m2_hz_per_molecule > 0.0
            && line.perturber_broadening.len() == 2
        ));
        if let Ok(output) = std::env::var("PSFE_EXOMOLHR_CATALOGUE_OUTPUT") {
            std::fs::write(output, serde_json::to_vec_pretty(&catalogue).unwrap())
                .expect("write generated spectral catalogue");
        }

        // Exercise the imported lines in an H2/He-dominated atmosphere at 0.1-1 bar,
        // where the ExoMol collider broadening reference data are applicable.
        let spectral_grid = (0..1024).map(|index| {
            let wavenumber = 450.0 + 150.0 * index as f64 / 1023.0;
            wavenumber * 100.0 * C
        }).collect::<Vec<_>>();
        let stellar_dilution = (6.957e8_f64 / 1.495978707e11_f64).powi(2);
        let incident = spectral_grid.iter().map(|frequency|
            planck_hemispheric_flux_w_m2_hz(*frequency, 5772.0) * stellar_dilution
        ).collect::<Vec<_>>();
        let layer = LineByLineLayerInput {
            id: "exomolhr-h2o-h2-he-validation-layer".into(),
            top_pressure_pa: 1.0e4,
            bottom_pressure_pa: 1.0e5,
            temperature_k: 500.0,
            gravity_m_s2: 10.0,
            composition: vec![
                crate::planetary_atmosphere::AtmosphericConstituentFraction {
                    constituent: AtmosphericConstituent::Hydrogen, mass_fraction: 0.74,
                },
                crate::planetary_atmosphere::AtmosphericConstituentFraction {
                    constituent: AtmosphericConstituent::Helium, mass_fraction: 0.25,
                },
                crate::planetary_atmosphere::AtmosphericConstituentFraction {
                    constituent: AtmosphericConstituent::WaterVapour, mass_fraction: 0.01,
                },
            ],
            continuum_optical_depth_by_frequency: vec![0.0; spectral_grid.len()],
        };
        let input = LineByLineInput {
            body_id: "exomolhr-h2o-h2-he-validation".into(),
            frequency_grid_hz: spectral_grid,
            incident_spectral_flux_w_m2_hz: incident,
            surface_temperature_k: Some(500.0),
            additional_caveats: vec![
                "Validation covers the 450-600 cm-1 H2O band only.".into(),
                "HITRAN CIA is tested in a separate workflow; this run isolates line-by-line H2O absorption and ExoMol H2/He broadening.".into(),
                "This 0.1-1 bar validation column is not the high-pressure preserved super-Earth atmosphere.".into(),
            ],
            layers: vec![layer],
            catalogue: catalogue.clone(),
        };
        let spectrum = solve_line_by_line_transmission(&input)
            .expect("real ExoMolHR lines must pass through the spectral transfer solver");
        assert!(spectrum.applied_line_count > 0);
        assert!(spectrum.total_optical_depth_by_frequency.iter().any(|tau| *tau > 0.0));
        assert!(spectrum.top_of_atmosphere_transmission_by_frequency.iter().all(|value| value.is_finite() && *value >= 0.0 && *value <= 1.0));
        assert!(spectrum.absorbed_band_flux_w_m2.is_finite() && spectrum.absorbed_band_flux_w_m2 > 0.0);
        if let Ok(output) = std::env::var("PSFE_EXOMOLHR_SPECTRUM_OUTPUT") {
            std::fs::write(output, serde_json::to_vec_pretty(&spectrum).unwrap())
                .expect("write real ExoMolHR line-by-line spectrum");
        }
        eprintln!("Imported {} real ExoMolHR H2O transitions and applied {} lines in the 0.1-1 bar H2/He validation column.",
            catalogue.lines.len(), spectrum.applied_line_count);
    }

}
