use psfe_core::molecular_cloud_complex::{generate_molecular_cloud_complex,MolecularCloudComplexConfig};
use psfe_core::molecular_cloud_hydrodynamics::{evolve_molecular_cloud_complex_hydrodynamics,MolecularCloudHydrodynamicsInput};
use psfe_core::stellar_population::{generate_stellar_population_systems_with_gas_parameters,PopulationBatchConfig,PopulationScenario};
use serde_json::{json,Value};
use std::collections::BTreeMap;

fn quantile(v:&mut [f64],q:f64)->f64 { if v.is_empty(){return 0.0;} v.sort_by(f64::total_cmp); v[((v.len()-1) as f64*q).round() as usize] }

#[test]
fn generate_ten_cloud_complex_and_component_population() {
    let index=std::env::var("PSFE_CLOUD_INDEX").ok().and_then(|x|x.parse::<usize>().ok()).unwrap_or(1);
    assert!((1..=10).contains(&index));
    let seed=std::env::var("PSFE_CLOUD_SEED").unwrap_or_else(|_|format!("astral1-ten-cloud-complex-{index}"));
    let runaway_exponent=std::env::var("PSFE_RUNAWAY_EXPONENT").ok().and_then(|x|x.parse::<f64>().ok()).unwrap_or(0.0);
    assert!(runaway_exponent.is_finite()&&runaway_exponent>=0.0);
    let maximum_envelope_ratio=std::env::var("PSFE_MAX_ENVELOPE_TO_CORE_RATIO").ok().and_then(|x|x.parse::<f64>().ok()).unwrap_or(0.1);
    assert!(maximum_envelope_ratio.is_finite()&&maximum_envelope_ratio>0.0);
    let complex=generate_molecular_cloud_complex(&MolecularCloudComplexConfig{
        seed:"astral1-ten-ordinary-cloud-complex-20261227".into(),cloud_count:10,
        cloud_mass_solar:10_000.0,cloud_radius_pc:10.0,cloud_temperature_k:12.0,
        complex_radius_pc:20.0,target_virial_ratio:0.5,integration_duration_myr:5.0,integration_steps:5_000
    }).expect("ten-cloud complex must assemble");
    assert!(complex.audit.relative_energy_error<0.05);
    // The gas complex is evolved once, not redundantly in all ten component jobs.
    let hydrodynamics=if index==1 {
        Some(evolve_molecular_cloud_complex_hydrodynamics(&complex,&MolecularCloudHydrodynamicsInput{
            seed:format!("{seed}-complex-sph"),particles_per_cloud:32,
            duration_seconds:5.0e6*365.25*86400.0,maximum_steps:256,
            target_internal_virial_ratio:0.5,mean_molecular_weight:2.33,
            smoothing_length_factor:1.2,artificial_viscosity_alpha:1.0,
            artificial_viscosity_beta:2.0,gravitational_softening_factor:0.05,
        }).expect("3-D cloud-complex SPH hydrodynamics must complete"))
    } else { None };
    let config=PopulationBatchConfig{
        seed:seed.clone(),scenario:PopulationScenario::MolecularCloud,star_count:0,parallelism:4,
        cluster_half_mass_radius_pc:3.0,mean_metallicity_dex:0.0,metallicity_scatter_dex:0.12,
        virial_ratio:0.5,molecular_cloud_radius_pc:10.0,molecular_cloud_temperature_k:12.0,
        global_star_formation_efficiency:0.002,cloud_mass_solar:10_000.0,nebula_clump_count:6
    };
    let result=generate_stellar_population_systems_with_gas_parameters(&config,runaway_exponent,maximum_envelope_ratio).expect("ordinary cloud PSFE generation must complete");
    assert_eq!(result.generated_star_count,result.completed_system_count+result.incomplete_system_count,
        "every generated star must be accounted for as completed or incomplete");
    let mut classes=BTreeMap::<String,usize>::new();
    let mut envelope=Vec::<f64>::new();
    let mut total_planet_mass=0.0; let mut total_solid=0.0; let mut total_envelope=0.0; let mut total_atmosphere=0.0; let mut total_secondary_atmosphere=0.0; let mut ledger_count=0;
    let mut terrestrial_count=0; let mut terrestrial_with_atmosphere=0; let mut terrestrial_with_secondary=0; let mut earth_mass_range_count=0; let mut earth_mass_range_with_atmosphere=0;
    let mut moon_passports=0; let mut moon_interiors=0; let mut rocky=0; let mut icy=0; let mut moon_atmospheres=0; let mut moon_calibrated_atmospheres=0; let mut planet_atmosphere_calibrations=0; let mut resolved_planet_atmospheres=0; let mut reference_pressure_planets=0; let mut ocean_candidates=0;
    let mut satellite_multiplicity=BTreeMap::<usize,usize>::new();
    let mut satellite_multiplicity_by_planet_class=BTreeMap::<String,BTreeMap<usize,usize>>::new();
    let mut satellite_multiplicity_by_planet_mass_earth=BTreeMap::<String,BTreeMap<usize,usize>>::new();
    let mut satellite_radii_m=Vec::<f64>::new();
    let mut satellite_masses_kg=Vec::<f64>::new();
    let mut minimum_pairwise_hill_spacing=f64::INFINITY;
    let mut pairwise_satellite_pairs=0usize;
    let mut maximum_satellites_per_planet=0usize;
    let mut satellites_below_one_km=0usize;
    for system in &result.systems { for planet in &system.planets {
        *satellite_multiplicity.entry(planet.satellite_count).or_default()+=1;
        maximum_satellites_per_planet=maximum_satellites_per_planet.max(planet.satellite_count);
        let mut orbital_order=planet.satellites.iter().collect::<Vec<_>>();
        orbital_order.sort_by(|a,b|a.semi_major_axis_m.unwrap_or(f64::INFINITY).total_cmp(&b.semi_major_axis_m.unwrap_or(f64::INFINITY)));
        for inner in 0..orbital_order.len() {
            for outer in inner+1..orbital_order.len() {
                let first=orbital_order[inner];
                let second=orbital_order[outer];
                let inner_axis=first.semi_major_axis_m.expect("formed satellite must have a bound semi-major axis");
                let outer_axis=second.semi_major_axis_m.expect("formed satellite must have a bound semi-major axis");
                let mutual_hill=0.5*(inner_axis+outer_axis)
                    *((first.mass_kg+second.mass_kg)/(3.0*planet.mass_kg)).cbrt();
                if mutual_hill>0.0 {
                    minimum_pairwise_hill_spacing=minimum_pairwise_hill_spacing.min(
                        (outer_axis-inner_axis)/mutual_hill);
                    pairwise_satellite_pairs+=1;
                }
            }
        }
        let class=planet.game_data.get("classification").and_then(|x|x.get("classification")).and_then(Value::as_str).unwrap_or("unclassified").to_owned();
        *classes.entry(class.clone()).or_default()+=1;
        *satellite_multiplicity_by_planet_class.entry(class.clone()).or_default()
            .entry(planet.satellite_count).or_default()+=1;
        let planet_mass_earth=planet.mass_kg/5.9722e24;
        let mass_bin=if planet_mass_earth<0.1 {"<0.1"}else if planet_mass_earth<1.0 {"0.1-1"}
            else if planet_mass_earth<10.0 {"1-10"}else if planet_mass_earth<100.0 {"10-100"}
            else if planet_mass_earth<1_000.0 {"100-1000"}else {">=1000"};
        *satellite_multiplicity_by_planet_mass_earth.entry(mass_bin.into()).or_default()
            .entry(planet.satellite_count).or_default()+=1;
        total_planet_mass+=planet.mass_kg;
        let classified_hhe_fraction=planet.game_data.get("classification")
            .and_then(|x|x.get("gasEnvelopeMassFraction")).and_then(Value::as_f64);
        if let Some(a)=planet.game_data.get("atmosphere"){
            if let Some(x)=a.get("solidMassKg").and_then(Value::as_f64){total_solid+=x;}
            let hhe=a.get("gasEnvelopeMassKg").and_then(Value::as_f64).unwrap_or(0.0);
            if let Some(classified_fraction)=classified_hhe_fraction {
                let expected_hhe_fraction=hhe/planet.mass_kg;
                assert!((classified_fraction-expected_hhe_fraction).abs()
                    <= 1.0e-8*expected_hhe_fraction.max(1.0e-12),
                    "Planet {} classification must use H/He envelope mass, not total atmosphere.",
                    planet.id);
                envelope.push(classified_fraction);
            }
            let secondary=a.get("secondaryAtmosphereMassKg").and_then(Value::as_f64).unwrap_or(0.0);
            let atmosphere=a.get("atmosphericMassKg").and_then(Value::as_f64).unwrap_or(hhe+secondary);
            let surface_environment=planet.game_data.get("surfaceEnvironment").expect("planet surface environment");
            let calibration=surface_environment.get("atmosphericCalibration").expect("planet atmosphere calibration");
            planet_atmosphere_calibrations+=1;
            let calibration_pressure=calibration.get("surfacePressurePa").and_then(Value::as_f64).unwrap_or(0.0);
            if calibration.get("pressureBoundaryIsReference").and_then(Value::as_bool)==Some(true) { reference_pressure_planets+=1; }
            if atmosphere>0.0 && calibration_pressure>=1.0 {
                resolved_planet_atmospheres+=1;
                assert!(calibration.get("layers").and_then(Value::as_array).is_some_and(|layers|!layers.is_empty()),
                    "Planet {} must have a calibrated vertical atmosphere when resolved gas pressure is at least 1 Pa.",planet.id);
            } else {
                assert!(calibration.get("layers").and_then(Value::as_array).is_some_and(|layers|layers.is_empty()),
                    "Planet {} below the 1 Pa threshold must not receive a synthetic resolved atmosphere.",planet.id);
            }
            total_envelope+=hhe; total_secondary_atmosphere+=secondary; total_atmosphere+=atmosphere;
            if a.get("solidMassKg").is_some()&&a.get("gasEnvelopeMassKg").is_some(){ledger_count+=1;}
            let terrestrial=matches!(class.as_str(),"rocky"|"super-earth"|"mercury-like"|"ocean-world-candidate"|"icy-world");
            if terrestrial {
                terrestrial_count+=1;
                if atmosphere>0.0 {terrestrial_with_atmosphere+=1;}
                if secondary>0.0 {terrestrial_with_secondary+=1;}
            }
            let mass_earth=planet.mass_kg/5.9722e24;
            if (0.5..=2.0).contains(&mass_earth) {
                earth_mass_range_count+=1;
                if atmosphere>0.0 {earth_mass_range_with_atmosphere+=1;}
            }
        }
        let passports=planet.game_data.get("satellitePassports").and_then(Value::as_object).expect("moon passport map");
        assert_eq!(passports.len(),planet.satellite_count);
        for moon in &planet.satellites {
            satellite_radii_m.push(moon.radius_m);
            satellite_masses_kg.push(moon.mass_kg);
            if moon.radius_m < 1_000.0 { satellites_below_one_km+=1; }
            let p=passports.get(&moon.id).expect("moon passport");
            moon_passports+=1;
            let interior=p.get("interior").expect("moon interior");
            assert!(interior.get("layers").and_then(Value::as_array).is_some_and(|x|!x.is_empty()));
            moon_interiors+=1;
            let structure=p.get("planetaryStructure").expect("moon surface structure");
            if structure.get("archetype").and_then(Value::as_str)==Some("icy"){
                assert!(structure.get("surfaceRegions").and_then(Value::as_array).is_some_and(|x|!x.is_empty())); icy+=1;
                if p.get("iceShell").and_then(|x|x.get("subsurfaceOcean")).and_then(|x|x.get("status")).and_then(Value::as_str)==Some("candidate"){ocean_candidates+=1;}
            }else{assert!(structure.get("crust").is_some_and(|x|!x.is_null()));rocky+=1;}
            if p.get("atmosphereRegime").and_then(Value::as_str)==Some("profiled"){
                assert!(p.get("atmosphereProfile").is_some_and(|x|!x.is_null()));
                let calibration=p.get("atmosphereCalibration").or_else(||p.get("export").and_then(|export|export.get("atmosphereCalibration"))).expect("moon atmosphere calibration");
                assert!(calibration.get("layers").and_then(Value::as_array).is_some_and(|layers|!layers.is_empty()));
                moon_atmospheres+=1;moon_calibrated_atmospheres+=1;
            }
        }
    }}
    assert_eq!(moon_passports,result.total_satellite_count);
    assert_eq!(moon_interiors,result.total_satellite_count);
    assert_eq!(rocky+icy,result.total_satellite_count);
    assert_eq!(satellite_radii_m.len(),result.total_satellite_count);
    assert_eq!(satellite_masses_kg.len(),result.total_satellite_count);
    assert_eq!(satellites_below_one_km,0,
        "sub-kilometre debris must remain in ring/small-body reservoirs, not export as resolved moons");
    let mut satellite_radii= satellite_radii_m.clone();
    let satellite_radius_p10=quantile(&mut satellite_radii,0.1);
    let mut satellite_radii= satellite_radii_m.clone();
    let satellite_radius_median=quantile(&mut satellite_radii,0.5);
    let mut satellite_radii= satellite_radii_m.clone();
    let satellite_radius_p90=quantile(&mut satellite_radii,0.9);
    let mut satellite_masses= satellite_masses_kg.clone();
    let satellite_mass_p10=quantile(&mut satellite_masses,0.1);
    let mut satellite_masses= satellite_masses_kg.clone();
    let satellite_mass_median=quantile(&mut satellite_masses,0.5);
    let mut satellite_masses= satellite_masses_kg.clone();
    let satellite_mass_p90=quantile(&mut satellite_masses,0.9);
    assert!(minimum_pairwise_hill_spacing.is_finite() || pairwise_satellite_pairs==0);

    let mut disk_ratios=Vec::new(); let mut stellar_mass=0.0; let mut disk_mass=0.0; let mut gas_mass=0.0; let mut dust_mass=0.0;
    for s in &result.systems{
        stellar_mass+=s.stellar_mass_solar; disk_mass+=s.disk_mass_solar;
        disk_ratios.push(s.disk_mass_solar/s.stellar_mass_solar);
        let z=10.0_f64.powf(s.metallicity_dex);
        let gd=100.0/z;
        dust_mass+=s.disk_mass_solar/(1.0+gd); gas_mass+=s.disk_mass_solar-s.disk_mass_solar/(1.0+gd);
    }
    let mut e=envelope.clone(); let env_p10=quantile(&mut e,0.1); let mut e=envelope.clone(); let env_med=quantile(&mut e,0.5); let mut e=envelope.clone(); let env_p90=quantile(&mut e,0.9); let env_max=envelope.iter().copied().fold(0.0_f64,f64::max);
    let mut d=disk_ratios.clone(); let disk_p10=quantile(&mut d,0.1); let mut d=disk_ratios.clone(); let disk_med=quantile(&mut d,0.5); let mut d=disk_ratios.clone(); let disk_p90=quantile(&mut d,0.9);
    // Every completed system must expose the stellar-mass XUV calibration that
    // was actually propagated into its planetary and satellite atmosphere snapshots.
    for system in &result.systems {
        if !system.completed { continue; }
        let activity = system.gas_accretion_audit.as_ref()
            .and_then(|audit| audit.get("stellarActivityAudit"))
            .expect("completed systems must include a stellar activity audit");
        let expected = activity.get("estimatedXuvSaturationDurationSeconds")
            .and_then(Value::as_f64)
            .expect("stellar activity audit must include the estimated XUV saturation duration");
        assert!(expected.is_finite() && expected > 0.0);
        assert_eq!(activity.get("matchesStellarMassEstimate").and_then(Value::as_bool), Some(true),
            "system {} must propagate its stellar-mass XUV lifetime to all atmospheres", system.star_id);
        let resolved_count = activity.get("resolvedAtmosphereCount").and_then(Value::as_u64)
            .expect("stellar activity audit must include the resolved atmosphere count");
        if resolved_count > 0 {
            let minimum = activity.get("minimumResolvedXuvSaturationDurationSeconds")
                .and_then(Value::as_f64).expect("minimum resolved XUV lifetime");
            let maximum = activity.get("maximumResolvedXuvSaturationDurationSeconds")
                .and_then(Value::as_f64).expect("maximum resolved XUV lifetime");
            assert!((minimum - expected).abs() <= expected * 1.0e-12);
            assert!((maximum - expected).abs() <= expected * 1.0e-12);
        }
    }
    let gas_accretion_audits=result.systems.iter().filter_map(|system| {
        system.gas_accretion_audit.as_ref().map(|audit| json!({
            "starId":system.star_id,
            "diskLifetimeMyr":system.disk_lifetime_myr,
            "audit":audit
        }))
    }).collect::<Vec<_>>();
    let mut radial_cells=Vec::<f64>::new();
    let mut annular_masses=Vec::<f64>::new();
    let mut satellite_diag=BTreeMap::<String,f64>::new();
    for system in &result.systems {
        let Some(snapshot)=system.satellite_systems.as_ref() else {continue;};
        let Some(parents)=snapshot.get("planets").and_then(Value::as_array) else {continue;};
        for parent in parents {
            let feeding=parent.get("feedingZoneSolidMassKg").and_then(Value::as_f64).unwrap_or(0.0);
            let captured=parent.get("capturedSolidMassKg").and_then(Value::as_f64).unwrap_or(0.0);
            let geometry=parent.get("hillCaptureGeometryFraction").and_then(Value::as_f64).unwrap_or(0.0);
            let drag=parent.get("aerodynamicCaptureFraction").and_then(Value::as_f64).unwrap_or(0.0);
            assert!(geometry.is_finite() && (0.0..=1.0).contains(&geometry));
            assert!(drag.is_finite() && (0.0..=1.0).contains(&drag));
            assert!(captured >= 0.0 && captured <= feeding*geometry*(1.0+1.0e-10),
                "captured solid mass must not exceed the geometrically accessible source mass for {}",
                parent.get("parentId").and_then(Value::as_str).unwrap_or("unknown"));
            let Some(formation)=parent.get("formation").filter(|x|!x.is_null()) else {continue;};
            radial_cells.push(formation.get("radialCellCount").and_then(Value::as_f64).unwrap_or(0.0));
            if let Some(masses)=formation.get("annularSolidMassKg").and_then(Value::as_array) {
                annular_masses.extend(masses.iter().filter_map(Value::as_f64));
            }
            for (key,field) in [
                ("parentSystemsWithFormation","parentMassKg"),
                ("localPeakCount","localPeakCount"),
                ("candidateAnnulusCount","candidateAnnulusCount"),
                ("rejectedByMinimumMassCount","rejectedByMinimumMassCount"),
                ("rejectedByMinimumMassKg","rejectedByMinimumMassKg"),
                ("massInsideRocheLimitKg","massInsideRocheLimitKg"),
                ("annuliExcludedByRocheCount","annuliExcludedByRocheCount"),
                ("massOutsideHillStabilityKg","massOutsideHillStabilityKg"),
                ("annuliExcludedByHillCount","annuliExcludedByHillCount"),
                ("rejectedByHillSpacingCount","rejectedByHillSpacingCount"),
                ("rejectedByHillSpacingMassKg","rejectedByHillSpacingMassKg"),
                ("stableRegionSolidMassKg","stableRegionSolidMassKg"),
                ("ringReservoirMassKg","ringReservoirMassKg"),
                ("formedSatelliteMassKg","formedSatelliteMassKg"),
                ("remainingDiskSolidMassKg","remainingDiskSolidMassKg"),
                ("massConservationErrorKg","massConservationErrorKg")
            ] {
                let value=if key=="parentSystemsWithFormation" {1.0}
                    else {formation.get(field).and_then(Value::as_f64).unwrap_or(0.0)};
                *satellite_diag.entry(key.to_owned()).or_default()+=value;
            }
        }
    }
    let mut cells=radial_cells.clone();
    let cell_min=cells.iter().copied().fold(f64::INFINITY,f64::min);
    let cell_max=cells.iter().copied().fold(0.0_f64,f64::max);
    let cell_median=quantile(&mut cells,0.5);
    let mut annular=annular_masses.clone();
    let annular_p10=quantile(&mut annular,0.1);
    let mut annular=annular_masses.clone();
    let annular_median=quantile(&mut annular,0.5);
    let mut annular=annular_masses.clone();
    let annular_p90=quantile(&mut annular,0.9);
    let annular_max=annular_masses.iter().copied().fold(0.0_f64,f64::max);
    let satellite_formation_diagnostics=json!({
        "parentSystemsWithFormation":satellite_diag.get("parentSystemsWithFormation").copied().unwrap_or(0.0),
        "radialCellCount":{"total":radial_cells.iter().sum::<f64>(),"min":if radial_cells.is_empty(){0.0}else{cell_min},"median":cell_median,"max":cell_max},
        "annularMassDistributionKg":{"sampleCount":annular_masses.len(),"p10":annular_p10,"median":annular_median,"p90":annular_p90,"max":annular_max},
        "localPeakCount":satellite_diag.get("localPeakCount").copied().unwrap_or(0.0),
        "candidateAnnulusCount":satellite_diag.get("candidateAnnulusCount").copied().unwrap_or(0.0),
        "rejectedByMinimumMassCount":satellite_diag.get("rejectedByMinimumMassCount").copied().unwrap_or(0.0),
        "rejectedByMinimumMassKg":satellite_diag.get("rejectedByMinimumMassKg").copied().unwrap_or(0.0),
        "massInsideRocheLimitKg":satellite_diag.get("massInsideRocheLimitKg").copied().unwrap_or(0.0),
        "annuliExcludedByRocheCount":satellite_diag.get("annuliExcludedByRocheCount").copied().unwrap_or(0.0),
        "massOutsideHillStabilityKg":satellite_diag.get("massOutsideHillStabilityKg").copied().unwrap_or(0.0),
        "annuliExcludedByHillCount":satellite_diag.get("annuliExcludedByHillCount").copied().unwrap_or(0.0),
        "rejectedByHillSpacingCount":satellite_diag.get("rejectedByHillSpacingCount").copied().unwrap_or(0.0),
        "rejectedByHillSpacingMassKg":satellite_diag.get("rejectedByHillSpacingMassKg").copied().unwrap_or(0.0),
        "stableRegionSolidMassKg":satellite_diag.get("stableRegionSolidMassKg").copied().unwrap_or(0.0),
        "ringReservoirMassKg":satellite_diag.get("ringReservoirMassKg").copied().unwrap_or(0.0),
        "formedSatelliteMassKg":satellite_diag.get("formedSatelliteMassKg").copied().unwrap_or(0.0),
        "remainingDiskSolidMassKg":satellite_diag.get("remainingDiskSolidMassKg").copied().unwrap_or(0.0),
        "massConservationErrorKg":satellite_diag.get("massConservationErrorKg").copied().unwrap_or(0.0),
        "candidateAnnulusToSatelliteRatio":satellite_diag.get("candidateAnnulusCount").copied().unwrap_or(0.0)
            /result.total_satellite_count.max(1) as f64
    });
    let satellite_system_structure=json!({
        "planetSatelliteMultiplicityCounts":satellite_multiplicity,
        "satelliteMultiplicityByPlanetClass":satellite_multiplicity_by_planet_class,
        "satelliteMultiplicityByPlanetMassEarth":satellite_multiplicity_by_planet_mass_earth,
        "maximumSatellitesPerPlanet":maximum_satellites_per_planet,
        "meanSatellitesPerPlanet":result.total_satellite_count as f64/result.total_planet_count.max(1) as f64,
        "minimumPairwiseMutualHillSpacing":if minimum_pairwise_hill_spacing.is_finite(){minimum_pairwise_hill_spacing}else{0.0},
        "pairwiseSatellitePairsChecked":pairwise_satellite_pairs,
        "satellitesBelowOneKm":satellites_below_one_km,
        "radiusDistributionM":{"sampleCount":satellite_radii_m.len(),"p10":satellite_radius_p10,"median":satellite_radius_median,"p90":satellite_radius_p90,
            "min":if satellite_radii_m.is_empty(){0.0}else{satellite_radii_m.iter().copied().fold(f64::INFINITY,f64::min)},
            "max":satellite_radii_m.iter().copied().fold(0.0_f64,f64::max)},
        "massDistributionKg":{"sampleCount":satellite_masses_kg.len(),"p10":satellite_mass_p10,"median":satellite_mass_median,"p90":satellite_mass_p90,
            "min":if satellite_masses_kg.is_empty(){0.0}else{satellite_masses_kg.iter().copied().fold(f64::INFINITY,f64::min)},
            "max":satellite_masses_kg.iter().copied().fold(0.0_f64,f64::max)}
    });
    let mut satellite_atmosphere_records: Vec<(f64,f64,serde_json::Value)> = Vec::new();
    let mut satellite_moon_count=0usize;
    let mut satellite_moons_with_volatile_inventory=0usize;
    let mut satellite_moons_with_outgassing=0usize;
    let mut satellite_moons_with_retained_atmosphere=0usize;
    let mut satellite_moons_with_escape=0usize;
    let mut total_satellite_volatile_reservoir_kg=0.0;
    let mut total_satellite_outgassed_volatile_mass_kg=0.0;
    let mut total_satellite_escaped_mass_kg=0.0;
    let mut total_satellite_retained_atmosphere_kg=0.0;
    let mut maximum_satellite_surface_pressure_pa=0.0_f64;
    for system in &result.systems {
        for planet in &system.planets {
            if let Some(passports)=planet.game_data.get("satellitePassports").and_then(Value::as_object) {
                for (moon_id,passport) in passports {
                    satellite_moon_count+=1;
                    let atmosphere=passport.get("atmosphere");
                    let atmosphere_mass=atmosphere.and_then(|v|v.get("atmosphericMassKg")).and_then(Value::as_f64).unwrap_or(0.0);
                    let outgassed=atmosphere.and_then(|v|v.get("outgassedVolatileMassKg")).and_then(Value::as_f64).unwrap_or(0.0);
                    let escaped=atmosphere.and_then(|v|v.get("massEscapedKg")).and_then(Value::as_f64).unwrap_or(0.0);
                    let solid_mass=atmosphere.and_then(|v|v.get("solidMassKg")).and_then(Value::as_f64).unwrap_or(0.0);
                    let composition=passport.get("solidComposition");
                    let water_ice=composition.and_then(|v|v.get("waterIce")).and_then(Value::as_f64).unwrap_or(0.0);
                    let carbonaceous=composition.and_then(|v|v.get("carbonaceous")).and_then(Value::as_f64).unwrap_or(0.0);
                    let volatile_fraction=(water_ice+carbonaceous).clamp(0.0,1.0);
                    let volatile_reservoir=solid_mass*volatile_fraction;
                    let surface=passport.get("surfaceEnvironment");
                    let pressure=surface.and_then(|v|v.get("surfacePressurePa")).and_then(Value::as_f64).unwrap_or(0.0);
                    maximum_satellite_surface_pressure_pa=maximum_satellite_surface_pressure_pa.max(pressure);
                    if volatile_fraction>=0.01 && volatile_reservoir>0.0 { satellite_moons_with_volatile_inventory+=1; }
                    if outgassed>0.0 { satellite_moons_with_outgassing+=1; }
                    if atmosphere_mass>0.0 { satellite_moons_with_retained_atmosphere+=1; }
                    if escaped>0.0 { satellite_moons_with_escape+=1; }
                    total_satellite_volatile_reservoir_kg+=volatile_reservoir;
                    total_satellite_outgassed_volatile_mass_kg+=outgassed;
                    total_satellite_escaped_mass_kg+=escaped;
                    total_satellite_retained_atmosphere_kg+=atmosphere_mass;
                    satellite_atmosphere_records.push((atmosphere_mass,volatile_reservoir,json!({
                        "moonId":moon_id,"parentPlanetId":planet.id,"starId":system.star_id,
                        "atmosphericMassKg":atmosphere_mass,"outgassedVolatileMassKg":outgassed,
                        "massEscapedKg":escaped,"solidMassKg":solid_mass,
                        "waterIceMassFraction":water_ice,"carbonaceousMassFraction":carbonaceous,
                        "volatileReservoirMassKg":volatile_reservoir,"surfacePressurePa":pressure,
                        "surfaceEnvironment":surface.cloned().unwrap_or(Value::Null),
                        "atmosphere":atmosphere.cloned().unwrap_or(Value::Null)
                    })));
                }
            }
        }
    }
    assert_eq!(result.total_satellite_count, satellite_radii_m.len(),
        "every generated satellite must contribute to the physical radius audit");
    assert_eq!(satellites_below_one_km, 0,
        "the physical 1 km satellite-radius floor must survive the complete formation pipeline");
    if pairwise_satellite_pairs > 0 {
        assert!(minimum_pairwise_hill_spacing >= 10.0,
            "post-growth satellite orbits must remain at least 10 mutual Hill radii apart; observed {:.3}",
            minimum_pairwise_hill_spacing);
    }
    satellite_atmosphere_records.sort_by(|a,b|b.0.total_cmp(&a.0));
    let top_atmosphere_moons=satellite_atmosphere_records.iter().take(5).map(|x|x.2.clone()).collect::<Vec<_>>();
    satellite_atmosphere_records.sort_by(|a,b|b.1.total_cmp(&a.1));
    let top_volatile_moons=satellite_atmosphere_records.iter().take(5).map(|x|x.2.clone()).collect::<Vec<_>>();
    let satellite_atmosphere_diagnostics=json!({
        "moonCount":satellite_moon_count,
        "moonsWithVolatileInventory":satellite_moons_with_volatile_inventory,
        "moonsWithOutgassing":satellite_moons_with_outgassing,
        "moonsWithRetainedAtmosphere":satellite_moons_with_retained_atmosphere,
        "moonsWithEscapedAtmosphericMass":satellite_moons_with_escape,
        "totalSolidVolatileReservoirKg":total_satellite_volatile_reservoir_kg,
        "totalOutgassedVolatileMassKg":total_satellite_outgassed_volatile_mass_kg,
        "totalEscapedAtmosphericMassKg":total_satellite_escaped_mass_kg,
        "totalRetainedAtmosphereMassKg":total_satellite_retained_atmosphere_kg,
        "retainedToOutgassedMassFraction":if total_satellite_outgassed_volatile_mass_kg>0.0 {total_satellite_retained_atmosphere_kg/total_satellite_outgassed_volatile_mass_kg} else {0.0},
        "maximumSurfacePressurePa":maximum_satellite_surface_pressure_pa,
        "topAtmosphereMoons":top_atmosphere_moons,
        "topVolatileInventoryMoons":top_volatile_moons
    });
    let report=json!({
        "reportType":"ten-cloud-molecular-complex-acceptance","seed":seed,"cloudIndex":index,"runawayAccretionExponent":runaway_exponent,"maximumEnvelopeToCoreMassRatio":maximum_envelope_ratio,
        "complexAudit":complex.audit,"cloudComponent":complex.initial_clouds[index-1],"cloudAudit":result.cloud_audit,
        "population":{"generatedStars":result.generated_star_count,"completedSystems":result.completed_system_count,"incompleteSystems":result.incomplete_system_count,"totalPlanets":result.total_planet_count,"totalSatellites":result.total_satellite_count,"totalRuntimeMs":result.total_wall_time_milliseconds,"parallelism":result.parallelism_used},
        "incompleteSystemDiagnostics":result.systems.iter().filter(|system|!system.completed).map(|system|json!({
            "starId":system.star_id,
            "seed":system.seed,
            "status":system.status,
            "error":system.error,
            "pipelineWallTimeMs":system.pipeline_wall_time_milliseconds,
            "stageWallTimeMs":system.stage_wall_time_milliseconds,
            "hasStellarEvolution":system.stellar_evolution.is_some(),
            "hasSatelliteSystems":system.satellite_systems.is_some(),
            "hasGasAccretionAudit":system.gas_accretion_audit.is_some(),
            "hasSmallBodyPopulation":system.small_body_population.is_some(),
            "planetCount":system.planet_count,
            "satelliteCount":system.satellite_count
        })).collect::<Vec<_>>(),
        "diskMassAudit":{"systemCount":result.systems.len(),"totalStellarMassSolar":stellar_mass,"totalInitialDiskMassSolar":disk_mass,"weightedDiskToStarRatio":disk_mass/stellar_mass,"diskToStarRatioMin":disk_ratios.iter().copied().fold(f64::INFINITY,f64::min),"diskToStarRatioP10":disk_p10,"diskToStarRatioMedian":disk_med,"diskToStarRatioP90":disk_p90,"diskToStarRatioMax":disk_ratios.iter().copied().fold(0.0_f64,f64::max),"initialGasMassSolar":gas_mass,"initialDustMassSolar":dust_mass,"gasToDustMassRatio":gas_mass/dust_mass,"initializerNote":"Solar reference gas/dust ratio is 100:1; metallicity is applied exactly once by the radial disk initializer. This is initial inventory, not post-evolution residual mass."},
        "gasAccretionPopulationAudit":{"starCount":gas_accretion_audits.len(),"systems":gas_accretion_audits},
        "planetEnvelopeAudit":{"classCounts":classes,"planetCount":result.total_planet_count,"planetCountWithMassLedger":ledger_count,"totalPlanetMassKg":total_planet_mass,"totalSolidMassKg":total_solid,"totalGasEnvelopeMassKg":total_envelope,"totalAtmosphereMassKg":total_atmosphere,"totalSecondaryAtmosphereMassKg":total_secondary_atmosphere,"massLedgerResidualKg":total_planet_mass-total_solid-total_atmosphere,"atmosphereBreakdownResidualKg":total_atmosphere-total_envelope-total_secondary_atmosphere,"gasEnvelopeMassFraction":{"sampleCount":envelope.len(),"p10":env_p10,"median":env_med,"p90":env_p90,"max":env_max}},
        "planetAtmosphereCalibrationAudit":{"calibratedPlanetPassports":planet_atmosphere_calibrations,"resolvedPlanetAtmospheres":resolved_planet_atmospheres,"referencePressurePlanetPassports":reference_pressure_planets,"calibratedMoonAtmospheres":moon_calibrated_atmospheres},
        "terrestrialAtmosphereAudit":{"terrestrialClassCount":terrestrial_count,"terrestrialWithAnyAtmosphere":terrestrial_with_atmosphere,"terrestrialWithSecondaryAtmosphere":terrestrial_with_secondary,"earthMassRangeCount":earth_mass_range_count,"earthMassRangeWithAnyAtmosphere":earth_mass_range_with_atmosphere},
        "satelliteAudit":{"total":result.total_satellite_count,"withPassport":moon_passports,"withInterior":moon_interiors,"rockyCrust":rocky,"iceSurface":icy,"withAtmosphere":moon_atmospheres,"withCalibratedAtmosphere":moon_calibrated_atmospheres,"oceanCandidates":ocean_candidates},
        "satelliteSystemStructure":satellite_system_structure,
        "satelliteFormationDiagnostics":satellite_formation_diagnostics,"satelliteAtmosphereDiagnostics":satellite_atmosphere_diagnostics,"hydrodynamics":hydrodynamics,
        "caveats":["Ten ordinary clouds are grouped spatially and their softened centre-of-mass gravity is integrated for 5 Myr.","Each ordinary cloud's PSFE generation remains an independent component run; gravity is not fed back into cloud fragmentation or planetary systems.","The complex hydrodynamics field contains one coarse isothermal 3-D SPH run from component job 1; its output is not yet fed back into the independent stellar-population generator.",
            "The SPH tier includes self-gravity, pressure forces and artificial viscosity, but not sink-particle formation, adaptive refinement, magnetic fields, chemistry or radiative feedback.","Disk and planetary-envelope audits are diagnostic; no formation parameters or classification thresholds are changed."]
    });
    let path=std::env::var_os("PSFE_REPORT_PATH").map(std::path::PathBuf::from).unwrap_or_else(||std::env::temp_dir().join(format!("psfe-complex-cloud-{index}.json")));
    let bytes=serde_json::to_vec(&report).expect("report serialization");
    std::fs::write(&path,&bytes).unwrap_or_else(|e|panic!("report write failed: {e}"));
    println!("PSFE_COMPLEX_REPORT_FILE={}",path.display());
    println!("PSFE_COMPLEX_REPORT_SUMMARY cloud={} stars={} planets={} moons={} bytes={}",index,result.generated_star_count,result.total_planet_count,result.total_satellite_count,bytes.len());
}
