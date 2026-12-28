use psfe_core::planetary_atmosphere::{AtmosphericConstituent,AtmosphericConstituentFraction};
use psfe_core::planetary_line_by_line::{
    parse_exomol_partition_function,parse_hitran_160_character_catalogue,parse_hitran_cia_catalogue,
    solve_line_by_line_transmission,HitranIsotopologueContext,HitranRecordContext,LineByLineInput,
    LineByLineLayerInput,SpectroscopicLineCatalog,SpectroscopicSpeciesMetadata,
    build_cia_continuum_optical_depth,
};
use serde_json::json;
use std::fs;

const H:f64=6.62607015e-34;
const C:f64=299_792_458.0;
const K_B:f64=1.380649e-23;
const PI:f64=std::f64::consts::PI;
const U:f64=1.66053906660e-27;

fn read_required(name:&str)->String{
    let path=std::env::var(name).unwrap_or_else(|_|panic!("{name} is required"));
    fs::read_to_string(path).unwrap_or_else(|error|panic!("cannot read {name}: {error}"))
}

fn metadata(
    species:AtmosphericConstituent,
    isotopologue_id:&str,
    molecular_mass_u:f64,
    abundance:f64,
    partition_function_text:&str,
)->SpectroscopicSpeciesMetadata{
    SpectroscopicSpeciesMetadata{
        species,isotopologue_id:isotopologue_id.into(),
        molecular_mass_kg:molecular_mass_u*U,
        target_isotopic_abundance_fraction:abundance,
        partition_function:parse_exomol_partition_function(partition_function_text).unwrap(),
    }
}

fn stellar_blackbody_flux(frequency_hz:f64)->f64{
    let temperature=5772.0;
    let radius: f64 = 6.957e8;
    let distance: f64 = 1.495978707e11;
    let x=H*frequency_hz/(K_B*temperature);
    let planck=PI*(2.0*H*frequency_hz.powi(3)/C.powi(2))/(x.exp()-1.0);
    planck*(radius/distance).powi(2)
}

