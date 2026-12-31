//! Reduced-order circumplanetary supply and optimistic system-wide satellite capacity.
//! The CPD model allocates each circumstellar annulus once across overlapping
//! feeding zones, then applies explicit Hill-flow/Stokes capture closures.
use serde::{Deserialize, Serialize};

const G: f64 = 6.67430e-11;
const KB: f64 = 1.380649e-23;
const MP: f64 = 1.67262192369e-27;
const SQRT_TWO_PI: f64 = 2.5066282746310002;

fn positive(v: f64, name: &str) -> Result<(), String> {
    if !v.is_finite() || v <= 0.0 { return Err(format!("{name} must be finite and positive.")); }
    Ok(())
}
fn non_negative(v: f64, name: &str) -> Result<(), String> {
    if !v.is_finite() || v < 0.0 { return Err(format!("{name} must be finite and non-negative.")); }
    Ok(())
}
fn annular_mass(sigma: f64, inner: f64, outer: f64) -> f64 {
    if outer <= inner { 0.0 } else { std::f64::consts::PI * sigma * (outer * outer - inner * inner) }
}
fn nearest_cell(edges: &[f64], radius: f64) -> usize {
    if radius <= edges[0] { return 0; }
    if radius >= edges[edges.len()-1] { return edges.len()-2; }
    let mut low=0usize; let mut high=edges.len()-1;
    while low+1<high { let mid=(low+high)/2; if edges[mid] <= radius { low=mid; } else { high=mid; } }
    low
}
fn aerodynamic_capture_efficiency(stokes: f64) -> f64 {
    if stokes <= 0.0 { 0.0 } else { (4.0*stokes/(1.0+stokes).powi(2)).min(1.0) }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CircumplanetaryParent {
    pub id: String, pub mass_kg: f64, pub radius_m: f64, pub semi_major_axis_m: f64,
    pub eccentricity: f64, pub satellite_bulk_density_kg_m3: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CircumplanetaryFormationInput {
    pub stellar_mass_kg: f64, pub mean_molecular_weight: Option<f64>,
    pub feeding_zone_hill_radii: Option<f64>, pub radial_edges_m: Vec<f64>,
    pub gas_surface_density_kg_m2: Vec<f64>, pub dust_surface_density_kg_m2: Vec<f64>,
    pub temperature_k: Vec<f64>, pub dust_stokes_number: Vec<f64>,
    pub water_snow_line_radius_m: Option<f64>, pub planets: Vec<CircumplanetaryParent>,
    pub disk_lifetime_seconds: f64, pub minimum_satellite_mass_kg: Option<f64>,
    pub solid_capture_efficiency: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CircumplanetaryPlanetResult {
    pub parent_id: String, pub status: String, pub feeding_zone_gas_mass_kg: f64,
    pub feeding_zone_solid_mass_kg: f64, pub mean_incoming_stokes_number: f64,
    pub hill_capture_geometry_fraction: f64, pub bondi_radius_m: f64, pub effective_capture_radius_m: f64,
    pub capture_regime: String, pub aerodynamic_capture_fraction: f64,
    pub captured_gas_mass_kg: f64, pub captured_solid_mass_kg: f64,
    pub circularized_solid_mass_kg: f64, pub uncircularized_solid_mass_kg: f64,
    pub satellite_count: usize, pub satellites: Vec<crate::satellite_formation::FormedSatellite>,
    pub formation: Option<crate::satellite_formation::SatelliteFormationSnapshot>,
    pub assumptions: Vec<String>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CircumplanetaryFormationResult {
    pub status: String,
    pub initial_circumstellar_gas_mass_kg: f64,
    pub remaining_circumstellar_gas_mass_kg: f64,
    pub total_captured_gas_mass_kg: f64,
    pub gas_mass_conservation_error_kg: f64,
    pub initial_circumstellar_solid_mass_kg: f64,
    pub remaining_circumstellar_solid_mass_kg: f64,
    pub total_captured_solid_mass_kg: f64,
    pub solid_mass_conservation_error_kg: f64,
    pub remaining_gas_surface_density_kg_m2: Vec<f64>,
    pub remaining_dust_surface_density_kg_m2: Vec<f64>,
    pub total_feeding_zone_solid_mass_kg: f64,
    pub total_satellite_mass_kg: f64,
    pub satellite_count: usize,
    pub planets: Vec<CircumplanetaryPlanetResult>,
    pub caveats: Vec<String>,
}

struct ParentWork {
    parent: CircumplanetaryParent, hill: f64, bondi_radius: f64, capture_radius: f64,
    zone_inner: f64, zone_outer: f64,
    gas_mass: f64, solid_mass: f64, stokes_mass: f64,
    gas_mass_by_cell: Vec<f64>, solid_mass_by_cell: Vec<f64>,
}
fn angular_momentum_profile(parent_mass: f64, impact_radius: f64, inner: f64, outer: f64,
    solid_mass: f64, omega: f64, source_radial_cells: usize) -> (Vec<f64>, Vec<f64>, f64) {
    // Adaptive-FD source sampling scales with the resolved circumstellar-disk
    // grid. The 4096-sample floor preserves baseline smoothness, while every
    // additional source annulus contributes 64 deterministic impact samples.
    // There is deliberately no fixed upper sample or radial-cell ceiling.
    let sample_count = source_radial_cells.saturating_mul(64).max(4096);
    let portion = solid_mass / sample_count as f64;
    let mut radii = Vec::with_capacity(sample_count);
    for sample in 0..sample_count {
        let impact = impact_radius * (((sample as f64 + 0.5) / sample_count as f64).sqrt());
        let specific = omega * impact.powi(2);
        let radius = specific.powi(2) / (G * parent_mass);
        if radius.is_finite() && radius >= inner && radius < outer {
            radii.push(radius);
        }
    }
    radii.sort_by(f64::total_cmp);
    if radii.is_empty() {
        return (vec![inner, outer], vec![0.0], 0.0);
    }

    let minimum = radii[0];
    let maximum = *radii.last().unwrap();
    if maximum <= minimum {
        return (vec![inner, outer], vec![solid_mass / (std::f64::consts::PI
            * (outer.powi(2) - inner.powi(2)))], solid_mass);
    }
    let q1 = radii[radii.len() / 4];
    let q3 = radii[(3 * radii.len()) / 4];
    let interquartile_range = (q3 - q1).max(0.0);
    let fd_width = 2.0 * interquartile_range / (radii.len() as f64).cbrt();
    let fallback_width = (maximum - minimum) / (radii.len() as f64).sqrt();
    let width = if fd_width.is_finite() && fd_width > 0.0 {
        fd_width
    } else {
        fallback_width.max(f64::MIN_POSITIVE)
    };
    let bin_count = (((maximum - minimum) / width).ceil() as usize).max(1);
    let mut edges = Vec::with_capacity(bin_count + 3);
    edges.push(inner);
    if minimum > inner { edges.push(minimum); }
    for bin in 1..bin_count {
        let edge = minimum + (maximum - minimum) * bin as f64 / bin_count as f64;
        if edge > *edges.last().unwrap() && edge < maximum { edges.push(edge); }
    }
    if maximum > *edges.last().unwrap() { edges.push(maximum); }
    if outer > *edges.last().unwrap() { edges.push(outer); }

    let mut masses = vec![0.0; edges.len() - 1];
    for radius in &radii {
        let mut low = 0usize;
        let mut high = edges.len() - 1;
        while low + 1 < high {
            let mid = (low + high) / 2;
            if edges[mid] <= *radius { low = mid; } else { high = mid; }
        }
        masses[low] += portion;
    }
    let circularized = radii.len() as f64 * portion;
    let sigma = masses.iter().enumerate().map(|(index, mass)| {
        mass / (std::f64::consts::PI
            * (edges[index + 1].powi(2) - edges[index].powi(2)))
    }).collect();
    (edges, sigma, circularized)
}

pub fn form_circumplanetary_satellite_systems(i: &CircumplanetaryFormationInput) -> Result<CircumplanetaryFormationResult,String> {
    positive(i.stellar_mass_kg,"stellarMassKg")?; positive(i.disk_lifetime_seconds,"diskLifetimeSeconds")?;
    let mu=i.mean_molecular_weight.unwrap_or(2.34); let feeding=i.feeding_zone_hill_radii.unwrap_or(2.5);
    positive(mu,"meanMolecularWeight")?; positive(feeding,"feedingZoneHillRadii")?;
    if let Some(v)=i.solid_capture_efficiency { if !v.is_finite() || !(0.0..=1.0).contains(&v) {return Err("solidCaptureEfficiency must be between 0 and 1.".into());} }
    let n=i.radial_edges_m.len();
    if n<2 || i.gas_surface_density_kg_m2.len()!=n-1 || i.dust_surface_density_kg_m2.len()!=n-1
        || i.temperature_k.len()!=n-1 || i.dust_stokes_number.len()!=n-1 {
        return Err("Circumstellar disk profiles must match the radial grid.".into());
    }
    for (idx,e) in i.radial_edges_m.iter().enumerate() { positive(*e,&format!("radialEdgesM[{idx}]"))?; if idx>0 && *e<=i.radial_edges_m[idx-1] {return Err("radialEdgesM must be strictly increasing.".into());} }
    for (idx,v) in i.gas_surface_density_kg_m2.iter().enumerate(){non_negative(*v,&format!("gasSurfaceDensityKgM2[{idx}]"))?;}
    for (idx,v) in i.dust_surface_density_kg_m2.iter().enumerate(){non_negative(*v,&format!("dustSurfaceDensityKgM2[{idx}]"))?;}
    for (idx,v) in i.temperature_k.iter().enumerate(){positive(*v,&format!("temperatureK[{idx}]"))?;}
    for (idx,v) in i.dust_stokes_number.iter().enumerate(){non_negative(*v,&format!("dustStokesNumber[{idx}]"))?;}
    let mut parents=Vec::with_capacity(i.planets.len());
    for p in &i.planets {
        if p.id.trim().is_empty(){return Err("Planet IDs must not be empty.".into());}
        positive(p.mass_kg,&format!("{}.massKg",p.id))?; positive(p.radius_m,&format!("{}.radiusM",p.id))?;
        positive(p.semi_major_axis_m,&format!("{}.semiMajorAxisM",p.id))?;
        if !p.eccentricity.is_finite() || !(0.0..1.0).contains(&p.eccentricity){return Err(format!("{}.eccentricity must be in [0, 1).",p.id));}
        let hill=p.semi_major_axis_m*(p.mass_kg/(3.0*i.stellar_mass_kg)).cbrt();
        let cell=nearest_cell(&i.radial_edges_m,p.semi_major_axis_m);
        let omega=(G*i.stellar_mass_kg/p.semi_major_axis_m.powi(3)).sqrt();
        let sound=(KB*i.temperature_k[cell]/(mu*MP)).sqrt();
        let bondi_radius=G*p.mass_kg/sound.powi(2);
        if !bondi_radius.is_finite() || bondi_radius<=0.0 {
            return Err(format!("{}. Bondi radius must be finite and positive.",p.id));
        }
        let capture_radius=hill.min(bondi_radius);
        // Feeding-zone inventory remains Hill-defined, while actual capture is
        // limited by the smaller Bondi/Hill gravitational sphere.
        let half=feeding*hill;
        parents.push(ParentWork{parent:p.clone(),hill,bondi_radius,capture_radius,zone_inner:i.radial_edges_m[0].max(p.semi_major_axis_m-half),
            zone_outer:i.radial_edges_m[n-1].min(p.semi_major_axis_m+half),gas_mass:0.0,solid_mass:0.0,stokes_mass:0.0,
            gas_mass_by_cell:vec![0.0;n-1],solid_mass_by_cell:vec![0.0;n-1]});
    }
    // Each cell's material is partitioned among overlapping feeding zones; it is never duplicated.
    for cell in 0..n-1 {
        let ci=i.radial_edges_m[cell]; let co=i.radial_edges_m[cell+1];
        let cell_area=annular_mass(1.0,ci,co);
        if cell_area<=0.0 {continue;}
        let mut contributors=Vec::new(); let mut total_weight=0.0;
        for (idx,p) in parents.iter().enumerate() {
            let inner=ci.max(p.zone_inner); let outer=co.min(p.zone_outer);
            if outer<=inner {continue;}
            let centre=0.5*(inner+outer);
            let distance=(centre-p.parent.semi_major_axis_m).abs()/(p.hill*feeding).max(1.0);
            let weight=(1.0-distance).max(0.0);
            if weight>0.0 { let overlap=annular_mass(1.0,inner,outer); contributors.push((idx,overlap,weight)); total_weight+=overlap*weight; }
        }
        if total_weight<=0.0 {continue;}
        for (idx,overlap,weight) in contributors {
            // Allocate the source-cell inventory once, in proportion to each
            // parent's overlap area and radial capture weight. Applying the
            // overlap fraction a second time would square partial overlaps and
            // systematically discard circumstellar material before capture.
            let share=(overlap*weight)/cell_area.max(total_weight);
            let gas=annular_mass(i.gas_surface_density_kg_m2[cell],ci,co)*share;
            let dust=annular_mass(i.dust_surface_density_kg_m2[cell],ci,co)*share;
            parents[idx].gas_mass+=gas; parents[idx].solid_mass+=dust;
            parents[idx].stokes_mass+=dust*i.dust_stokes_number[cell];
            parents[idx].gas_mass_by_cell[cell]+=gas;
            parents[idx].solid_mass_by_cell[cell]+=dust;
        }
    }
    let mut systems=Vec::with_capacity(parents.len());
    let mut captured_gas_by_cell=vec![0.0;n-1];
    let mut captured_solid_by_cell=vec![0.0;n-1];
    for p in parents {
        let cell=nearest_cell(&i.radial_edges_m,p.parent.semi_major_axis_m);
        let omega=(G*i.stellar_mass_kg/p.parent.semi_major_axis_m.powi(3)).sqrt();
        let sound=(KB*i.temperature_k[cell]/(mu*MP)).sqrt();
        let scale_height=sound/omega;
        let vertical_capture=(p.capture_radius/(SQRT_TWO_PI*scale_height)).min(1.0);
        let radial_capture=(p.capture_radius/p.hill).min(1.0);
        // A Bondi sphere buried inside the physical planet cannot sustain a CPD.
        let geometry=if p.capture_radius>p.parent.radius_m {
            radial_capture*vertical_capture
        } else { 0.0 };
        let mean_stokes=if p.solid_mass>0.0 {p.stokes_mass/p.solid_mass}else{0.0};
        let captured_gas=p.gas_mass*geometry;
        let mut captured_solid=0.0;
        for cell_index in 0..n-1 {
            captured_gas_by_cell[cell_index]+=p.gas_mass_by_cell[cell_index]*geometry;
            // Capture efficiency is nonlinear in Stokes number. Apply it to
            // each source annulus before summing, rather than evaluating the
            // nonlinear law once at a mass-weighted mean Stokes number.
            let local_drag=i.solid_capture_efficiency.unwrap_or_else(||
                aerodynamic_capture_efficiency(i.dust_stokes_number[cell_index]));
            let captured=p.solid_mass_by_cell[cell_index]*geometry*local_drag;
            captured_solid_by_cell[cell_index]+=captured;
            captured_solid+=captured;
        }
        let drag=if p.solid_mass>0.0 && geometry>0.0 {
            captured_solid/(p.solid_mass*geometry)
        } else { 0.0 };
        let satellite_density=p.parent.satellite_bulk_density_kg_m3.unwrap_or_else(||{
            if i.water_snow_line_radius_m.map(|r|p.parent.semi_major_axis_m>r).unwrap_or(false){1800.0}else{3000.0}
        });
        positive(satellite_density,"satelliteBulkDensityKgM3")?;
        let parent_density=p.parent.mass_kg/((4.0/3.0)*std::f64::consts::PI*p.parent.radius_m.powi(3));
        let roche=2.44*p.parent.radius_m*(parent_density/satellite_density).cbrt();
        let stable=0.35*p.hill*(1.0-p.parent.eccentricity);
        // Keep the solids disk down to the planetary surface. The satellite-formation
        // stage itself partitions material inside the fluid Roche limit into the
        // ring reservoir; starting the disk outside Roche silently forced that
        // physically available reservoir to zero for every generated system.
        let inner=1.05*p.parent.radius_m;
        let outer=stable.min(p.hill/3.0);
        let common_assumptions=vec![
            "Bondi radius limits capture for low-mass planets; the Hill radius limits capture for giant planets.".into(),
            "The Bondi/Hill cross-section and bounded Stokes-coupling capture are reduced-order closures, not resolved CPD trajectories.".into(),
            "Circularization radii use Hill-shear specific angular momentum.".into(),
            "Long-term moon-moon collisions, resonances, tides and billion-year survival are not integrated by this formation stage.".into()
        ];
        if outer<=inner || captured_solid<=0.0 {
            systems.push(CircumplanetaryPlanetResult{parent_id:p.parent.id,status:if outer>inner{"no-captured-solids"}else{"no-stable-circumplanetary-region"}.into(),
                feeding_zone_gas_mass_kg:p.gas_mass,feeding_zone_solid_mass_kg:p.solid_mass,mean_incoming_stokes_number:mean_stokes,
                hill_capture_geometry_fraction:geometry,bondi_radius_m:p.bondi_radius,effective_capture_radius_m:p.capture_radius,
                 capture_regime:if p.bondi_radius<p.hill{"bondi-limited".into()}else{"hill-limited".into()},
                 aerodynamic_capture_fraction:drag,captured_gas_mass_kg:captured_gas,
                captured_solid_mass_kg:captured_solid,circularized_solid_mass_kg:0.0,uncircularized_solid_mass_kg:captured_solid,
                satellite_count:0,satellites:vec![],formation:None,assumptions:common_assumptions});
            continue;
        }
        let (edges,sigma,circularized)=angular_momentum_profile(p.parent.mass_kg,p.capture_radius,inner,outer,captured_solid,omega,n-1);
        if circularized<=0.0 {
            systems.push(CircumplanetaryPlanetResult{parent_id:p.parent.id,status:"no-circularized-solids".into(),
                feeding_zone_gas_mass_kg:p.gas_mass,feeding_zone_solid_mass_kg:p.solid_mass,mean_incoming_stokes_number:mean_stokes,
                hill_capture_geometry_fraction:geometry,bondi_radius_m:p.bondi_radius,effective_capture_radius_m:p.capture_radius,
                 capture_regime:if p.bondi_radius<p.hill{"bondi-limited".into()}else{"hill-limited".into()},
                 aerodynamic_capture_fraction:drag,captured_gas_mass_kg:captured_gas,
                captured_solid_mass_kg:captured_solid,circularized_solid_mass_kg:0.0,uncircularized_solid_mass_kg:captured_solid,
                satellite_count:0,satellites:vec![],formation:None,assumptions:common_assumptions});
            continue;
        }
        let formation=crate::satellite_formation::form_satellites_from_circumplanetary_disk(&crate::satellite_formation::SatelliteDiskInput{
            id:p.parent.id.clone(),parent_mass_kg:p.parent.mass_kg,parent_radius_m:p.parent.radius_m,
            parent_semi_major_axis_m:p.parent.semi_major_axis_m,stellar_mass_kg:i.stellar_mass_kg,
            satellite_bulk_density_kg_m3:satellite_density,radial_edges_m:edges,solid_surface_density_kg_m2:sigma,
            disk_lifetime_seconds:i.disk_lifetime_seconds,evolution_duration_seconds:i.disk_lifetime_seconds,
            satellite_accretion_efficiency:Some(0.35),minimum_satellite_mass_kg:i.minimum_satellite_mass_kg,
            // Start at 12 mutual Hill radii to leave accretion headroom.
            // The 2D solid-growth stage enforces a hard post-growth floor of 10.
            // This is an orbital-stability condition, not a moon-count ceiling.
            mutual_hill_spacing_factor:Some(12.0),migration_timescale_seconds:None
        })?;
        let count=formation.satellites.len();
        systems.push(CircumplanetaryPlanetResult{parent_id:p.parent.id,status:if count>0{"modeled"}else{"no-captured-solids"}.into(),
            feeding_zone_gas_mass_kg:p.gas_mass,feeding_zone_solid_mass_kg:p.solid_mass,mean_incoming_stokes_number:mean_stokes,
            hill_capture_geometry_fraction:geometry,bondi_radius_m:p.bondi_radius,effective_capture_radius_m:p.capture_radius,
                 capture_regime:if p.bondi_radius<p.hill{"bondi-limited".into()}else{"hill-limited".into()},
                 aerodynamic_capture_fraction:drag,captured_gas_mass_kg:captured_gas,
            captured_solid_mass_kg:captured_solid,circularized_solid_mass_kg:circularized,
            uncircularized_solid_mass_kg:captured_solid-circularized,satellite_count:count,
            satellites:formation.satellites.clone(),formation:Some(formation),assumptions:common_assumptions});
    }
    let feeding_mass: f64=systems.iter().map(|p|p.feeding_zone_solid_mass_kg).sum();
    let captured_mass: f64=systems.iter().map(|p|p.captured_solid_mass_kg).sum();
    let captured_gas_mass: f64=systems.iter().map(|p|p.captured_gas_mass_kg).sum();
    let satellite_mass: f64=systems.iter().flat_map(|p|p.satellites.iter()).map(|s|s.mass_kg).sum();
    let count=systems.iter().map(|p|p.satellite_count).sum();
    let initial_gas_mass: f64=(0..n-1).map(|cell|annular_mass(i.gas_surface_density_kg_m2[cell],i.radial_edges_m[cell],i.radial_edges_m[cell+1])).sum();
    let initial_solid_mass: f64=(0..n-1).map(|cell|annular_mass(i.dust_surface_density_kg_m2[cell],i.radial_edges_m[cell],i.radial_edges_m[cell+1])).sum();
    let mut remaining_gas=i.gas_surface_density_kg_m2.clone();
    let mut remaining_dust=i.dust_surface_density_kg_m2.clone();
    for cell in 0..n-1 {
        let area=annular_mass(1.0,i.radial_edges_m[cell],i.radial_edges_m[cell+1]);
        if area<=0.0 {continue;}
        let gas_left=i.gas_surface_density_kg_m2[cell]-captured_gas_by_cell[cell]/area;
        let dust_left=i.dust_surface_density_kg_m2[cell]-captured_solid_by_cell[cell]/area;
        let tolerance=1.0e-12*i.gas_surface_density_kg_m2[cell].max(i.dust_surface_density_kg_m2[cell]).max(1.0);
        if gas_left < -tolerance || dust_left < -tolerance {
            return Err(format!("Circumplanetary capture overdraws circumstellar disk cell {cell}."));
        }
        remaining_gas[cell]=gas_left.max(0.0);
        remaining_dust[cell]=dust_left.max(0.0);
    }
    let remaining_gas_mass: f64=(0..n-1).map(|cell|annular_mass(remaining_gas[cell],i.radial_edges_m[cell],i.radial_edges_m[cell+1])).sum();
    let remaining_solid_mass: f64=(0..n-1).map(|cell|annular_mass(remaining_dust[cell],i.radial_edges_m[cell],i.radial_edges_m[cell+1])).sum();
    let gas_residual=initial_gas_mass-remaining_gas_mass-captured_gas_mass;
    let solid_residual=initial_solid_mass-remaining_solid_mass-captured_mass;
    if gas_residual.abs()/initial_gas_mass.max(1.0)>1.0e-10
        || solid_residual.abs()/initial_solid_mass.max(1.0)>1.0e-10 {
        return Err(format!("Circumplanetary disk-transfer ledger failed: gas={:.6e}, solids={:.6e}.",
            gas_residual/initial_gas_mass.max(1.0),solid_residual/initial_solid_mass.max(1.0)));
    }
    Ok(CircumplanetaryFormationResult{status:"reduced-order-formation-not-long-term-survival".into(),
        initial_circumstellar_gas_mass_kg:initial_gas_mass,
        remaining_circumstellar_gas_mass_kg:remaining_gas_mass,
        total_captured_gas_mass_kg:captured_gas_mass,
        gas_mass_conservation_error_kg:gas_residual,
        initial_circumstellar_solid_mass_kg:initial_solid_mass,
        remaining_circumstellar_solid_mass_kg:remaining_solid_mass,
        total_captured_solid_mass_kg:captured_mass,
        solid_mass_conservation_error_kg:solid_residual,
        remaining_gas_surface_density_kg_m2:remaining_gas,
        remaining_dust_surface_density_kg_m2:remaining_dust,
        total_feeding_zone_solid_mass_kg:feeding_mass,total_satellite_mass_kg:satellite_mass,
        satellite_count:count,planets:systems,
        caveats:vec![
            "Only residual circumstellar gas and solids in the supplied snapshot are available; previously accreted material is excluded.".into(),
            "The Hill-cross-section and drag closures are approximate and do not resolve pebble trajectories, CPD viscosity or fragmentation.".into(),
            "Satellite formation uses a deterministic 1D annular oligarchic proxy, not a resolved hydrodynamic or moonlet-collision calculation.".into()
        ]})
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteCapacityPlanetInput { pub id:String,pub mass_kg:f64,pub radius_m:f64,pub semi_major_axis_m:f64,pub eccentricity:f64 }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteCapacityInput {
    pub stellar_mass_kg:f64,pub satellite_bulk_density_kg_m3:f64,pub radial_edges_m:Vec<f64>,
    pub residual_dust_surface_density_kg_m2:Vec<f64>,pub planets:Vec<SatelliteCapacityPlanetInput>,
    pub feeding_zone_hill_radii:Option<f64>,pub mutual_hill_spacing_factor:Option<f64>,
    pub minimum_satellite_masses_kg:Option<Vec<f64>>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteCapacityPacking {
    pub minimum_satellite_mass_kg:f64,pub mass_budget_count:usize,pub orbital_packing_count:usize,pub maximum_count:usize,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct PlanetSatelliteCapacity {
    pub planet_id:String,pub hill_radius_m:f64,pub fluid_roche_limit_m:f64,pub stable_outer_radius_m:f64,
    pub feeding_zone_inner_radius_m:f64,pub feeding_zone_outer_radius_m:f64,
    pub optimistic_local_solid_reservoir_kg:f64,pub stable_orbital_width_m:f64,
    pub packing_capacity_by_threshold:Vec<SatelliteCapacityPacking>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteCapacityThresholdResult {
    pub minimum_satellite_mass_kg:f64,pub minimum_satellite_radius_m:f64,
    pub per_planet_counts:std::collections::BTreeMap<String,usize>,pub system_maximum_count:usize,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SatelliteSystemCapacityResult {
    pub status:String,pub residual_disk_solid_mass_kg:f64,pub allocated_feeding_zone_solid_mass_kg:f64,
    pub unallocated_residual_solid_mass_kg:f64,pub planets:Vec<PlanetSatelliteCapacity>,
    pub thresholds:Vec<SatelliteCapacityThresholdResult>,pub assumptions:Vec<String>,
}
fn orbital_packing_count(inner:f64,outer:f64,parent_mass:f64,satellite_mass:f64,spacing:f64)->usize{
    if outer<=inner{return 0;}
    let ratio=(2.0*satellite_mass/(3.0*parent_mass)).cbrt();
    let half=0.5*spacing*ratio;
    if half>=1.0{return 1;}
    let radial=(1.0+half)/(1.0-half);
    if radial<=1.0{return 1;}
    ((outer/inner).ln()/(radial.ln())).floor().max(0.0) as usize+1
}
pub fn estimate_satellite_system_capacity(i:&SatelliteCapacityInput)->Result<SatelliteSystemCapacityResult,String>{
    positive(i.stellar_mass_kg,"stellarMassKg")?;positive(i.satellite_bulk_density_kg_m3,"satelliteBulkDensityKgM3")?;
    let feeding=i.feeding_zone_hill_radii.unwrap_or(2.5);let spacing=i.mutual_hill_spacing_factor.unwrap_or(10.0);
    positive(feeding,"feedingZoneHillRadii")?;positive(spacing,"mutualHillSpacingFactor")?;
    if i.radial_edges_m.len()<2 || i.residual_dust_surface_density_kg_m2.len()!=i.radial_edges_m.len()-1{
        return Err("Radial edges must contain exactly one more value than dust surface-density cells.".into());
    }
    for (idx,e) in i.radial_edges_m.iter().enumerate(){positive(*e,&format!("radialEdgesM[{idx}]"))?;if idx>0&&*e<=i.radial_edges_m[idx-1]{return Err("radialEdgesM must be strictly increasing.".into());}}
    for (idx,s) in i.residual_dust_surface_density_kg_m2.iter().enumerate(){non_negative(*s,&format!("residualDustSurfaceDensityKgM2[{idx}]"))?;}
    let thresholds=i.minimum_satellite_masses_kg.clone().unwrap_or_else(||vec![1e16,1e18,1e20,1e22]);
    if thresholds.is_empty(){return Err("At least one satellite mass threshold is required.".into());}
    for (idx,m) in thresholds.iter().enumerate(){positive(*m,&format!("minimumSatelliteMassesKg[{idx}]"))?;if thresholds[..idx].contains(m){return Err("Satellite mass thresholds must be unique.".into());}}
    let mut geometry=Vec::new();
    for p in &i.planets{
        if p.id.trim().is_empty(){return Err("Planet IDs must not be empty.".into());}
        positive(p.mass_kg,&format!("{}.massKg",p.id))?;positive(p.radius_m,&format!("{}.radiusM",p.id))?;positive(p.semi_major_axis_m,&format!("{}.semiMajorAxisM",p.id))?;
        if !p.eccentricity.is_finite()||!(0.0..1.0).contains(&p.eccentricity){return Err(format!("{}.eccentricity must be in [0, 1).",p.id));}
        let hill=p.semi_major_axis_m*(p.mass_kg/(3.0*i.stellar_mass_kg)).cbrt();
        let density=p.mass_kg/((4.0/3.0)*std::f64::consts::PI*p.radius_m.powi(3));
        let roche=2.44*p.radius_m*(density/i.satellite_bulk_density_kg_m3).cbrt();
        let stable=0.4*hill*(1.0-p.eccentricity);
        geometry.push((p.clone(),hill,roche,stable,
            i.radial_edges_m[0].max(p.semi_major_axis_m-feeding*hill),
            i.radial_edges_m[i.radial_edges_m.len()-1].min(p.semi_major_axis_m+feeding*hill)));
    }
    let mut allocated=vec![0.0;geometry.len()];let mut total_mass=0.0;
    for cell in 0..i.residual_dust_surface_density_kg_m2.len(){
        let inner=i.radial_edges_m[cell];let outer=i.radial_edges_m[cell+1];let sigma=i.residual_dust_surface_density_kg_m2[cell];
        let mass=annular_mass(sigma,inner,outer);total_mass+=mass;if mass==0.0{continue;}
        let weights:Vec<f64>=geometry.iter().map(|g|annular_mass(sigma,inner.max(g.4),outer.min(g.5))).collect();
        let sum:f64=weights.iter().sum();if sum<=0.0{continue;}
        let scale=(mass/sum).min(1.0);
        for idx in 0..weights.len(){allocated[idx]+=weights[idx]*scale;}
    }
    let mut planets=Vec::new();
    for (idx,g) in geometry.iter().enumerate(){
        let p=&g.0;let stable_inner=p.radius_m.max(g.2);let width=(g.3-stable_inner).max(0.0);
        let mut packing=Vec::new();
        for m in &thresholds{
            let budget=(allocated[idx]/(*m)).floor().max(0.0) as usize;
            let orbital=orbital_packing_count(stable_inner,g.3,p.mass_kg,*m,spacing);
            packing.push(SatelliteCapacityPacking{minimum_satellite_mass_kg:*m,mass_budget_count:budget,
                orbital_packing_count:orbital,maximum_count:budget.min(orbital)});
        }
        planets.push(PlanetSatelliteCapacity{planet_id:p.id.clone(),hill_radius_m:g.1,fluid_roche_limit_m:g.2,
            stable_outer_radius_m:g.3,feeding_zone_inner_radius_m:g.4,feeding_zone_outer_radius_m:g.5,
            optimistic_local_solid_reservoir_kg:allocated[idx],stable_orbital_width_m:width,packing_capacity_by_threshold:packing});
    }
    let mut threshold_results=Vec::new();
    for (tidx,m) in thresholds.iter().enumerate(){
        let mut counts=std::collections::BTreeMap::new();let mut sum=0usize;
        for p in &planets{let c=p.packing_capacity_by_threshold[tidx].maximum_count;counts.insert(p.planet_id.clone(),c);sum+=c;}
        threshold_results.push(SatelliteCapacityThresholdResult{minimum_satellite_mass_kg:*m,
            minimum_satellite_radius_m:(3.0*(*m)/(4.0*std::f64::consts::PI*i.satellite_bulk_density_kg_m3)).cbrt(),
            per_planet_counts:counts,system_maximum_count:sum});
    }
    let allocated_total:f64=allocated.iter().sum();
    Ok(SatelliteSystemCapacityResult{status:"upper-bound-only".into(),residual_disk_solid_mass_kg:total_mass,
        allocated_feeding_zone_solid_mass_kg:allocated_total,unallocated_residual_solid_mass_kg:(total_mass-allocated_total).max(0.0),
        planets,thresholds:threshold_results,assumptions:vec![
            "Feeding-zone solids are an optimistic 100% capture upper bound, not a prediction of formed moons.".into(),
            "Overlapping zones share each annulus once; already accreted solids are excluded by the supplied residual profile.".into(),
            "Orbital packing assumes circular coplanar mutual-Hill spacing and a first-order 0.4(1-e) Hill boundary.".into(),
            "Capture trajectories, CPD gas dynamics, moonlet collisions, resonances, tides and long-term N-body stability are not modeled here.".into()
        ]})
}

#[cfg(test)]
mod tests{
 use super::*;
 #[test] fn capacity_matches_mass_budget_and_no_double_count(){
  let i=SatelliteCapacityInput{stellar_mass_kg:1.98847e30,satellite_bulk_density_kg_m3:3000.0,
   radial_edges_m:vec![1e10,2e10,3e10,4e10,5e10],residual_dust_surface_density_kg_m2:vec![100.0;4],
   planets:vec![
    SatelliteCapacityPlanetInput{id:"inner".into(),mass_kg:5.9722e24,radius_m:6.371e6,semi_major_axis_m:2.5e10,eccentricity:0.01},
    SatelliteCapacityPlanetInput{id:"outer".into(),mass_kg:1.898e27,radius_m:7.1492e7,semi_major_axis_m:4.5e10,eccentricity:0.02}],
   feeding_zone_hill_radii:None,mutual_hill_spacing_factor:None,minimum_satellite_masses_kg:None};
  let r=estimate_satellite_system_capacity(&i).unwrap();
  assert_eq!(r.status,"upper-bound-only");assert_eq!(r.thresholds.len(),4);
  assert!(r.allocated_feeding_zone_solid_mass_kg<=r.residual_disk_solid_mass_kg*(1.0+1e-12));
  assert!(r.thresholds[0].system_maximum_count>=r.thresholds[1].system_maximum_count);
 }
 #[test] fn capacity_zero_when_no_residual_solids(){
  let i=SatelliteCapacityInput{stellar_mass_kg:1e30,satellite_bulk_density_kg_m3:3000.0,radial_edges_m:vec![1e10,2e10],
   residual_dust_surface_density_kg_m2:vec![0.0],planets:vec![],feeding_zone_hill_radii:None,
   mutual_hill_spacing_factor:None,minimum_satellite_masses_kg:None};
  let r=estimate_satellite_system_capacity(&i).unwrap();assert_eq!(r.residual_disk_solid_mass_kg,0.0);
  assert!(r.thresholds.iter().all(|x|x.system_maximum_count==0));
 }
 #[test] fn cpd_formation_rejects_misaligned_profiles(){
  let i=CircumplanetaryFormationInput{stellar_mass_kg:1e30,mean_molecular_weight:None,feeding_zone_hill_radii:None,
   radial_edges_m:vec![1e10,2e10],gas_surface_density_kg_m2:vec![],dust_surface_density_kg_m2:vec![1.0],
   temperature_k:vec![100.0],dust_stokes_number:vec![0.1],water_snow_line_radius_m:None,planets:vec![],
   disk_lifetime_seconds:1e6,minimum_satellite_mass_kg:None,solid_capture_efficiency:None};
  assert!(form_circumplanetary_satellite_systems(&i).is_err());
 }

 #[test] fn single_feeding_zone_weighting_applies_partial_overlap_once(){
  let edges:Vec<f64>=vec![1.0e10_f64,2.0e10_f64];
  let planet_mass: f64=1.0e27;let star_mass: f64=1.0e30;let orbit: f64=1.5e10;
  let hill=orbit*(planet_mass/(3.0*star_mass)).cbrt();let half=2.5*hill;
  let overlap=annular_mass(1.0,edges[0].max(orbit-half),edges[1].min(orbit+half));
  let cell_area=annular_mass(1.0,edges[0],edges[1]);
  let input=CircumplanetaryFormationInput{
   stellar_mass_kg:star_mass,mean_molecular_weight:None,feeding_zone_hill_radii:Some(2.5),
   radial_edges_m:edges.clone(),gas_surface_density_kg_m2:vec![1.0e4],
   dust_surface_density_kg_m2:vec![100.0],temperature_k:vec![100.0],
   dust_stokes_number:vec![0.1],water_snow_line_radius_m:None,
   planets:vec![CircumplanetaryParent{id:"p".into(),mass_kg:planet_mass,radius_m:1.0e7,
    semi_major_axis_m:orbit,eccentricity:0.0,satellite_bulk_density_kg_m3:None}],
   disk_lifetime_seconds:1.0e12,minimum_satellite_mass_kg:Some(1.0e30),solid_capture_efficiency:Some(1.0)
  };
  let result=form_circumplanetary_satellite_systems(&input).unwrap();
  let overlap_inner=edges[0].max(orbit-half);
  let overlap_outer=edges[1].min(orbit+half);
  let overlap_centre=0.5*(overlap_inner+overlap_outer);
  let radial_weight=(1.0-(overlap_centre-orbit).abs()/(hill*2.5)).max(0.0);
  // The cell inventory is allocated by the overlap fraction exactly once.
  let expected=100.0*overlap*radial_weight;
  assert!(overlap < cell_area);
  assert!((result.planets[0].feeding_zone_solid_mass_kg-expected).abs()/expected<1e-10);
 }

 #[test]
 fn overlapping_feeding_zones_partition_each_source_cell_once() {
  let edges=vec![1.0e10,2.0e10];
  let input=CircumplanetaryFormationInput{
   stellar_mass_kg:1.0e30,mean_molecular_weight:None,feeding_zone_hill_radii:Some(2.5),
   radial_edges_m:edges.clone(),gas_surface_density_kg_m2:vec![1.0e4],
   dust_surface_density_kg_m2:vec![100.0],temperature_k:vec![100.0],
   dust_stokes_number:vec![0.1],water_snow_line_radius_m:None,
   planets:vec![
    CircumplanetaryParent{id:"p1".into(),mass_kg:1.0e27,radius_m:1.0e7,
     semi_major_axis_m:1.5e10,eccentricity:0.0,satellite_bulk_density_kg_m3:None},
    CircumplanetaryParent{id:"p2".into(),mass_kg:1.0e27,radius_m:1.0e7,
     semi_major_axis_m:1.5e10,eccentricity:0.0,satellite_bulk_density_kg_m3:None},
   ],
   disk_lifetime_seconds:1.0e12,minimum_satellite_mass_kg:Some(1.0e30),
   solid_capture_efficiency:Some(1.0)
  };
  let result=form_circumplanetary_satellite_systems(&input).unwrap();
  let available=annular_mass(100.0,edges[0],edges[1]);
  let allocated:f64=result.planets.iter().map(|p|p.feeding_zone_solid_mass_kg).sum();
  assert!((allocated-available).abs()/available<1.0e-10,
   "overlapping feeding zones must partition the source cell once, not lose or duplicate its mass");
  assert!((result.solid_mass_conservation_error_kg/available).abs()<1.0e-10);
 }

 #[test]
 fn sub_earth_mass_planet_is_allowed_to_have_zero_satellites() {
  let au=1.495978707e11;
  let input=CircumplanetaryFormationInput{
   stellar_mass_kg:1.98847e30,mean_molecular_weight:None,feeding_zone_hill_radii:Some(2.5),
   radial_edges_m:vec![1.0e8,1.25e8,1.5e8,1.75e8,2.0e8],
   gas_surface_density_kg_m2:vec![1.0e4;4],dust_surface_density_kg_m2:vec![100.0;4],
   temperature_k:vec![100.0;4],dust_stokes_number:vec![0.1;4],water_snow_line_radius_m:None,
   planets:vec![CircumplanetaryParent{
    id:"0.01-earth-mass-hot-rocky-planet".into(),mass_kg:0.01*5.9722e24,
    radius_m:0.2*6.371e6,semi_major_axis_m:0.001*au,eccentricity:0.0,
    satellite_bulk_density_kg_m3:Some(3000.0)
   }],
   disk_lifetime_seconds:1.0e12,minimum_satellite_mass_kg:None,solid_capture_efficiency:None
  };
  let result=form_circumplanetary_satellite_systems(&input).unwrap();
  assert_eq!(result.planets[0].satellite_count,0);
  assert!(result.planets[0].satellites.is_empty());
  assert_eq!(result.planets[0].status,"no-stable-circumplanetary-region");
  assert!(result.solid_mass_conservation_error_kg.abs()/result.initial_circumstellar_solid_mass_kg.max(1.0)<1.0e-10);
 }

 #[test]
 fn low_mass_planet_capture_is_bondi_limited_and_cannot_make_a_wide_cpd() {
  let au=1.495978707e11_f64;
  let cells=64usize;
  let edges=(0..=cells).map(|index|(0.8+0.4*index as f64/cells as f64)*au).collect::<Vec<_>>();
  let input=CircumplanetaryFormationInput{
   stellar_mass_kg:1.98847e30,mean_molecular_weight:None,feeding_zone_hill_radii:Some(2.5),
   radial_edges_m:edges,gas_surface_density_kg_m2:vec![1.0e4;cells],
   dust_surface_density_kg_m2:vec![100.0;cells],temperature_k:vec![100.0;cells],
   dust_stokes_number:vec![0.1;cells],water_snow_line_radius_m:None,
   planets:vec![CircumplanetaryParent{
    id:"one-hundredth-earth-mass-at-one-au".into(),mass_kg:0.01*5.9722e24,
    radius_m:0.01_f64.cbrt()*6.371e6,semi_major_axis_m:au,eccentricity:0.0,
    satellite_bulk_density_kg_m3:Some(3000.0)
   }],
   disk_lifetime_seconds:1.0e12,minimum_satellite_mass_kg:None,solid_capture_efficiency:Some(1.0)
  };
  let result=form_circumplanetary_satellite_systems(&input).unwrap();
  let planet=&result.planets[0];
  let hill=au*(0.01*5.9722e24/(3.0*input.stellar_mass_kg)).cbrt();
  assert_eq!(planet.capture_regime,"bondi-limited");
  assert!(planet.bondi_radius_m<hill);
  assert!((planet.effective_capture_radius_m-planet.bondi_radius_m).abs()/planet.bondi_radius_m<1.0e-12);
  assert!(planet.hill_capture_geometry_fraction<1.0e-3);
  assert!(planet.captured_solid_mass_kg>0.0);
  assert_eq!(planet.satellite_count,0,
   "a 0.01 Earth-mass planet must not build a broad Hill-sized moon-forming disk from Bondi-limited capture");
  assert_eq!(planet.status,"no-circularized-solids");
  assert!((planet.uncircularized_solid_mass_kg-planet.captured_solid_mass_kg).abs()
      /planet.captured_solid_mass_kg<1.0e-12);
  assert!(result.solid_mass_conservation_error_kg.abs()
      /result.initial_circumstellar_solid_mass_kg.max(1.0)<1.0e-10);
 }

 #[test]
 fn giant_planet_capture_remains_hill_limited() {
  let au=1.495978707e11_f64;
  let orbit=5.2*au;
  let cells=64usize;
  let edges=(0..=cells).map(|index|(4.0+2.4*index as f64/cells as f64)*au).collect::<Vec<_>>();
  let input=CircumplanetaryFormationInput{
   stellar_mass_kg:1.98847e30,mean_molecular_weight:None,feeding_zone_hill_radii:Some(2.5),
   radial_edges_m:edges,gas_surface_density_kg_m2:vec![1.0e4;cells],
   dust_surface_density_kg_m2:vec![100.0;cells],temperature_k:vec![100.0;cells],
   dust_stokes_number:vec![0.1;cells],water_snow_line_radius_m:None,
   planets:vec![CircumplanetaryParent{
    id:"jupiter-mass-at-5au".into(),mass_kg:1.898e27,radius_m:7.1492e7,
    semi_major_axis_m:orbit,eccentricity:0.0,satellite_bulk_density_kg_m3:Some(1800.0)
   }],
   disk_lifetime_seconds:1.0e12,minimum_satellite_mass_kg:Some(1.0e30),solid_capture_efficiency:Some(1.0)
  };
  let result=form_circumplanetary_satellite_systems(&input).unwrap();
  let planet=&result.planets[0];
  let hill=orbit*(1.898e27/(3.0*input.stellar_mass_kg)).cbrt();
  assert_eq!(planet.capture_regime,"hill-limited");
  assert!(planet.bondi_radius_m>=hill);
  assert!((planet.effective_capture_radius_m-hill).abs()/hill<1.0e-12);
  assert!(planet.captured_solid_mass_kg>0.0);
  assert!(result.solid_mass_conservation_error_kg.abs()
      /result.initial_circumstellar_solid_mass_kg.max(1.0)<1.0e-10);
 }

 #[test] fn cpd_feeding_zones_partition_shared_annuli_and_preserve_zero_moon_outcomes(){
  let i=CircumplanetaryFormationInput{
   stellar_mass_kg:1.98847e30,mean_molecular_weight:None,feeding_zone_hill_radii:Some(2.5),
   radial_edges_m:vec![1.0e10,2.0e10,3.0e10,4.0e10,5.0e10,6.0e10,7.0e10],
   gas_surface_density_kg_m2:vec![1.0e4;6],dust_surface_density_kg_m2:vec![100.0;6],
   temperature_k:vec![100.0;6],dust_stokes_number:vec![0.1;6],water_snow_line_radius_m:None,
   planets:vec![
    CircumplanetaryParent{id:"p1".into(),mass_kg:1.898e27,radius_m:7.1492e7,semi_major_axis_m:3.5e10,eccentricity:0.01,satellite_bulk_density_kg_m3:None},
    CircumplanetaryParent{id:"p2".into(),mass_kg:5.0e26,radius_m:5.0e7,semi_major_axis_m:3.8e10,eccentricity:0.02,satellite_bulk_density_kg_m3:None}],
   disk_lifetime_seconds:1.0e12,minimum_satellite_mass_kg:Some(1.0e18),solid_capture_efficiency:Some(0.5)
  };
  let result=form_circumplanetary_satellite_systems(&i).unwrap();
  let total_disk: f64=(0..6).map(|c|annular_mass(100.0,i.radial_edges_m[c],i.radial_edges_m[c+1])).sum();
  assert!(result.total_feeding_zone_solid_mass_kg<=total_disk*(1.0+1e-10));
  assert!(result.total_captured_gas_mass_kg>0.0);
  assert!(result.total_captured_solid_mass_kg>0.0);
  assert!(result.gas_mass_conservation_error_kg.abs()/result.initial_circumstellar_gas_mass_kg<1e-10);
  assert!(result.solid_mass_conservation_error_kg.abs()/result.initial_circumstellar_solid_mass_kg<1e-10);
  assert_eq!(result.remaining_gas_surface_density_kg_m2.len(),6);
  assert_eq!(result.remaining_dust_surface_density_kg_m2.len(),6);
  assert_eq!(result.planets.len(),2);
  assert!(result.planets.iter().all(|p|p.satellite_count==p.satellites.len()));
  let ring_reservoir_mass: f64 = result.planets.iter()
   .filter_map(|planet| planet.formation.as_ref())
   .map(|formation| formation.ring_reservoir_mass_kg).sum();
  assert!(ring_reservoir_mass > 0.0,
   "the circumplanetary disk must retain solids inside the Roche limit as a ring reservoir");
 }

 #[test]
 fn adaptive_histogram_mesh_preserves_mass_and_resolves_radial_density() {
  let solid_mass = 8.0e20;
  let (edges, sigma, circularized) =
   angular_momentum_profile(1.0e27, 1.0e9, 1.0e-6, 1.0e12, solid_mass, 1.0e-6, 64);
  assert_eq!(edges.len(), sigma.len() + 1);
  assert!(sigma.len() > 1);
  assert!(sigma.windows(2).any(|pair| (pair[0] - pair[1]).abs() > 1.0e-18));
  assert!((circularized - solid_mass).abs() / solid_mass < 1.0e-12);
  let reconstructed: f64 = sigma.iter().enumerate().map(|(index, value)|
   annular_mass(*value, edges[index], edges[index + 1])).sum();
  assert!((reconstructed - circularized).abs() / circularized < 1.0e-12);
  let (fine_edges, _, _) =
   angular_momentum_profile(1.0e27, 1.0e9, 1.0e-6, 1.0e12, solid_mass, 1.0e-6, 256);
  assert!(fine_edges.len() > edges.len(),
   "Adaptive-FD radial resolution must increase with the source disk grid");
 }

 #[test]
 fn stokes_capture_efficiency_is_applied_per_source_annulus() {
  let star_mass=1.0e30_f64;
  let planet_mass=1.0e27_f64;
  let orbit=1.0e10_f64;
  let edges=vec![9.0e9_f64,1.0e10_f64,1.1e10_f64];
  let hill=orbit*(planet_mass/(3.0*star_mass)).cbrt();
  let feeding=2.5*hill;
  let weight=1.0-(5.0e8/feeding);
  let first_mass=100.0*annular_mass(1.0,edges[0],edges[1])*weight;
  let second_mass=100.0*annular_mass(1.0,edges[1],edges[2])*weight;
  let expected=(first_mass*aerodynamic_capture_efficiency(0.01)
      +second_mass*aerodynamic_capture_efficiency(100.0))/(first_mass+second_mass);
  let input=CircumplanetaryFormationInput{
   stellar_mass_kg:star_mass,mean_molecular_weight:None,feeding_zone_hill_radii:Some(2.5),
   radial_edges_m:edges,gas_surface_density_kg_m2:vec![1.0e4;2],
   dust_surface_density_kg_m2:vec![100.0;2],temperature_k:vec![100.0;2],
   dust_stokes_number:vec![0.01,100.0],water_snow_line_radius_m:None,
   planets:vec![CircumplanetaryParent{id:"p".into(),mass_kg:planet_mass,radius_m:1.0e7,
    semi_major_axis_m:orbit,eccentricity:0.0,satellite_bulk_density_kg_m3:None}],
   disk_lifetime_seconds:1.0e12,minimum_satellite_mass_kg:Some(1.0e30),
   solid_capture_efficiency:None
  };
  let result=form_circumplanetary_satellite_systems(&input).unwrap();
  let actual=result.planets[0].aerodynamic_capture_fraction;
  assert!((actual-expected).abs()<1.0e-12,
   "capture efficiency must be mass-weighted after evaluating each annulus; expected {expected}, got {actual}");
  assert!(actual<aerodynamic_capture_efficiency(50.005),
   "nonlinear capture must not be evaluated only at the mean Stokes number");
 }

}
