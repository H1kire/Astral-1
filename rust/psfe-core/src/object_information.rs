//! Precomputed, queryable information passports for every resolved celestial object.
//! Statistical small-body populations remain collective records, never per-particle passports.

use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum PassportObjectKind { Cluster, Star, Planet, Satellite }

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PassportField {
    pub value: Value,
    /// calculated, modelled, estimated, observed, or imported
    pub status: String,
    pub source: String,
    pub note: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PassportSections {
    pub physical: BTreeMap<String, PassportField>,
    pub composition: BTreeMap<String, PassportField>,
    pub interior: BTreeMap<String, PassportField>,
    pub atmosphere: BTreeMap<String, PassportField>,
    pub thermal: BTreeMap<String, PassportField>,
    pub rotation: BTreeMap<String, PassportField>,
    pub orbit: BTreeMap<String, PassportField>,
    pub magnetic: BTreeMap<String, PassportField>,
    pub evolution: BTreeMap<String, PassportField>,
    pub environment: BTreeMap<String, PassportField>,
    pub populations: BTreeMap<String, PassportField>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ObjectPassport {
    pub schema_version: u32,
    pub object_id: String,
    pub parent_id: Option<String>,
    pub kind: PassportObjectKind,
    pub display_name: String,
    pub classification: Option<String>,
    pub sections: PassportSections,
    pub caveats: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PassportCatalog {
    pub schema_version: u32,
    pub system_id: String,
    pub passports: Vec<ObjectPassport>,
    pub small_body_populations: Vec<Value>,
}

impl PassportCatalog {
    pub fn get(&self, object_id: &str) -> Option<&ObjectPassport> {
        self.passports.iter().find(|passport| passport.object_id == object_id)
    }
    pub fn by_kind(&self, kind: PassportObjectKind) -> impl Iterator<Item = &ObjectPassport> {
        self.passports.iter().filter(move |passport| passport.kind == kind)
    }
}

fn put(map: &mut BTreeMap<String, PassportField>, key: &str, value: Value, status: &str, source: &str) {
    map.insert(key.to_string(), PassportField {
        value, status: status.to_string(), source: source.to_string(), note: None,
    });
}
fn optional_number(map: &mut BTreeMap<String, PassportField>, key: &str, value: Option<f64>, source: &str) {
    if let Some(value) = value.filter(|v| v.is_finite()) {
        put(map, key, serde_json::json!(value), "calculated", source);
    }
}
fn copy_object_fields(target: &mut BTreeMap<String, PassportField>, source: &Value, keys: &[&str], origin: &str) {
    if let Some(object) = source.as_object() {
        for key in keys {
            if let Some(value) = object.get(*key).filter(|v| !v.is_null()) {
                put(target, key, value.clone(), "modelled", origin);
            }
        }
    }
}

/// Build the complete resolved-object passport index once after system formation.
/// Expensive physics is not run here: this only indexes values already produced by PSFE.
pub fn build_system_passport_catalog(system: &crate::stellar_population::PopulationSystemRecord) -> PassportCatalog {
    let mut passports = Vec::with_capacity(1 + system.planets.len() + system.satellite_count);
    let mut star = ObjectPassport {
        schema_version: 1, object_id: system.star_id.clone(), parent_id: None,
        kind: PassportObjectKind::Star, display_name: system.star_id.clone(),
        classification: Some(system.spectral_class.clone()), sections: PassportSections::default(),
        caveats: Vec::new(),
    };
    for (key, value) in [
        ("massSolar", system.stellar_mass_solar), ("radiusSolar", system.stellar_radius_solar),
        ("luminositySolar", system.stellar_luminosity_solar), ("effectiveTemperatureK", system.effective_temperature_k),
        ("metallicityDex", system.metallicity_dex),
    ] { put(&mut star.sections.physical, key, serde_json::json!(value), "calculated", "stellar-population pipeline"); }
    for (key, value) in [("diskMassSolar", system.disk_mass_solar), ("diskInnerRadiusAu", system.disk_inner_radius_au), ("diskOuterRadiusAu", system.disk_outer_radius_au), ("diskLifetimeMyr", system.disk_lifetime_myr)] {
        put(&mut star.sections.environment, key, serde_json::json!(value), "calculated", "circumstellar disk model");
    }
    put(&mut star.sections.evolution, "stellarEvolution", system.stellar_evolution.clone().unwrap_or(Value::Null),
        if system.stellar_evolution.is_some() { "modelled" } else { "unknown" }, "stellar evolution pipeline");
    if system.stellar_evolution.is_none() { star.caveats.push("Detailed stellar-evolution state was not supplied by this run.".into()); }
    passports.push(star);

    let mut small_body_populations = Vec::new();
    if let Some(population) = &system.small_body_population {
        small_body_populations.push(serde_json::json!({
            "ownerId": system.star_id, "scope": "circumstellar",
            "population": population
        }));
    }

    for planet in &system.planets {
        let mut p = ObjectPassport {
            schema_version: 1, object_id: planet.id.clone(), parent_id: Some(system.star_id.clone()),
            kind: PassportObjectKind::Planet, display_name: planet.id.clone(),
            classification: None, sections: PassportSections::default(), caveats: Vec::new(),
        };
        optional_number(&mut p.sections.physical, "massKg", Some(planet.mass_kg), "planet formation pipeline");
        optional_number(&mut p.sections.physical, "radiusM", Some(planet.radius_m), "planet formation pipeline");
        optional_number(&mut p.sections.physical, "bulkDensityKgM3", planet.bulk_density_kg_m3, "planet formation pipeline");
        optional_number(&mut p.sections.orbit, "semiMajorAxisM", planet.semi_major_axis_m, "orbital solution");
        optional_number(&mut p.sections.orbit, "eccentricity", planet.eccentricity, "orbital solution");
        optional_number(&mut p.sections.orbit, "inclinationRad", planet.inclination_rad, "orbital solution");
        copy_object_fields(&mut p.sections.composition, &planet.game_data, &["composition", "bulkComposition", "elementalAbundances", "volatileInventory"], "planet game data");
        copy_object_fields(&mut p.sections.interior, &planet.game_data, &["interior", "interiorLayers", "core", "mantle", "crust"], "planet game data");
        copy_object_fields(&mut p.sections.atmosphere, &planet.game_data, &["atmosphere", "atmosphericComposition", "surfacePressurePa", "meanMolecularWeight"], "planet game data");
        copy_object_fields(&mut p.sections.thermal, &planet.game_data, &["temperatureK", "equilibriumTemperatureK", "surfaceTemperatureK", "greenhouseEffect"], "planet game data");
        copy_object_fields(&mut p.sections.rotation, &planet.game_data, &["rotationPeriodSeconds", "obliquityRad", "axialTiltRad"], "planet game data");
        copy_object_fields(&mut p.sections.magnetic, &planet.game_data, &["magneticFieldTesla", "magnetosphere"], "planet game data");
        copy_object_fields(&mut p.sections.evolution, &planet.game_data, &["formationHistory", "evolution", "ageSeconds"], "planet game data");
        copy_object_fields(&mut p.sections.environment, &planet.game_data, &["hillRadiusM", "sphereOfInfluenceM", "habitableZoneStatus"], "planet game data");
        copy_object_fields(&mut p.sections.populations, &planet.game_data, &["circumplanetarySmallBodyPopulation", "rings", "ringSystem"], "planet game data");
        if p.sections.composition.is_empty() { p.caveats.push("Detailed bulk/elemental composition is not yet present in the source planet record.".into()); }
        if p.sections.atmosphere.is_empty() { p.caveats.push("Atmosphere is not resolved in the source record; absence of data does not mean airless.".into()); }
        if let Some(pop) = planet.game_data.get("circumplanetarySmallBodyPopulation").filter(|v| !v.is_null()) {
            small_body_populations.push(serde_json::json!({"ownerId":planet.id,"scope":"circumplanetary","population":pop}));
        }
        passports.push(p);

        for moon in &planet.satellites {
            let mut m = ObjectPassport {
                schema_version: 1, object_id: moon.id.clone(), parent_id: Some(planet.id.clone()),
                kind: PassportObjectKind::Satellite, display_name: moon.id.clone(),
                classification: moon.origin.clone(), sections: PassportSections::default(), caveats: Vec::new(),
            };
            optional_number(&mut m.sections.physical, "massKg", Some(moon.mass_kg), "satellite formation pipeline");
            optional_number(&mut m.sections.physical, "radiusM", Some(moon.radius_m), "satellite formation pipeline");
            optional_number(&mut m.sections.orbit, "semiMajorAxisM", moon.semi_major_axis_m, "satellite orbit solution");
            optional_number(&mut m.sections.orbit, "eccentricity", moon.eccentricity, "satellite orbit solution");
            optional_number(&mut m.sections.orbit, "inclinationRad", moon.inclination_rad, "satellite orbit solution");
            optional_number(&mut m.sections.orbit, "orbitalPeriodSeconds", moon.orbital_period_seconds, "satellite orbit solution");
            m.caveats.push("Composition, interior and atmosphere are not inferred unless supplied by a dedicated satellite-physics model.".into());
            passports.push(m);
        }
    }

    PassportCatalog { schema_version: 1, system_id: system.star_id.clone(), passports, small_body_populations }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stellar_population::{PlanetRecord, PopulationSystemRecord, SatelliteRecord};
    #[test]
    fn catalog_indexes_star_planets_and_satellites_without_individual_small_body_passports() {
        let system = PopulationSystemRecord {
            ordinal: 1, star_id: "star-a".into(), seed: "seed".into(), status: "complete".into(),
            error: None, spectral_class: "G2V".into(), stellar_mass_solar: 1.0,
            stellar_radius_solar: 1.0, stellar_luminosity_solar: 1.0, effective_temperature_k: 5772.0,
            metallicity_dex: 0.0, disk_mass_solar: 0.02, disk_inner_radius_au: 0.1,
            disk_outer_radius_au: 100.0, disk_lifetime_myr: 4.0, planet_count: 1, satellite_count: 1,
            planets: vec![PlanetRecord {
                id: "planet-a".into(), mass_kg: 5.97e24, radius_m: 6.37e6,
                semi_major_axis_m: Some(1.496e11), eccentricity: Some(0.0167), inclination_rad: Some(0.0),
                bulk_density_kg_m3: Some(5514.0), game_data: serde_json::json!({"atmosphere":{"pressurePa":101325.0},"composition":{"iron":0.32}}),
                satellite_count: 1, satellites: vec![SatelliteRecord {
                    id: "moon-a".into(), mass_kg: 7.35e22, radius_m: 1.737e6,
                    semi_major_axis_m: Some(3.844e8), eccentricity: Some(0.055), inclination_rad: Some(0.0),
                    orbital_period_seconds: Some(2.36e6), origin: Some("giant-impact".into()),
                }],
            }],
            system_wall_time_milliseconds: 1.0, pipeline_wall_time_milliseconds: 1.0,
            stage_wall_time_milliseconds: 1.0, stellar_evolution: None, satellite_systems: None,
            circumplanetary_material_ledger: None, small_body_population: None, passport_catalog: None, completed: true,
        };
        let catalog = build_system_passport_catalog(&system);
        assert_eq!(catalog.passports.len(), 3);
        assert!(catalog.get("star-a").is_some());
        assert!(catalog.get("planet-a").unwrap().sections.atmosphere.contains_key("atmosphere"));
        assert!(catalog.get("moon-a").is_some());
        assert!(catalog.small_body_populations.is_empty());
        assert_eq!(catalog.by_kind(PassportObjectKind::Planet).count(), 1);
    }
}