#[test]
fn hitemp_lines_and_hitran_cia_drive_a_real_spectral_transfer(){
    let h2o_text=read_required("PSFE_HITEMP_H2O_PAR");
    let co2_text=read_required("PSFE_HITEMP_CO2_PAR");
    let h2o_pf=read_required("PSFE_H2O_PF_PATH");
    let co2_pf=read_required("PSFE_CO2_PF_PATH");
    let h2_h2_cia=read_required("PSFE_H2_H2_CIA_PATH");
    let h2_he_cia=read_required("PSFE_H2_HE_CIA_PATH");

    let h2o_metadata=metadata(AtmosphericConstituent::WaterVapour,"H2O-161",18.010565,0.9973173,&h2o_pf);
    let co2_metadata=metadata(AtmosphericConstituent::CarbonDioxide,"CO2-626",43.98983,0.984204,&co2_pf);
    let h2o_context=HitranIsotopologueContext{
        record_context:HitranRecordContext{molecule_id:1,isotopologue_number:1,
            species:AtmosphericConstituent::WaterVapour,reference_isotopic_abundance_fraction:0.9973173},
        isotopologue_id:"H2O-161".into(),
    };
    let co2_context=HitranIsotopologueContext{
        record_context:HitranRecordContext{molecule_id:2,isotopologue_number:1,
            species:AtmosphericConstituent::CarbonDioxide,reference_isotopic_abundance_fraction:0.984204},
        isotopologue_id:"CO2-626".into(),
    };
    let mut h2o_catalogue=parse_hitran_160_character_catalogue(
        &h2o_text,"HITEMP2010-H2O","HITEMP","2010","1500-1750 cm-1",
        "Selected high-temperature water-vapour window.",vec![h2o_metadata],&[h2o_context],
    ).unwrap();
    let co2_catalogue=parse_hitran_160_character_catalogue(
        &co2_text,"HITEMP2010-CO2","HITEMP","2010","500-750 cm-1",
        "Selected high-temperature carbon-dioxide window.",vec![co2_metadata],&[co2_context],
    ).unwrap();
    let h2o_line_count=h2o_catalogue.lines.len();
    let co2_line_count=co2_catalogue.lines.len();
    h2o_catalogue.species.extend(co2_catalogue.species);
    h2o_catalogue.lines.extend(co2_catalogue.lines);
    h2o_catalogue.lines.sort_by(|a,b|a.centre_frequency_hz.total_cmp(&b.centre_frequency_hz));
    let catalogue:SpectroscopicLineCatalog=h2o_catalogue;

    let mut cia=parse_hitran_cia_catalogue(&h2_h2_cia,"HITRAN-CIA-2011").unwrap();
    let cia_he=parse_hitran_cia_catalogue(&h2_he_cia,"HITRAN-CIA-2011").unwrap();
    cia.datasets.extend(cia_he.datasets);

    let mut wavenumbers=Vec::new();
    for index in 0..=512{
        wavenumbers.push(500.0+250.0*index as f64/512.0);
    }
    for index in 0..=512{
        wavenumbers.push(1500.0+250.0*index as f64/512.0);
    }
    let frequency_grid=wavenumbers.iter().map(|wave|wave*100.0*C).collect::<Vec<_>>();
    let mut layer=LineByLineLayerInput{
        id:"hitemp-hydrogen-rich-test-layer".into(),
        top_pressure_pa:1.0e5,bottom_pressure_pa:1.0e6,
        temperature_k:500.0,gravity_m_s2:12.0,
        composition:vec![
            AtmosphericConstituentFraction{constituent:AtmosphericConstituent::Hydrogen,mass_fraction:0.75},
            AtmosphericConstituentFraction{constituent:AtmosphericConstituent::Helium,mass_fraction:0.20},
            AtmosphericConstituentFraction{constituent:AtmosphericConstituent::WaterVapour,mass_fraction:0.04},
            AtmosphericConstituentFraction{constituent:AtmosphericConstituent::CarbonDioxide,mass_fraction:0.01},
        ],
        continuum_optical_depth_by_frequency:vec![0.0;frequency_grid.len()],
    };
    let (cia_tau,cia_caveats)=build_cia_continuum_optical_depth(&cia,&frequency_grid,&layer).unwrap();
    layer.continuum_optical_depth_by_frequency=cia_tau;
    let incident=frequency_grid.iter().map(|frequency|stellar_blackbody_flux(*frequency)).collect();
    let input=LineByLineInput{
        body_id:"hitemp-cia-hydrogen-rich-atmosphere".into(),
        frequency_grid_hz:frequency_grid.clone(),incident_spectral_flux_w_m2_hz:incident,
        surface_temperature_k:Some(500.0),
        additional_caveats:vec![
            "HITEMP2010 line data are restricted to the selected 500-750 and 1500-1750 cm-1 windows.".into(),
            "The HITRAN CIA continuum is included; H2/He foreign line broadening still requires collider-specific calibration.".into(),
        ],
        layers:vec![layer],catalogue:catalogue.clone(),
    };
    let result=solve_line_by_line_transmission(&input).unwrap();
    assert!(h2o_line_count>0&&co2_line_count>0);
    assert!(result.applied_line_count>0);
    assert!(result.absorbed_band_flux_w_m2.is_finite()&&result.absorbed_band_flux_w_m2>0.0);
    assert!(result.outgoing_thermal_band_flux_w_m2.is_finite()&&result.outgoing_thermal_band_flux_w_m2>0.0);
    assert!(result.downward_thermal_band_flux_w_m2.is_finite()&&result.downward_thermal_band_flux_w_m2>0.0);
    let report=json!({
        "catalogue":{"source":catalogue.source,"version":catalogue.source_version,
            "h2oLines":h2o_line_count,"co2Lines":co2_line_count,"combinedLines":catalogue.lines.len()},
        "cia":{"source":cia.source,"version":cia.source_version,"datasets":cia.datasets.len(),
            "caveats":cia_caveats},
        "spectralWindowsWavenumberCm":[[500.0,750.0],[1500.0,1750.0]],
        "frequencyPointCount":frequency_grid.len(),
        "layer":{"temperatureK":500.0,"topPressurePa":1.0e5,"bottomPressurePa":1.0e6},
        "lineTransfer":{"catalogueLineCount":result.line_count,"appliedLineCount":result.applied_line_count,
            "absorbedBandFluxWm2":result.absorbed_band_flux_w_m2,
            "integratedAbsorbedFraction":result.integrated_absorbed_fraction,
            "outgoingThermalBandFluxWm2":result.outgoing_thermal_band_flux_w_m2,
            "downwardThermalBandFluxWm2":result.downward_thermal_band_flux_w_m2,
            "meanTransmission":result.summary().mean_transmission,
            "maximumOpticalDepth":result.summary().maximum_optical_depth,
            "foreignBroadeningFallback":result.used_foreign_broadening_fallback,
            "caveats":result.caveats}
    });
    let report_path=std::env::var("PSFE_REPORT_PATH").unwrap_or_else(|_|"target/psfe-hitemp-line-by-line-report.json".into());
    if let Some(parent)=std::path::Path::new(&report_path).parent(){fs::create_dir_all(parent).unwrap();}
    fs::write(report_path,serde_json::to_vec_pretty(&report).unwrap()).unwrap();
}
