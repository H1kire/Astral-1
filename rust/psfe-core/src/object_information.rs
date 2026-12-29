//! Precomputed, queryable information about every resolved celestial object.
//! Small bodies remain collective statistical populations; individual particle records are intentionally omitted.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum ObjectInformationKind { Cluster, Star, Planet, Satellite }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct InformationField {
    pub value: Value,
    /// calculated, modelled, estimated, observed, imported, or unknown
    pub status: String,
    pub source: String,
    pub unit: Option<String>,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ObjectInformationSections {
    pub physical: BTreeMap<String, InformationField>,
    pub composition: BTreeMap<String, InformationField>,
    pub interior: BTreeMap<String, InformationField>,
    pub atmosphere: BTreeMap<String, InformationField>,
    pub thermal: BTreeMap<String, InformationField>,
    pub rotation: BTreeMap<String, InformationField>,
    pub orbit: BTreeMap<String, InformationField>,
    pub magnetic: BTreeMap<String, InformationField>,
    pub evolution: BTreeMap<String, InformationField>,
    pub environment: BTreeMap<String, InformationField>,
    pub populations: BTreeMap<String, InformationField>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CelestialObjectInformation {
    pub schema_version: u32,
    pub object_id: String,
    pub parent_id: Option<String>,
    pub kind: ObjectInformationKind,
    pub display_name: String,
    pub classification: Option<String>,
    pub sections: ObjectInformationSections,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ObjectInformationCatalog {
    pub schema_version: u32,
    pub system_id: String,
    pub objects: Vec<CelestialObjectInformation>,
    /// Statistical populations only; no per-asteroid/comet/dust-grain objects.
    pub small_body_populations: Vec<Value>,
}

impl ObjectInformationCatalog {
    pub fn get(&self, object_id: &str) -> Option<&CelestialObjectInformation> {
        self.objects.iter().find(|object| object.object_id == object_id)
    }
    pub fn by_kind(&self, kind: ObjectInformationKind) -> impl Iterator<Item = &CelestialObjectInformation> {
        self.objects.iter().filter(move |object| object.kind == kind)
    }
    pub fn to_json(&self) -> Result<String, serde_json::Error> { serde_json::to_string(self) }
}

fn put(map: &mut BTreeMap<String, InformationField>, key: &str, value: Value, status: &str, source: &str, unit: Option<&str>) {
    map.insert(key.to_string(), InformationField {
        value, status: status.to_string(), source: source.to_string(),
        unit: unit.map(str::to_string), note: None,
    });
}
fn number(map: &mut BTreeMap<String, InformationField>, key: &str, value: Option<f64>, unit: &str, source: &str) {
    if let Some(value) = value.filter(|v| v.is_finite()) {
        put(map, key, serde_json::json!(value), "calculated", source, Some(unit));
    }
}
fn copy_fields(target: &mut BTreeMap<String, InformationField>, source: &Value, keys: &[&str], origin: &str) {
    if let Some(object) = source.as_object() {
        for key in keys {
            if let Some(value) = object.get(*key).filter(|v| !v.is_null()) {
                put(target, key, value.clone(), "modelled", origin, None);
            }
        }
    }
}

fn classification_name(source: &Value) -> Option<String> {
    source.get("classification")
        .and_then(|value| value.get("classification").or(Some(value)))
        .and_then(Value::as_str)
        .map(str::to_owned)
}

fn expected_small_body_count(source: &Value) -> Option<f64> {
    for key in ["expectedObjectCount", "totalExpectedObjectCount", "expectedCount"] {
        if let Some(value) = source.get(key).and_then(Value::as_f64).filter(|v| v.is_finite() && *v >= 0.0) {
            return Some(value);
        }
    }
    None
}

fn ring_count(source: &Value) -> Option<usize> {
    let rings = source.get("rings").or_else(|| source.get("ringSystem"))?;
    if rings.is_null() { return None; }
    if let Some(items) = rings.as_array() { return Some(items.len()); }
    if let Some(count) = rings.get("ringCount").and_then(Value::as_u64) { return Some(count as usize); }
    if let Some(items) = rings.get("rings").and_then(Value::as_array) { return Some(items.len()); }
    Some(1)
}

/// Transfer an independently generated satellite passport into the queryable object index.
fn apply_satellite_passport(info: &mut CelestialObjectInformation, passport: &Value) {
    info.classification = classification_name(passport);
    copy_fields(&mut info.sections.composition, passport,
        &["solidComposition", "mineralogicalComposition", "layeredMaterialComposition",
          "composition", "compositionSource", "cpdTemperatureK", "bulkComposition",
          "elementalAbundances", "volatileInventory", "elementMassFractions",
          "moleFractions", "materialInventory"],
        "satellite planetary-generation passport");
    copy_fields(&mut info.sections.interior, passport,
        &["planetaryPassport", "structure", "planetaryStructure", "generationPipeline",
          "interior", "interiorPhaseProfile", "interiorLayers", "core", "mantle",
          "crust", "iceShell", "layerMasses", "layerRadii", "giantEnvelope",
          "giantStructure", "surfaceRegions"],
        "satellite planetary-generation passport");
    copy_fields(&mut info.sections.atmosphere, passport,
        &["atmosphere", "atmosphereRegime", "atmosphereProfile", "atmosphericComposition",
          "atmosphericElementalComposition", "atmosphericElementalInventory",
          "cloudCondensation", "cloudLayers"],
        "satellite planetary-generation passport");
    if let Some(atmosphere) = passport.get("atmosphere") {
        copy_fields(&mut info.sections.atmosphere, atmosphere,
            &["surfacePressurePa", "atmosphericMassKg", "atmosphericScaleHeightM",
              "meanMolecularMassKg"],
            "satellite atmosphere model");
    }
    copy_fields(&mut info.sections.thermal, passport,
        &["thermal", "thermalColumn", "temperatureK", "equilibriumTemperatureK",
          "surfaceTemperatureK", "internalHeatFluxWm2", "albedo"],
        "satellite planetary-generation passport");
    copy_fields(&mut info.sections.environment, passport,
        &["surfaceGravityMPerS2", "escapeVelocityMS", "stellarFluxWm2",
          "parentTidalHeatingWm2", "radiationEnvironment", "orbitalEnvironment",
          "sourceAnnulusIndex", "origin"],
        "satellite planetary-generation passport");
    if let Some(caveats) = passport.get("caveats").and_then(Value::as_array) {
        info.caveats.extend(caveats.iter().filter_map(Value::as_str).map(str::to_owned));
    }
    if let Some(export) = passport.get("export").filter(|value| !value.is_null()) {
        put(&mut info.sections.interior, "planetaryGenerationExport", export.clone(),
            "modelled", "satellite planetary-generation export", None);
    }
}

/// Build the complete object-information index once, after a stellar system has formed.
/// This function indexes existing physics outputs; it does not invent missing physical values.
pub fn build_system_object_information(system: &crate::stellar_population::PopulationSystemRecord) -> ObjectInformationCatalog {
    let mut objects = Vec::with_capacity(1 + system.planets.len() + system.satellite_count);
    let mut star = CelestialObjectInformation {
        schema_version: 1, object_id: system.star_id.clone(), parent_id: None,
        kind: ObjectInformationKind::Star, display_name: system.star_id.clone(),
        classification: Some(system.spectral_class.clone()), sections: ObjectInformationSections::default(),
        caveats: Vec::new(),
    };
    for (key, value, unit) in [
        ("massSolar", system.stellar_mass_solar, "M_sun"),
        ("radiusSolar", system.stellar_radius_solar, "R_sun"),
        ("luminositySolar", system.stellar_luminosity_solar, "L_sun"),
        ("effectiveTemperatureK", system.effective_temperature_k, "K"),
        ("metallicityDex", system.metallicity_dex, "dex"),
    ] { put(&mut star.sections.physical, key, serde_json::json!(value), "calculated", "stellar-population pipeline", Some(unit)); }
    for (key, value, unit) in [
        ("diskMassSolar", system.disk_mass_solar, "M_sun"),
        ("diskInnerRadiusAu", system.disk_inner_radius_au, "AU"),
        ("diskOuterRadiusAu", system.disk_outer_radius_au, "AU"),
        ("diskLifetimeMyr", system.disk_lifetime_myr, "Myr"),
    ] { put(&mut star.sections.environment, key, serde_json::json!(value), "calculated", "circumstellar disk model", Some(unit)); }
    if let Some(evolution) = &system.stellar_evolution {
        put(&mut star.sections.evolution, "stellarEvolution", evolution.clone(), "modelled", "stellar evolution pipeline", None);
        copy_fields(&mut star.sections.rotation, evolution, &["rotationPeriodSeconds", "rotationRate", "angularMomentum"], "stellar evolution pipeline");
        copy_fields(&mut star.sections.magnetic, evolution, &["magneticFieldTesla", "magneticActivity", "wind"], "stellar evolution pipeline");
        copy_fields(&mut star.sections.physical, evolution, &["ageSeconds", "currentMassKg", "currentRadiusM", "currentLuminosityW", "surfaceGravityMPerS2"], "stellar evolution pipeline");
        // The extended track is the authoritative game-scale evolutionary state.
        // Promote its key values into searchable passport sections while retaining
        // the complete nested record above for reproducibility and future UI detail.
        if let Some(track) = evolution.get("stellarTrack").filter(|value| value.is_object()) {
            copy_fields(&mut star.sections.evolution, track, &[
                "stage", "stageProgress", "remnant", "ageSeconds",
                "preMainSequenceLifetimeSeconds", "zeroAgeMainSequenceAgeSeconds",
                "mainSequenceLifetimeSeconds", "estimatedLifetimeSeconds",
                "events", "caveats", "windRegime", "windMassLossRateKgPerSecond",
                "coreCollapseEnergyJ", "preCollapseMassKg",
                "neutronStarBirthPeriodSeconds", "neutronStarCurrentPeriodSeconds",
                "neutronStarSurfaceFieldTesla", "spinDownLuminosityW",
                "natalKickVelocityMS",
            ], "calibrated stellar-track model");
            copy_fields(&mut star.sections.physical, track, &[
                "currentMassKg", "radiusM", "luminosityW", "effectiveTemperatureK",
                "surfaceGravityMPerS2", "massLostKg", "engulfedPlanetMassKg",
            ], "calibrated stellar-track model");
            copy_fields(&mut star.sections.environment, track, &[
                "maximumRadiusM", "maximumRadiusAgeSeconds",
                "maximumEngulfmentRadiusM", "maximumEngulfmentAgeSeconds",
                "stellarMassAtMaximumEngulfmentRadiusKg",
            ], "stellar photosphere and planetary-engulfment history");
        }
    } else {
        star.caveats.push("Detailed stellar-evolution state was not supplied by this run.".into());
    }
    objects.push(star);

    let mut small_body_populations = Vec::new();
    if let Some(population) = &system.small_body_population {
        small_body_populations.push(serde_json::json!({"ownerId":system.star_id,"scope":"circumstellar","population":population}));
    }

    for planet in &system.planets {
        let mut p = CelestialObjectInformation {
            schema_version: 1, object_id: planet.id.clone(), parent_id: Some(system.star_id.clone()),
            kind: ObjectInformationKind::Planet, display_name: planet.id.clone(),
            classification: classification_name(&planet.game_data), sections: ObjectInformationSections::default(), caveats: Vec::new(),
        };
        number(&mut p.sections.physical, "massKg", Some(planet.mass_kg), "kg", "planet formation pipeline");
        number(&mut p.sections.physical, "radiusM", Some(planet.radius_m), "m", "planet formation pipeline");
        number(&mut p.sections.physical, "bulkDensityKgM3", planet.bulk_density_kg_m3, "kg/m^3", "planet formation pipeline");
        number(&mut p.sections.physical, "surfaceGravityMPerS2",
            Some(6.67430e-11 * planet.mass_kg / planet.radius_m.powi(2)),
            "m/s^2", "Newtonian surface gravity from total mass and reference radius");
        number(&mut p.sections.orbit, "semiMajorAxisM", planet.semi_major_axis_m, "m", "orbital solution");
        number(&mut p.sections.orbit, "eccentricity", planet.eccentricity, "1", "orbital solution");
        number(&mut p.sections.orbit, "inclinationRad", planet.inclination_rad, "rad", "orbital solution");
        copy_fields(&mut p.sections.composition, &planet.game_data, &["solidComposition","mineralogicalComposition","layeredMaterialComposition","composition","bulkComposition","elementalAbundances","volatileInventory","elementMassFractions","moleFractions"], "planetary material-composition pipeline");
        copy_fields(&mut p.sections.composition, &planet.game_data, &["materialInventory"], "conserved planetary material ledger");
        copy_fields(&mut p.sections.interior, &planet.game_data, &["structure","interior","interiorPhaseProfile","interiorLayers","core","mantle","crust","layerMasses","layerRadii","giantEnvelope","giantStructure"], "planetary interior and giant-envelope pipeline");
        copy_fields(&mut p.sections.atmosphere, &planet.game_data, &["atmosphere","atmosphericComposition","atmosphericElementalComposition","surfacePressurePa","meanMolecularWeight","atmosphereMassKg","scaleHeightM"], "planetary atmosphere and elemental-inventory pipeline");
        copy_fields(&mut p.sections.thermal, &planet.game_data, &["temperatureK","equilibriumTemperatureK","surfaceTemperatureK","greenhouseEffect","internalHeatFluxWm2","albedo"], "planet physics output");
        copy_fields(&mut p.sections.rotation, &planet.game_data, &["rotationPeriodSeconds","obliquityRad","axialTiltRad","angularVelocityRadS"], "planet physics output");
        copy_fields(&mut p.sections.magnetic, &planet.game_data, &["magneticFieldTesla","magneticMomentAm2","magnetosphere"], "planet physics output");
        copy_fields(&mut p.sections.evolution, &planet.game_data, &["formationHistory","evolution","ageSeconds","differentiationState","geologicalActivity"], "planet physics output");
        copy_fields(&mut p.sections.environment, &planet.game_data, &["hillRadiusM","sphereOfInfluenceM","habitableZoneStatus","stellarFluxWm2","escapeVelocityMS","surfaceGravityMS2"], "planet physics output");
        copy_fields(&mut p.sections.populations, &planet.game_data, &["circumplanetarySmallBodyPopulation","rings","ringSystem"], "planet physics output");
        if let Some(population) = planet.game_data.get("circumplanetarySmallBodyPopulation").filter(|v| !v.is_null()) {
            put(&mut p.sections.populations, "hasSmallBodyBelt", serde_json::json!(true), "modelled", "circumplanetary small-body population", None);
            if let Some(count) = expected_small_body_count(population) {
                number(&mut p.sections.populations, "smallBodyExpectedObjectCount", Some(count), "objects (expected)", "circumplanetary small-body population");
            }
            let belt_count = population.get("reservoirs").and_then(Value::as_array).map(|items| items.len()).unwrap_or(1);
            put(&mut p.sections.populations, "smallBodyBeltCount", serde_json::json!(belt_count), "calculated", "circumplanetary small-body population", Some("belts"));
        } else {
            put(&mut p.sections.populations, "hasSmallBodyBelt", Value::Null, "unknown", "no planet-local population supplied", None);
            put(&mut p.sections.populations, "smallBodyExpectedObjectCount", Value::Null, "unknown", "no planet-local population supplied", Some("objects (expected)"));
        }
        if let Some(count) = ring_count(&planet.game_data) {
            put(&mut p.sections.populations, "hasRings", serde_json::json!(count > 0), "modelled", "planet physics output", None);
            put(&mut p.sections.populations, "ringCount", serde_json::json!(count), "calculated", "planet physics output", Some("rings"));
        } else {
            put(&mut p.sections.populations, "hasRings", Value::Null, "unknown", "no ring-system result supplied", None);
            put(&mut p.sections.populations, "ringCount", Value::Null, "unknown", "no ring-system result supplied", Some("rings"));
        }
        if p.sections.composition.is_empty() { p.caveats.push("Detailed bulk and elemental composition is not available in the source physics record.".into()); }
        if p.sections.interior.is_empty() { p.caveats.push("Resolved interior layers are not available in the source physics record.".into()); }
        if p.sections.atmosphere.is_empty() { p.caveats.push("Atmospheric data is not resolved; missing data does not imply an airless body.".into()); }
        if let Some(pop) = planet.game_data.get("circumplanetarySmallBodyPopulation").filter(|v| !v.is_null()) {
            small_body_populations.push(serde_json::json!({"ownerId":planet.id,"scope":"circumplanetary","population":pop}));
        }
        objects.push(p);

        for moon in &planet.satellites {
            let mut m = CelestialObjectInformation {
                schema_version: 1, object_id: moon.id.clone(), parent_id: Some(planet.id.clone()),
                kind: ObjectInformationKind::Satellite, display_name: moon.id.clone(),
                classification: None, sections: ObjectInformationSections::default(), caveats: Vec::new(),
            };
            number(&mut m.sections.physical, "massKg", Some(moon.mass_kg), "kg", "satellite formation pipeline");
            number(&mut m.sections.physical, "radiusM", Some(moon.radius_m), "m", "satellite formation pipeline");
            number(&mut m.sections.physical, "surfaceGravityMPerS2",
                Some(6.67430e-11 * moon.mass_kg / moon.radius_m.powi(2)),
                "m/s^2", "Newtonian surface gravity from satellite mass and reference radius");
            number(&mut m.sections.orbit, "semiMajorAxisM", moon.semi_major_axis_m, "m", "satellite orbit solution");
            number(&mut m.sections.orbit, "eccentricity", moon.eccentricity, "1", "satellite orbit solution");
            number(&mut m.sections.orbit, "inclinationRad", moon.inclination_rad, "rad", "satellite orbit solution");
            number(&mut m.sections.orbit, "orbitalPeriodSeconds", moon.orbital_period_seconds, "s", "satellite orbit solution");
            let satellite_passport = planet.game_data.get("satellitePassports")
                .and_then(|passports| passports.get(&moon.id))
                .filter(|value| value.is_object());
            if let Some(passport) = satellite_passport {
                apply_satellite_passport(&mut m, passport);
            } else {
                m.caveats.push("A physical class is not assigned until satellite composition or a dedicated satellite-classification result is available; mass and radius alone are insufficient to distinguish rocky, icy and volatile-rich bodies.".into());
                m.caveats.push("Composition, interior, atmosphere and thermal state are only populated when a dedicated satellite model supplies them.".into());
            }
            objects.push(m);
        }
    }
    ObjectInformationCatalog { schema_version: 1, system_id: system.star_id.clone(), objects, small_body_populations }
}

pub fn build_cluster_object_information(
    cluster: &crate::cluster::StellarCluster,
    cloud: Option<&crate::stellar_population::CloudAudit>,
    clumps: &[crate::stellar_population::NebulaClumpRecord],
    dynamics: Option<&crate::stellar_population::ClusterDynamicsAudit>,
) -> CelestialObjectInformation {
    let mut info = CelestialObjectInformation {
        schema_version: 1, object_id: format!("cluster-{}", cluster.seed), parent_id: None,
        kind: ObjectInformationKind::Cluster, display_name: format!("Stellar cluster {}", cluster.seed),
        classification: Some("stellar-cluster".into()), sections: ObjectInformationSections::default(), caveats: Vec::new(),
    };
    put(&mut info.sections.physical, "starCount", serde_json::json!(cluster.star_count), "calculated", "cluster population", Some("objects"));
    put(&mut info.sections.physical, "totalStellarMassKg", serde_json::json!(cluster.total_stellar_mass_kg), "calculated", "cluster population", Some("kg"));
    put(&mut info.sections.physical, "halfMassRadiusM", serde_json::json!(cluster.half_mass_radius_m), "calculated", "cluster initial conditions", Some("m"));
    put(&mut info.sections.composition, "meanMetallicityDex", serde_json::json!(cluster.mean_metallicity_dex), "modelled", "cluster initial conditions", Some("dex"));
    put(&mut info.sections.rotation, "virialRatio", serde_json::json!(cluster.virial_ratio), "modelled", "cluster initial conditions", Some("K/|W|"));
    put(&mut info.sections.environment, "massFunction", serde_json::json!(cluster.mass_function), "modelled", "cluster initial conditions", None);
    put(&mut info.sections.environment, "spatialModel", serde_json::json!(cluster.spatial_model), "modelled", "cluster initial conditions", None);
    put(&mut info.sections.environment, "velocityModel", serde_json::json!(cluster.velocity_model), "modelled", "cluster initial conditions", None);
    put(&mut info.sections.populations, "memberStarCount", serde_json::json!(cluster.stars.len()), "calculated", "cluster population", Some("objects"));
    if let Some(cloud) = cloud {
        put(&mut info.sections.environment, "molecularCloud", serde_json::to_value(cloud).unwrap_or(Value::Null), "modelled", "cloud audit", None);
    }
    if !clumps.is_empty() {
        put(&mut info.sections.populations, "nebulaClumps", serde_json::to_value(clumps).unwrap_or(Value::Null), "modelled", "nebula fragmentation model", None);
    }
    if let Some(dynamics) = dynamics {
        put(&mut info.sections.evolution, "clusterDynamics", serde_json::to_value(dynamics).unwrap_or(Value::Null), "calculated", "cluster N-body integration", None);
    } else {
        info.caveats.push("Mutual cluster dynamics were not integrated for this scenario.".into());
    }
    info
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stellar_population::{PlanetRecord, PopulationSystemRecord, SatelliteRecord};
    #[test]
    fn object_information_indexes_star_planets_and_satellites_without_individual_small_body_objects() {
        let mut system = PopulationSystemRecord {
            ordinal: 1, star_id: "star-a".into(), seed: "seed".into(), status: "complete".into(),
            error: None, spectral_class: "G2V".into(), stellar_mass_solar: 1.0,
            stellar_radius_solar: 1.0, stellar_luminosity_solar: 1.0, effective_temperature_k: 5772.0,
            metallicity_dex: 0.0, disk_mass_solar: 0.02, disk_inner_radius_au: 0.1,
            disk_outer_radius_au: 100.0, disk_lifetime_myr: 4.0, stellar_formation_time_offset_myr: 0.0,
            planet_count: 1, satellite_count: 1,
            planets: vec![PlanetRecord {
                id: "planet-a".into(), mass_kg: 5.97e24, radius_m: 6.37e6,
                semi_major_axis_m: Some(1.496e11), eccentricity: Some(0.0167), inclination_rad: Some(0.0),
                bulk_density_kg_m3: Some(5514.0), game_data: serde_json::json!({
                    "atmosphere":{"pressurePa":101325.0},
                    "solidComposition":{"iron":0.32,"silicates":0.48,"waterIce":0.15,"carbonaceous":0.05},
                    "materialInventory":{"massConservationErrorKg":0.0},
                    "mineralogicalComposition":{"mineralInventory":[{"name":"Forsterite","massKg":1.0}],"elementalInventory":[{"symbol":"Mg","massKg":1.0}]},
                    "layeredMaterialComposition":{"layers":[{"layer":"mantle","massKg":1.0}]},
                    "giantEnvelope":{"regime":"gas-giant","layers":[{"kind":"metallic-hydrogen-helium"}]},
                    "giantStructure":{"converged":true,"massConservationErrorKg":0.0}
                }),
                satellite_count: 1, satellites: vec![SatelliteRecord {
                    id: "moon-a".into(), mass_kg: 7.35e22, radius_m: 1.737e6,
                    semi_major_axis_m: Some(3.844e8), eccentricity: Some(0.055), inclination_rad: Some(0.0),
                    orbital_period_seconds: Some(2.36e6), origin: Some("giant-impact".into()),
                }],
            }],
            system_wall_time_milliseconds: 1.0, pipeline_wall_time_milliseconds: 1.0,
            stage_wall_time_milliseconds: 1.0, stellar_evolution: None, satellite_systems: None,
            circumplanetary_material_ledger: None, gas_accretion_audit: None,
            small_body_population: None, object_information: None, completed: true,
        };
        system.stellar_evolution = Some(serde_json::json!({
            "stellarTrack": {
                "stage": "red-giant-branch",
                "stageProgress": 0.42,
                "remnant": "none",
                "ageSeconds": 3.0e17,
                "currentMassKg": 1.8e30,
                "radiusM": 6.9e10,
                "luminosityW": 2.0e28,
                "effectiveTemperatureK": 4100.0,
                "massLostKg": 1.0e29,
                "maximumRadiusM": 1.0e11,
                "maximumRadiusAgeSeconds": 3.1e17,
                "windRegime": "reimers-rgb"
            }
        }));
        let catalog = build_system_object_information(&system);
        assert_eq!(catalog.objects.len(), 3);
        let star = catalog.get("star-a").unwrap();
        assert_eq!(star.sections.evolution.get("stage").unwrap().value, "red-giant-branch");
        assert_eq!(star.sections.evolution.get("windRegime").unwrap().value, "reimers-rgb");
        assert_eq!(star.sections.physical.get("currentMassKg").unwrap().value.as_f64(), Some(1.8e30));
        assert_eq!(star.sections.environment.get("maximumRadiusM").unwrap().value.as_f64(), Some(1.0e11));
        assert!(catalog.get("star-a").is_some());
        assert!(catalog.get("planet-a").unwrap().sections.atmosphere.contains_key("atmosphere"));
        assert!(catalog.get("planet-a").unwrap().sections.composition.contains_key("mineralogicalComposition"));
        assert!(catalog.get("planet-a").unwrap().sections.composition.contains_key("layeredMaterialComposition"));
        assert!(catalog.get("planet-a").unwrap().sections.composition.contains_key("solidComposition"));
        assert!(catalog.get("planet-a").unwrap().sections.composition.contains_key("materialInventory"));
        assert!(catalog.get("planet-a").unwrap().sections.interior.contains_key("giantEnvelope"));
        assert!(catalog.get("planet-a").unwrap().sections.interior.contains_key("giantStructure"));
        assert!(catalog.get("moon-a").is_some());
        assert!(catalog.small_body_populations.is_empty());
        let planet = catalog.get("planet-a").unwrap();
        let gravity = planet.sections.physical.get("surfaceGravityMPerS2").unwrap().value.as_f64().unwrap();
        assert!((gravity - 9.82).abs() < 0.1);
        assert_eq!(planet.sections.populations.get("hasRings").unwrap().status, "unknown");
        let moon = catalog.get("moon-a").unwrap();
        assert!(moon.sections.physical.contains_key("surfaceGravityMPerS2"));
        assert!(moon.classification.is_none());
        assert_eq!(catalog.by_kind(ObjectInformationKind::Planet).count(), 1);

        // A generated moon passport must populate the same queryable sections as a planet.
        system.planets[0].game_data["satellitePassports"] = serde_json::json!({
            "moon-a": {
                "classification": {"classification": "icy-moon"},
                "solidComposition": {"waterIce": 0.62, "silicates": 0.30, "iron": 0.08},
                "structure": {"crust": {"iceShellThicknessM": 12000.0}},
                "interior": {"subsurfaceOcean": {"present": true, "depthM": 25000.0}},
                "atmosphere": {
                    "surfacePressurePa": 1.0e5,
                    "atmosphericMassKg": 1.0e16,
                    "atmosphericScaleHeightM": 1.0e6,
                    "meanMolecularMassKg": 2.3e-3
                },
                "atmosphereRegime": "profiled",
                "thermal": {"surfaceTemperatureK": 110.0},
                "cloudCondensation": {"totalCondensateMassKg": 1.0e9},
                "export": {"schemaVersion": 1, "bodyId": "moon-a"},
                "caveats": ["Synthetic test passport."]
            }
        });
        let with_passport = build_system_object_information(&system);
        let moon = with_passport.get("moon-a").unwrap();
        assert_eq!(moon.classification.as_deref(), Some("icy-moon"));
        assert!(moon.sections.composition.contains_key("solidComposition"));
        assert!(moon.sections.interior.contains_key("structure"));
        assert!(moon.sections.interior.contains_key("planetaryGenerationExport"));
        assert!(moon.sections.atmosphere.contains_key("atmosphere"));
        assert!(moon.sections.atmosphere.contains_key("atmosphereRegime"));
        assert!(moon.sections.atmosphere.contains_key("surfacePressurePa"));
        assert!(moon.sections.atmosphere.contains_key("atmosphericMassKg"));
        assert!(moon.sections.atmosphere.contains_key("atmosphericScaleHeightM"));
        assert!(moon.sections.atmosphere.contains_key("meanMolecularMassKg"));
        assert!(moon.sections.atmosphere.contains_key("cloudCondensation"));
        assert!(moon.sections.thermal.contains_key("thermal"));
        assert!(moon.caveats.iter().any(|item| item == "Synthetic test passport."));
        assert!(!moon.caveats.iter().any(|item| item.contains("only populated when a dedicated satellite model")));
    }
}
