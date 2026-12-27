use serde::{Deserialize,Serialize};
use std::f64::consts::PI;
pub const EARTH_MASS_KG:f64=5.9722e24;
pub const JUPITER_MASS_KG:f64=1.89813e27;
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="kebab-case")]
pub enum PlanetClass{MercuryLike,Rocky,SuperEarth,OceanWorldCandidate,IcyWorld,MiniNeptune,IceGiant,GasGiant,DwarfPlanetCandidate}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SolidCompositionFractions{pub iron:f64,pub silicates:f64,pub water_ice:f64,pub carbonaceous:f64}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct PlanetClassificationInput{pub id:String,pub mass_kg:f64,pub physical_radius_m:f64,pub semi_major_axis_m:f64,pub equilibrium_temperature_k:f64,pub gas_envelope_mass_fraction:f64,pub solid_composition:SolidCompositionFractions,pub hydrostatic_equilibrium_likely:Option<bool>}
#[derive(Debug,Clone,Serialize,Deserialize,PartialEq)]
#[serde(rename_all="camelCase")]
pub struct PlanetClassificationResult{pub id:String,pub classification:PlanetClass,pub mass_earth:f64,pub mass_jupiter:f64,pub bulk_density_kg_m3:f64,pub gas_envelope_mass_fraction:f64,pub water_ice_mass_fraction:f64,pub volatile_solid_mass_fraction:f64,pub confidence:String,pub rationale:Vec<String>,pub caveats:Vec<String>}
fn pos(x:f64,n:&str)->Result<(),String>{if !x.is_finite()||x<=0.0{Err(format!("{n} must be finite and positive."))}else{Ok(())}}
fn fraction(x:f64,n:&str)->Result<(),String>{if !x.is_finite()||!(0.0..=1.0).contains(&x){Err(format!("{n} must be between 0 and 1."))}else{Ok(())}}
pub fn classify_planet(i:&PlanetClassificationInput)->Result<PlanetClassificationResult,String>{
 if i.id.trim().is_empty(){return Err("id must not be empty.".into())}
 for (x,n) in [(i.mass_kg,"massKg"),(i.physical_radius_m,"physicalRadiusM"),(i.semi_major_axis_m,"semiMajorAxisM"),(i.equilibrium_temperature_k,"equilibriumTemperatureK")]{pos(x,n)?}
 fraction(i.gas_envelope_mass_fraction,"gasEnvelopeMassFraction")?;
 let c=&i.solid_composition;let vals=[c.iron,c.silicates,c.water_ice,c.carbonaceous];for (n,v) in ["iron","silicates","waterIce","carbonaceous"].iter().zip(vals){fraction(v,&format!("solidComposition.{n}"))?}
 if (vals.iter().sum::<f64>()-1.0).abs()>1e-6{return Err("Solid composition fractions must sum to 1.".into())}
 let me=i.mass_kg/EARTH_MASS_KG;let mj=i.mass_kg/JUPITER_MASS_KG;let density=i.mass_kg/((4.0/3.0)*PI*i.physical_radius_m.powi(3));let env=i.gas_envelope_mass_fraction;
 let water=c.water_ice*(1.0-env);let volatile=(c.water_ice+c.carbonaceous)*(1.0-env);
 let mut rationale=Vec::new();let mut caveats=Vec::new();let mut confidence="moderate";let class;
 if me<0.1&&i.hydrostatic_equilibrium_likely==Some(true){class=PlanetClass::DwarfPlanetCandidate;rationale.push("Low planetary mass and supplied evidence that self-gravity may have rounded the body.".into());caveats.push("Dwarf-planet status also requires orbital-clearing and orbital-context criteria not modeled here.".into());}
 else if me<0.1&&volatile>=0.2{class=PlanetClass::DwarfPlanetCandidate;rationale.push("Small, volatile-rich body is a plausible dwarf-planet candidate.".into());caveats.push("Hydrostatic equilibrium and orbital-clearing criteria are not resolved by this stage.".into());confidence="low";}
 else if me>=30.0&&env>=0.1{class=PlanetClass::GasGiant;rationale.push("High total mass (at least 30 Earth masses) and a substantial gas envelope.".into());}
 else if me>=5.0&&me<30.0&&env>=0.01&&volatile>=0.2{class=PlanetClass::IceGiant;rationale.push("Intermediate giant-planet mass, measurable gas envelope and volatile-rich solid component.".into());}
 else if (me>=2.0&&env>=0.01)||(me>=0.1&&me<2.0&&env>=0.1){class=PlanetClass::MiniNeptune;rationale.push("A measurable H/He envelope is dynamically important: at least 1% for planets of 2 Earth masses or more, or at least 10% for lower-mass planets.".into());if me<2.0{caveats.push("Low-mass, envelope-dominated planets are grouped with mini-Neptunes; long-term atmospheric retention depends on XUV escape and formation history.".into());confidence="low";}}
 else if water>=0.35&&env<0.1{class=PlanetClass::OceanWorldCandidate;rationale.push("Water ice accounts for at least 35% of total body mass, with no substantial gas envelope.".into());caveats.push("The model tracks bulk water inventory, not liquid phase, ocean depth, pressure or surface state; an actual liquid ocean is not proven.".into());}
 else if volatile>=0.35&&env<0.1{class=PlanetClass::IcyWorld;rationale.push("Water ice and carbonaceous solids dominate the volatile-rich solid inventory.".into());}
 else if c.iron>=0.45&&me<=2.0&&env<0.1{class=PlanetClass::MercuryLike;rationale.push("Iron-rich solid composition and terrestrial-scale mass.".into());}
 else if me<2.0&&env<0.1{class=PlanetClass::Rocky;rationale.push("Low-mass, predominantly refractory solid body without a substantial H/He envelope; a secondary atmosphere may still be present and does not change this bulk class.".into());}
 else{class=PlanetClass::SuperEarth;rationale.push("High-mass solid-dominated planet, without the envelope fraction required for a Neptune-like classification.".into());}
 if i.equilibrium_temperature_k>1000.0&&volatile>0.2{caveats.push("High equilibrium temperature may drive volatile loss; this classification uses supplied bulk composition and does not calculate atmospheric escape.".into());confidence="low";}
 if i.equilibrium_temperature_k<80.0&&water>0.2{rationale.push("Low equilibrium temperature is compatible with long-term retention of water ice.".into());}
 if density<500.0||density>25000.0{caveats.push("Derived bulk density is outside the broad range expected for ordinary planetary bodies; verify mass, radius and composition inputs.".into());confidence="low";}
 if env>0.0&&env<0.1{caveats.push("A sub-dominant H/He envelope is represented; low-mass bodies remain in terrestrial classes below the 10% envelope boundary.".into());}
 Ok(PlanetClassificationResult{id:i.id.clone(),classification:class,mass_earth:me,mass_jupiter:mj,bulk_density_kg_m3:density,gas_envelope_mass_fraction:env,water_ice_mass_fraction:water,volatile_solid_mass_fraction:volatile,confidence:confidence.into(),rationale,caveats})
}
#[cfg(test)]mod tests{use super::*;fn sample()->PlanetClassificationInput{PlanetClassificationInput{id:"earth".into(),mass_kg:EARTH_MASS_KG,physical_radius_m:6.371e6,semi_major_axis_m:1.496e11,equilibrium_temperature_k:288.0,gas_envelope_mass_fraction:0.0,solid_composition:SolidCompositionFractions{iron:0.32,silicates:0.48,water_ice:0.15,carbonaceous:0.05},hydrostatic_equilibrium_likely:None}}#[test]fn rocky_body_is_classified(){assert_eq!(classify_planet(&sample()).unwrap().classification,PlanetClass::Rocky)}#[test]fn gas_envelope_changes_class(){let mut i=sample();i.mass_kg=10.0*EARTH_MASS_KG;i.gas_envelope_mass_fraction=0.05;assert_eq!(classify_planet(&i).unwrap().classification,PlanetClass::MiniNeptune)}
 #[test]fn low_mass_planets_need_a_dominant_envelope_to_be_mini_neptunes(){let mut i=sample();i.mass_kg=0.8*EARTH_MASS_KG;i.gas_envelope_mass_fraction=0.7;assert_eq!(classify_planet(&i).unwrap().classification,PlanetClass::MiniNeptune);i.mass_kg=1.8*EARTH_MASS_KG;i.gas_envelope_mass_fraction=0.6;assert_eq!(classify_planet(&i).unwrap().classification,PlanetClass::MiniNeptune);i.mass_kg=1.0*EARTH_MASS_KG;i.gas_envelope_mass_fraction=0.05;assert_eq!(classify_planet(&i).unwrap().classification,PlanetClass::Rocky)}
 #[test]fn all_remaining_ts_planet_classes_are_represented(){
  let mut i=sample();i.mass_kg=5.0*EARTH_MASS_KG;assert_eq!(classify_planet(&i).unwrap().classification,PlanetClass::SuperEarth);
  i=sample();i.solid_composition=SolidCompositionFractions{iron:0.65,silicates:0.25,water_ice:0.05,carbonaceous:0.05};assert_eq!(classify_planet(&i).unwrap().classification,PlanetClass::MercuryLike);
  i=sample();i.solid_composition=SolidCompositionFractions{iron:0.1,silicates:0.2,water_ice:0.6,carbonaceous:0.1};assert_eq!(classify_planet(&i).unwrap().classification,PlanetClass::OceanWorldCandidate);
  i=sample();i.solid_composition=SolidCompositionFractions{iron:0.1,silicates:0.3,water_ice:0.3,carbonaceous:0.3};assert_eq!(classify_planet(&i).unwrap().classification,PlanetClass::IcyWorld);
  i=sample();i.mass_kg=15.0*EARTH_MASS_KG;i.gas_envelope_mass_fraction=0.08;i.solid_composition=SolidCompositionFractions{iron:0.08,silicates:0.27,water_ice:0.5,carbonaceous:0.15};assert_eq!(classify_planet(&i).unwrap().classification,PlanetClass::IceGiant);
  i=sample();i.mass_kg=100.0*EARTH_MASS_KG;i.gas_envelope_mass_fraction=0.7;assert_eq!(classify_planet(&i).unwrap().classification,PlanetClass::GasGiant);
  i=sample();i.mass_kg=0.03*EARTH_MASS_KG;i.solid_composition=SolidCompositionFractions{iron:0.05,silicates:0.25,water_ice:0.5,carbonaceous:0.2};assert_eq!(classify_planet(&i).unwrap().classification,PlanetClass::DwarfPlanetCandidate);
 }
 #[test]fn invalid_composition_is_rejected(){let mut i=sample();i.solid_composition.iron=0.9;assert!(classify_planet(&i).is_err())}}
