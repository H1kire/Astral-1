use psfe_core::planetary_atmosphere::{AtmosphericConstituent,AtmosphericConstituentFraction};
use psfe_core::planetary_line_by_line::{
    build_cia_continuum_optical_depth,parse_hitran_cia_catalogue,LineByLineLayerInput,
};
use serde_json::json;
use std::collections::BTreeSet;
use std::fs;

#[test]
fn real_hitran_hydrogen_cia_tables_produce_layer_continuum_opacity(){
    let h2_h2_path=std::env::var("PSFE_H2_H2_CIA_PATH").expect("PSFE_H2_H2_CIA_PATH is required");
    let h2_he_path=std::env::var("PSFE_H2_HE_CIA_PATH").expect("PSFE_H2_HE_CIA_PATH is required");
    let h2_h2_text=fs::read_to_string(h2_h2_path).expect("read H2-H2 CIA table");
    let h2_he_text=fs::read_to_string(h2_he_path).expect("read H2-He CIA table");
    let mut catalogue=parse_hitran_cia_catalogue(&h2_h2_text,"HITRAN-CIA-2011").expect("parse H2-H2 CIA");
    let h2_he=parse_hitran_cia_catalogue(&h2_he_text,"HITRAN-CIA-2011").expect("parse H2-He CIA");
    catalogue.datasets.extend(h2_he.datasets);
    let pairs=catalogue.datasets.iter().map(|dataset|dataset.pair_label.clone()).collect::<BTreeSet<_>>();
    assert!(pairs.contains("H2-H2"));
    assert!(pairs.contains("H2-He"));

    let frequency_grid=(0..=4096).map(|index|{
        let wavenumber_cm=20.0+(5000.0-20.0)*index as f64/4096.0;
        wavenumber_cm*100.0*299_792_458.0
    }).collect::<Vec<_>>();
    let layer=LineByLineLayerInput{
        id:"h2-he-cia-acceptance-layer".into(),
        top_pressure_pa:1.0e5,bottom_pressure_pa:1.0e6,
        temperature_k:500.0,gravity_m_s2:12.0,
        composition:vec![
            AtmosphericConstituentFraction{constituent:AtmosphericConstituent::Hydrogen,mass_fraction:0.85},
            AtmosphericConstituentFraction{constituent:AtmosphericConstituent::Helium,mass_fraction:0.15},
        ],
        continuum_optical_depth_by_frequency:vec![0.0;frequency_grid.len()],
    };
    let (tau,caveats)=build_cia_continuum_optical_depth(&catalogue,&frequency_grid,&layer)
        .expect("build CIA optical depth");
    let maximum=tau.iter().copied().fold(0.0_f64,f64::max);
    let nonzero=tau.iter().filter(|value|**value>0.0).count();
    assert!(maximum.is_finite()&&maximum>0.0,"real CIA data must produce nonzero finite opacity");
    assert!(nonzero>100,"CIA opacity should cover a meaningful part of the supplied band");
    let report=json!({
        "source":catalogue.source,
        "sourceVersion":catalogue.source_version,
        "datasetCount":catalogue.datasets.len(),
        "collisionPairs":pairs,
        "temperatureRangeK":[
            catalogue.datasets.iter().map(|dataset|dataset.temperature_k).fold(f64::INFINITY,f64::min),
            catalogue.datasets.iter().map(|dataset|dataset.temperature_k).fold(0.0_f64,f64::max)
        ],
        "spectralBandWavenumberCm":[20.0,5000.0],
        "frequencyPointCount":frequency_grid.len(),
        "layer":{"topPressurePa":layer.top_pressure_pa,"bottomPressurePa":layer.bottom_pressure_pa,
            "temperatureK":layer.temperature_k,"hydrogenMassFraction":0.85,"heliumMassFraction":0.15},
        "maximumOpticalDepth":maximum,
        "nonzeroFrequencyPoints":nonzero,
        "caveats":caveats
    });
    let report_path=std::env::var("PSFE_REPORT_PATH").unwrap_or_else(|_|"target/psfe-hitran-cia-report.json".into());
    if let Some(parent)=std::path::Path::new(&report_path).parent(){fs::create_dir_all(parent).unwrap();}
    fs::write(report_path,serde_json::to_vec_pretty(&report).unwrap()).unwrap();
}
