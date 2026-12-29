//! Planetary material, differentiated interior, bulk structure and thermal evolution.
//! Ported from the TypeScript PSFE reference stages. SI units throughout.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};

const G: f64 = 6.6743e-11;
const PI4_3: f64 = 4.0 * std::f64::consts::PI / 3.0;

fn positive(v: f64, n: &str) -> Result<(), String> {
    if !v.is_finite() || v <= 0.0 { Err(format!("{n} must be finite and positive.")) } else { Ok(()) }
}
fn non_negative(v: f64, n: &str) -> Result<(), String> {
    if !v.is_finite() || v < 0.0 { Err(format!("{n} must be finite and non-negative.")) } else { Ok(()) }
}
fn tolerance(v: Option<f64>) -> Result<f64, String> {
    let t = v.unwrap_or(1e-9);
    if !t.is_finite() || !(0.0..=1e-3).contains(&t) { return Err("relativeMassTolerance must be between 0 and 1e-3.".into()); }
    Ok(t)
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all="kebab-case")]
pub enum MaterialPhase { Solid, Liquid, Gas, Plasma, Mixed, Unknown }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all="kebab-case")]
pub enum MaterialReservoirKind { StellarInterior, StellarAtmosphere, SolidInterior, GasEnvelope, Atmosphere, Surface, Ring, Debris, Other }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct MaterialComponentMass { pub id:String, pub mass_kg:f64, pub phase:MaterialPhase }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct MaterialReservoirInput { pub id:String, pub kind:MaterialReservoirKind, pub mass_kg:f64, pub components:Vec<MaterialComponentMass> }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct BodyMaterialInventoryInput { pub body_id:String, pub total_mass_kg:f64, pub reservoirs:Vec<MaterialReservoirInput>, pub relative_mass_tolerance:Option<f64> }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct BodyMaterialInventory { pub body_id:String, pub total_mass_kg:f64, pub accounted_mass_kg:f64, pub mass_conservation_error_kg:f64, pub reservoirs:Vec<MaterialReservoirInput>, pub component_masses_kg:BTreeMap<String,f64>, pub caveats:Vec<String> }

pub fn create_body_material_inventory(input:&BodyMaterialInventoryInput)->Result<BodyMaterialInventory,String>{
    if input.body_id.trim().is_empty(){return Err("bodyId must not be empty.".into())}
    positive(input.total_mass_kg,"totalMassKg")?;
    let tol=tolerance(input.relative_mass_tolerance)?;
    let mut ids=BTreeSet::new(); let mut components=BTreeMap::new(); let mut accounted=0.0;
    for r in &input.reservoirs {
        if r.id.trim().is_empty() || !ids.insert(r.id.clone()){return Err("Reservoir IDs must be non-empty and unique.".into())}
        positive(r.mass_kg,&format!("{}.massKg",r.id))?;
        if r.components.is_empty(){return Err(format!("{} must contain at least one material component.",r.id))}
        let mut cids=BTreeSet::new(); let mut sum=0.0;
        for c in &r.components {
            if c.id.trim().is_empty() || !cids.insert(c.id.clone()){return Err(format!("{} component IDs must be non-empty and unique.",r.id))}
            non_negative(c.mass_kg,&format!("{}.{}.massKg",r.id,c.id))?;
            sum+=c.mass_kg; *components.entry(c.id.clone()).or_insert(0.0)+=c.mass_kg;
        }
        if (sum-r.mass_kg).abs()>tol*r.mass_kg.max(1.0){return Err(format!("{} component masses do not close the reservoir mass.",r.id))}
        accounted+=r.mass_kg;
    }
    let error=accounted-input.total_mass_kg;
    if error.abs()>tol*input.total_mass_kg.max(1.0){return Err("Material reservoirs do not close the body's total mass.".into())}
    Ok(BodyMaterialInventory{body_id:input.body_id.clone(),total_mass_kg:input.total_mass_kg,accounted_mass_kg:accounted,mass_conservation_error_kg:error,reservoirs:input.reservoirs.clone(),component_masses_kg:components,caveats:vec![
        "This is a conserved material ledger, not by itself a mineral-physics, chemical-equilibrium or equation-of-state model.".into(),
        "Component names are bookkeeping categories; elemental and isotopic abundances must be supplied by a physically resolved source model.".into()
    ]})
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all="kebab-case")]
pub enum CelestialBodyKind { Star, StellarRemnant, Planet, DwarfPlanet, Moon, Asteroid, Comet, RingSystem, DebrisCloud, Disk }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all="kebab-case")]
pub enum StructureGeometry { Spherical, Annular, Irregular, Unresolved }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CelestialMaterialFraction { pub material_id:String, pub mass_fraction:f64 }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CelestialStructureLayerInput {
    pub id:String, pub mass_kg:f64, pub phase:MaterialPhase, pub bulk_density_kg_m3:Option<f64>,
    pub temperature_k:Option<f64>, pub pressure_pa:Option<f64>, pub composition:Vec<CelestialMaterialFraction>
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CelestialBodyStructureInput {
    pub body_id:String, pub body_kind:CelestialBodyKind, pub geometry:StructureGeometry, pub total_mass_kg:f64,
    pub layers:Vec<CelestialStructureLayerInput>, pub relative_mass_tolerance:Option<f64>
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CelestialStructureLayerSnapshot {
    pub id:String, pub mass_kg:f64, pub phase:MaterialPhase, pub bulk_density_kg_m3:Option<f64>,
    pub temperature_k:Option<f64>, pub pressure_pa:Option<f64>, pub composition:Vec<CelestialMaterialFraction>,
    pub inner_radius_m:Option<f64>, pub outer_radius_m:Option<f64>, pub volume_m3:Option<f64>
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct CelestialBodyStructureSnapshot {
    pub body_id:String, pub body_kind:CelestialBodyKind, pub geometry:StructureGeometry, pub total_mass_kg:f64,
    pub accounted_mass_kg:f64, pub mass_conservation_error_kg:f64, pub volume_m3:Option<f64>,
    pub equivalent_radius_m:Option<f64>, pub layers:Vec<CelestialStructureLayerSnapshot>, pub caveats:Vec<String>
}
pub fn build_celestial_body_structure(i:&CelestialBodyStructureInput)->Result<CelestialBodyStructureSnapshot,String>{
    if i.body_id.trim().is_empty(){return Err("bodyId must not be empty.".into())}
    positive(i.total_mass_kg,"totalMassKg")?; if i.layers.is_empty(){return Err("At least one structure layer is required.".into())}
    let tol=tolerance(i.relative_mass_tolerance)?; let spherical=i.geometry==StructureGeometry::Spherical;
    let mut ids=BTreeSet::new(); let mut mass=0.0; let mut volume=0.0; let mut layers=Vec::new();
    for l in &i.layers {
        if l.id.trim().is_empty() || !ids.insert(l.id.clone()){return Err("Layer IDs must be non-empty and unique.".into())}
        positive(l.mass_kg,&format!("{}.massKg",l.id))?;
        if let Some(t)=l.temperature_k{positive(t,&format!("{}.temperatureK",l.id))?}
        if let Some(p)=l.pressure_pa{non_negative(p,&format!("{}.pressurePa",l.id))?}
        if l.composition.is_empty(){return Err(format!("{} requires explicit composition fractions.",l.id))}
        let mut mids=BTreeSet::new(); let mut fs=0.0;
        for c in &l.composition {
            if c.material_id.trim().is_empty() || !mids.insert(c.material_id.clone()){return Err(format!("{} material IDs must be non-empty and unique.",l.id))}
            non_negative(c.mass_fraction,&format!("{}.{}.massFraction",l.id,c.material_id))?; fs+=c.mass_fraction;
        }
        if (fs-1.0).abs()>1e-8{return Err(format!("{} composition fractions must sum to one.",l.id))}
        let v=if let Some(d)=l.bulk_density_kg_m3{positive(d,&format!("{}.bulkDensityKgM3",l.id))?;Some(l.mass_kg/d)}else if spherical{return Err(format!("Spherical layer {} requires bulkDensityKgM3.",l.id))}else{None};
        let inner=if spherical{Some((volume/PI4_3).cbrt())}else{None};
        if let Some(x)=v{volume+=x}
        let outer=if spherical{Some((volume/PI4_3).cbrt())}else{None};
        mass+=l.mass_kg;
        layers.push(CelestialStructureLayerSnapshot{id:l.id.clone(),mass_kg:l.mass_kg,phase:l.phase.clone(),bulk_density_kg_m3:l.bulk_density_kg_m3,temperature_k:l.temperature_k,pressure_pa:l.pressure_pa,composition:l.composition.clone(),inner_radius_m:inner,outer_radius_m:outer,volume_m3:v});
    }
    let err=mass-i.total_mass_kg;
    if err.abs()>tol*i.total_mass_kg.max(1.0){return Err("Structure layers do not close the body's total mass.".into())}
    let vol=if spherical{Some(volume)}else{None};
    Ok(CelestialBodyStructureSnapshot{body_id:i.body_id.clone(),body_kind:i.body_kind.clone(),geometry:i.geometry.clone(),total_mass_kg:i.total_mass_kg,accounted_mass_kg:mass,mass_conservation_error_kg:err,volume_m3:vol,equivalent_radius_m:vol.map(|v|(v/PI4_3).cbrt()),layers,caveats:vec![
        "Layer chemistry and state are only as detailed as the explicitly supplied upstream model; no elemental abundances are inferred.".into(),
        "Spherical radii are volume-equivalent concentric shells, not a rotating or tidally distorted hydrostatic solution.".into(),
        "Non-spherical and unresolved geometries intentionally do not receive a fabricated equivalent physical radius.".into()
    ]})
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct SolidCompositionFractions { pub iron:f64, pub silicates:f64, pub water_ice:f64, pub carbonaceous:f64 }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct InteriorModelInput {
    pub id:String, pub total_mass_kg:f64, pub gas_envelope_mass_fraction:f64, pub solid_composition:SolidCompositionFractions,
    pub surface_temperature_k:f64, pub mean_geothermal_gradient_k_per_m:Option<f64>,
    pub radial_shell_count_per_layer:Option<usize>, pub maximum_compression_iterations:Option<usize>
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="kebab-case")]
pub enum InteriorLayerKind { IronCore, SilicateMantle, VolatileRichLayer }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct InteriorLayerResult { pub kind:InteriorLayerKind, pub mass_kg:f64, pub mass_fraction_of_solid:f64, pub inner_radius_m:f64, pub outer_radius_m:f64, pub mean_density_kg_m3:f64, pub reference_bulk_modulus_pa:f64, pub effective_bulk_modulus_pa:f64, pub eos_materials:Vec<crate::planetary_equation_of_state::EosMaterialFraction> }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct InteriorRadialSample { pub radius_m:f64, pub enclosed_mass_kg:f64, pub density_kg_m3:f64, pub pressure_pa:f64, pub temperature_k:f64, pub layer:InteriorLayerKind }
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct InteriorModelSnapshot {
    pub id:String, pub total_mass_kg:f64, pub solid_mass_kg:f64, pub gas_envelope_mass_kg:f64, pub physical_radius_m:f64,
    pub bulk_density_kg_m3:f64, pub surface_pressure_pa:f64, pub central_pressure_pa:f64, pub central_temperature_k:f64, pub layers:Vec<InteriorLayerResult>,
    pub radial_profile:Vec<InteriorRadialSample>, pub mass_conservation_error_kg:f64, pub compression_iterations:usize, pub caveats:Vec<String>
}
#[derive(Clone)]
struct LayerDef {
    kind: InteriorLayerKind,
    mass: f64,
    materials: Vec<crate::planetary_equation_of_state::EosMaterialFraction>,
}
#[derive(Clone)]
struct Shell {
    layer: usize,
    mass: f64,
    rho: f64,
    ri: f64,
    ro: f64,
    enclosed: f64,
    p: f64,
}

fn build_shells(ls: &[LayerDef], densities: &[f64], n: usize, surface_pressure_pa:f64) -> Vec<Shell> {
    let mut shells = Vec::new();
    let mut density_index = 0usize;
    for (idx, layer) in ls.iter().enumerate() {
        let shell_mass = layer.mass / n as f64;
        for j in 0..n {
            shells.push(Shell {
                layer: idx,
                mass: if j + 1 == n { layer.mass - shell_mass * (n - 1) as f64 } else { shell_mass },
                rho: densities[density_index],
                ri: 0.0, ro: 0.0, enclosed: 0.0, p: 0.0,
            });
            density_index += 1;
        }
    }

    // Fixed shell masses, EOS-dependent volumes, and concentric radii.
    let mut enclosed_mass = 0.0;
    let mut enclosed_volume = 0.0;
    for shell in &mut shells {
        let volume = shell.mass / shell.rho;
        shell.ri = (enclosed_volume / PI4_3).cbrt();
        enclosed_volume += volume;
        shell.ro = (enclosed_volume / PI4_3).cbrt();
        enclosed_mass += shell.mass;
        shell.enclosed = enclosed_mass;
    }

    // Integrate dP = g dm / (4 pi r^2) inward from the surface.
    let mut overlying_pressure = surface_pressure_pa;
    for shell in shells.iter_mut().rev() {
        let radius_mid = ((shell.ri.powi(3) + shell.ro.powi(3)) * 0.5).cbrt().max(1.0);
        let mass_mid = (shell.enclosed - 0.5 * shell.mass).max(0.0);
        let gravity_mid = G * mass_mid / radius_mid.powi(2);
        let pressure_increment = gravity_mid * shell.mass / (4.0 * std::f64::consts::PI * radius_mid.powi(2));
        shell.p = overlying_pressure + 0.5 * pressure_increment;
        overlying_pressure += pressure_increment;
    }
    shells
}

fn layer_eos(
    layer: &LayerDef,
    pressure_pa: f64,
    temperature_k: f64,
) -> Result<crate::planetary_equation_of_state::MixtureEosState, String> {
    crate::planetary_equation_of_state::evaluate_condensed_mixture_eos(
        &layer.materials, pressure_pa, temperature_k,
    )
}

pub fn model_planetary_interior(i: &InteriorModelInput) -> Result<InteriorModelSnapshot, String> {
    model_planetary_interior_with_surface_pressure(i,0.0)
}

pub fn model_planetary_interior_with_surface_pressure(
    i:&InteriorModelInput,
    surface_pressure_pa:f64,
)->Result<InteriorModelSnapshot,String> {
    non_negative(surface_pressure_pa,"surfacePressurePa")?;
    if i.id.trim().is_empty() { return Err("id must not be empty.".into()); }
    positive(i.total_mass_kg, "totalMassKg")?;
    positive(i.surface_temperature_k, "surfaceTemperatureK")?;
    let gas_fraction = i.gas_envelope_mass_fraction;
    if !gas_fraction.is_finite() || !(0.0..=1.0).contains(&gas_fraction) {
        return Err("gasEnvelopeMassFraction must be between 0 and 1.".into());
    }
    let composition = &i.solid_composition;
    let fractions = [composition.iron, composition.silicates, composition.water_ice, composition.carbonaceous];
    if fractions.iter().any(|value| !value.is_finite() || *value < 0.0 || *value > 1.0)
        || (fractions.iter().sum::<f64>() - 1.0).abs() > 1.0e-6 {
        return Err("Solid composition fractions must be between 0 and 1 and sum to 1.".into());
    }
    let gradient = i.mean_geothermal_gradient_k_per_m.unwrap_or(5.0e-4);
    positive(gradient, "meanGeothermalGradientKPerM")?;
    let shells_per_layer = i.radial_shell_count_per_layer.unwrap_or(32);
    if !(8..=128).contains(&shells_per_layer) {
        return Err("radialShellCountPerLayer must be an integer from 8 to 128.".into());
    }
    let maximum_iterations = i.maximum_compression_iterations.unwrap_or(24);
    if maximum_iterations == 0 || maximum_iterations > 60 {
        return Err("maximumCompressionIterations must be an integer from 1 to 60.".into());
    }

    let solid_mass = i.total_mass_kg * (1.0 - gas_fraction);
    if solid_mass <= 0.0 { return Err("A solid interior requires a non-zero solid mass.".into()); }
    let iron_mass = solid_mass * composition.iron;
    let silicate_mass = solid_mass * composition.silicates;
    let water_mass = solid_mass * composition.water_ice;
    let carbonaceous_mass = solid_mass * composition.carbonaceous;
    let volatile_mass = water_mass + carbonaceous_mass;

    use crate::planetary_equation_of_state::{CondensedEosMaterial as EosMaterial, EosMaterialFraction};
    let mut layers = Vec::new();
    if iron_mass > 0.0 {
        layers.push(LayerDef {
            kind: InteriorLayerKind::IronCore, mass: iron_mass,
            materials: vec![EosMaterialFraction { material: EosMaterial::IronNickelAlloy, mass_fraction: 1.0 }],
        });
    }
    if silicate_mass > 0.0 {
        layers.push(LayerDef {
            kind: InteriorLayerKind::SilicateMantle, mass: silicate_mass,
            materials: vec![EosMaterialFraction { material: EosMaterial::SilicateRock, mass_fraction: 1.0 }],
        });
    }
    if volatile_mass > 0.0 {
        let mut materials = Vec::new();
        if water_mass > 0.0 {
            materials.push(EosMaterialFraction { material: EosMaterial::WaterIce, mass_fraction: water_mass / volatile_mass });
        }
        if carbonaceous_mass > 0.0 {
            materials.push(EosMaterialFraction { material: EosMaterial::CarbonaceousRock, mass_fraction: carbonaceous_mass / volatile_mass });
        }
        layers.push(LayerDef { kind: InteriorLayerKind::VolatileRichLayer, mass: volatile_mass, materials });
    }
    if layers.is_empty() { return Err("At least one solid material component is required.".into()); }

    // Start at each material's reference density, then solve pressure and density together.
    let mut densities = layers.iter().flat_map(|layer| {
        (0..shells_per_layer).map(move |_| layer_eos(layer, surface_pressure_pa, i.surface_temperature_k))
    }).map(|state| state.map(|value| value.density_kg_m3)).collect::<Result<Vec<_>, _>>()?;
    let mut iterations = 0usize;
    let mut converged = false;
    for _ in 0..maximum_iterations {
        let shells = build_shells(&layers, &densities, shells_per_layer, surface_pressure_pa);
        let surface_radius = shells.last().map(|shell| shell.ro).unwrap_or(0.0);
        let mut next_densities = Vec::with_capacity(shells.len());
        for shell in &shells {
            let radius = 0.5 * (shell.ri + shell.ro);
            let temperature = (i.surface_temperature_k + gradient * (surface_radius - radius)).max(1.0);
            let state = layer_eos(&layers[shell.layer], shell.p, temperature)?;
            next_densities.push(state.density_kg_m3);
        }
        let maximum_relative_change = densities.iter().zip(&next_densities)
            .map(|(old, new)| (new - old).abs() / old.max(1.0))
            .fold(0.0_f64, f64::max);
        densities = next_densities;
        iterations += 1;
        if maximum_relative_change < 1.0e-8 {
            converged = true;
            break;
        }
    }

    let shells = build_shells(&layers, &densities, shells_per_layer, surface_pressure_pa);
    let physical_radius = shells.last().ok_or("Hydrostatic solver produced no shells.")?.ro;
    let mut layer_results = Vec::with_capacity(layers.len());
    for (idx, layer) in layers.iter().enumerate() {
        let layer_shells: Vec<_> = shells.iter().filter(|shell| shell.layer == idx).collect();
        let layer_volume: f64 = layer_shells.iter().map(|shell| {
            PI4_3 * (shell.ro.powi(3) - shell.ri.powi(3))
        }).sum();
        let effective_density = layer.mass / layer_volume;
        let mut effective_compliance = 0.0;
        for shell in &layer_shells {
            let radius = 0.5 * (shell.ri + shell.ro);
            let temperature = (i.surface_temperature_k + gradient * (physical_radius - radius)).max(1.0);
            let state = layer_eos(layer, shell.p, temperature)?;
            effective_compliance += (shell.mass / layer.mass) / state.isothermal_bulk_modulus_pa;
        }
        let reference_state = layer_eos(layer, 0.0, i.surface_temperature_k)?;
        layer_results.push(InteriorLayerResult {
            kind: layer.kind.clone(), mass_kg: layer.mass,
            mass_fraction_of_solid: layer.mass / solid_mass,
            inner_radius_m: layer_shells.first().unwrap().ri,
            outer_radius_m: layer_shells.last().unwrap().ro,
            mean_density_kg_m3: effective_density,
            reference_bulk_modulus_pa: reference_state.isothermal_bulk_modulus_pa,
            effective_bulk_modulus_pa: if effective_compliance > 0.0 { 1.0 / effective_compliance } else { reference_state.isothermal_bulk_modulus_pa },
            eos_materials: layer.materials.clone(),
        });
    }

    let radial_profile = shells.iter().map(|shell| {
        let radius = 0.5 * (shell.ri + shell.ro);
        InteriorRadialSample {
            radius_m: radius,
            enclosed_mass_kg: shell.enclosed,
            density_kg_m3: shell.rho,
            pressure_pa: shell.p,
            temperature_k: (i.surface_temperature_k + gradient * (physical_radius - radius)).max(1.0),
            layer: layers[shell.layer].kind.clone(),
        }
    }).collect::<Vec<_>>();
    let accounted_solid_mass: f64 = layers.iter().map(|layer| layer.mass).sum();
    let central_density = shells.first().map(|shell| shell.rho).unwrap_or(0.0);
    let central_radius = shells.first().map(|shell| 0.5 * shell.ro).unwrap_or(1.0);
    let central_pressure = shells.first().map(|shell| shell.p).unwrap_or(0.0)
        + (2.0 * std::f64::consts::PI / 3.0) * G * central_density.powi(2) * central_radius.powi(2);

    let mut caveats = vec![
        "Hydrostatic balance is integrated in spherical mass shells with Newtonian gravity; rotation, tides and nonsphericity are omitted.".into(),
        "Condensed-material density uses pressure-temperature Murnaghan EOS with representative reference parameters; mineral-specific thermodynamic tables are not solved.".into(),
        "Mixture volumes use additive specific volumes and Reuss bulk-modulus mixing; pore collapse, chemical reactions and non-ideal excess volumes are omitted.".into(),
        "The gas envelope remains a separate generation-time model and is not yet integrated through a non-ideal H/He hydrostatic EOS.".into(),
        "Temperature follows a prescribed radial gradient; thermal transport, convection and phase latent heat are not coupled to the hydrostatic iteration.".into(),
        "The hydrostatic outer boundary includes the supplied atmospheric pressure when available.".into(),
    ];
    if !converged {
        caveats.push("The pressure-density iteration reached its configured limit before the strict convergence threshold; the final profile is the last finite iterate.".into());
    }
    Ok(InteriorModelSnapshot {
        id: i.id.clone(), total_mass_kg: i.total_mass_kg, solid_mass_kg: solid_mass,
        gas_envelope_mass_kg: i.total_mass_kg - solid_mass,
        physical_radius_m: physical_radius,
        bulk_density_kg_m3: solid_mass / (PI4_3 * physical_radius.powi(3)),
        surface_pressure_pa,
        central_pressure_pa: central_pressure,
        central_temperature_k: i.surface_temperature_k + gradient * physical_radius,
        layers: layer_results, radial_profile,
        mass_conservation_error_kg: accounted_solid_mass - solid_mass,
        compression_iterations: iterations, caveats,
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct PlanetaryThermalEvolutionInput {
    pub id:String,pub solid_mass_kg:f64,pub physical_radius_m:f64,pub initial_interior_temperature_k:f64,
    pub equilibrium_temperature_k:f64,pub initial_radiogenic_power_w:f64,pub radiogenic_half_life_seconds:f64,
    pub thermal_relaxation_time_seconds:f64,pub evolution_duration_seconds:f64,
    pub specific_heat_capacity_j_per_kg_k:Option<f64>,pub integration_steps:Option<usize>
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct ThermalHistoryFrame {pub elapsed_time_seconds:f64,pub interior_temperature_k:f64,pub radiogenic_power_w:f64,pub cooling_power_w:f64,pub surface_heat_flux_wm2:f64}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all="camelCase")]
pub struct PlanetaryThermalEvolutionSnapshot {
    pub id:String,pub final_age_interval_seconds:f64,pub initial_interior_temperature_k:f64,pub final_interior_temperature_k:f64,
    pub equilibrium_temperature_k:f64,pub initial_radiogenic_power_w:f64,pub final_radiogenic_power_w:f64,
    pub radiogenic_energy_added_j:f64,
    /// Гравітаційна енергія CPD-акреції, внесена до загального енергетичного балансу.
    #[serde(default)]
    pub accretion_energy_added_j:f64,
    /// Частина енергії акреції, випромінена на ударному фронті (cold-accretion closure).
    #[serde(default)]
    pub accretion_energy_radiated_j:f64,
    pub energy_radiated_j:f64,pub thermal_energy_change_j:f64,pub energy_conservation_error_j:f64,
    pub final_surface_heat_flux_wm2:f64,pub history:Vec<ThermalHistoryFrame>,pub integration_step_count:usize,pub caveats:Vec<String>
}
pub fn evolve_planetary_thermal_state(i:&PlanetaryThermalEvolutionInput)->Result<PlanetaryThermalEvolutionSnapshot,String>{
    if i.id.trim().is_empty(){return Err("id must not be empty.".into())}
    positive(i.solid_mass_kg,"solidMassKg")?;positive(i.physical_radius_m,"physicalRadiusM")?;
    positive(i.initial_interior_temperature_k,"initialInteriorTemperatureK")?;positive(i.equilibrium_temperature_k,"equilibriumTemperatureK")?;
    non_negative(i.initial_radiogenic_power_w,"initialRadiogenicPowerW")?;positive(i.radiogenic_half_life_seconds,"radiogenicHalfLifeSeconds")?;
    positive(i.thermal_relaxation_time_seconds,"thermalRelaxationTimeSeconds")?;positive(i.evolution_duration_seconds,"evolutionDurationSeconds")?;
    if i.initial_interior_temperature_k<i.equilibrium_temperature_k{return Err("initialInteriorTemperatureK must be at least equilibriumTemperatureK.".into())}
    let cp=i.specific_heat_capacity_j_per_kg_k.unwrap_or(1000.0);positive(cp,"specificHeatCapacityJPerKgK")?;
    let n=i.integration_steps.unwrap_or(256);if !(32..=4096).contains(&n){return Err("integrationSteps must be an integer from 32 to 4096.".into())}
    let heat=i.solid_mass_kg*cp;let area=4.0*std::f64::consts::PI*i.physical_radius_m.powi(2);
    let decay=std::f64::consts::LN_2/i.radiogenic_half_life_seconds;let dt=i.evolution_duration_seconds/n as f64;
    let relax=(-dt/i.thermal_relaxation_time_seconds).exp();let response=i.thermal_relaxation_time_seconds*(1.0-relax);
    let rad_at=|t:f64|i.initial_radiogenic_power_w*(-decay*t).exp();
    let mut temp=i.initial_interior_temperature_k;let mut added=0.0;let mut radiated=0.0;let mut hist=Vec::with_capacity(n+1);
    let record=|elapsed:f64,temp:f64,h:&mut Vec<ThermalHistoryFrame>|{let p=rad_at(elapsed);let cool=heat*(temp-i.equilibrium_temperature_k)/i.thermal_relaxation_time_seconds;h.push(ThermalHistoryFrame{elapsed_time_seconds:elapsed,interior_temperature_k:temp,radiogenic_power_w:p,cooling_power_w:cool,surface_heat_flux_wm2:cool.max(0.0)/area})};
    record(0.0,temp,&mut hist);
    for step in 0..n{let elapsed=step as f64*dt;let avg=i.initial_radiogenic_power_w*(-decay*elapsed).exp()*(1.0-(-decay*dt).exp())/(decay*dt);let e=avg*dt;let next=i.equilibrium_temperature_k+(temp-i.equilibrium_temperature_k)*relax+(avg/heat)*response;let change=heat*(next-temp);added+=e;radiated+=e-change;temp=next.max(i.equilibrium_temperature_k);record((step+1) as f64*dt,temp,&mut hist);}
    let change=heat*(temp-i.initial_interior_temperature_k);let error=added-radiated-change;let last=hist.last().unwrap();
    Ok(PlanetaryThermalEvolutionSnapshot{id:i.id.clone(),final_age_interval_seconds:i.evolution_duration_seconds,initial_interior_temperature_k:i.initial_interior_temperature_k,final_interior_temperature_k:temp,equilibrium_temperature_k:i.equilibrium_temperature_k,initial_radiogenic_power_w:i.initial_radiogenic_power_w,final_radiogenic_power_w:last.radiogenic_power_w,radiogenic_energy_added_j:added,accretion_energy_added_j:0.0,accretion_energy_radiated_j:0.0,energy_radiated_j:radiated,thermal_energy_change_j:change,energy_conservation_error_j:error,final_surface_heat_flux_wm2:last.surface_heat_flux_wm2,history:hist,integration_step_count:n,caveats:vec![
        "The interior is represented as one bulk thermal reservoir; core and mantle temperatures are not independently evolved.".into(),
        "Cooling is a calibrated first-order relaxation term, not resolved mantle convection, conduction or boundary-layer physics.".into(),
        "Radiogenic heating is represented by one effective exponentially decaying power source, not isotope-by-isotope abundances.".into(),
        "Tidal heating, latent heat, differentiation energy, impacts during the interval and phase transitions are omitted.".into(),
        "The equilibrium temperature is an external lower-bound forcing; atmospheric greenhouse feedback is not coupled in this stage.".into()
    ]})
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test] fn material_ledger_closes_and_rejects_missing_mass(){
        let i=BodyMaterialInventoryInput{body_id:"p".into(),total_mass_kg:10.0,relative_mass_tolerance:None,reservoirs:vec![MaterialReservoirInput{id:"solid".into(),kind:MaterialReservoirKind::SolidInterior,mass_kg:7.0,components:vec![MaterialComponentMass{id:"iron".into(),mass_kg:7.0,phase:MaterialPhase::Solid}]},MaterialReservoirInput{id:"gas".into(),kind:MaterialReservoirKind::GasEnvelope,mass_kg:3.0,components:vec![MaterialComponentMass{id:"h2".into(),mass_kg:3.0,phase:MaterialPhase::Gas}]}]};
        assert!(create_body_material_inventory(&i).is_ok());let mut bad=i.clone();bad.total_mass_kg=11.0;assert!(create_body_material_inventory(&bad).is_err());
    }
    #[test] fn structure_uses_explicit_density_and_no_fake_non_spherical_radius(){
        let i=CelestialBodyStructureInput{body_id:"p".into(),body_kind:CelestialBodyKind::Planet,geometry:StructureGeometry::Spherical,total_mass_kg:10.0,relative_mass_tolerance:None,layers:vec![CelestialStructureLayerInput{id:"core".into(),mass_kg:10.0,phase:MaterialPhase::Solid,bulk_density_kg_m3:Some(5000.0),temperature_k:None,pressure_pa:None,composition:vec![CelestialMaterialFraction{material_id:"iron".into(),mass_fraction:1.0}]}]};
        assert!(build_celestial_body_structure(&i).unwrap().equivalent_radius_m.unwrap()>0.0);
        let mut ann=i.clone();ann.geometry=StructureGeometry::Annular;assert!(build_celestial_body_structure(&ann).unwrap().equivalent_radius_m.is_none());
    }
    #[test] fn interior_preserves_solid_mass_and_radial_order(){
        let i=InteriorModelInput{id:"earthlike".into(),total_mass_kg:5.9722e24,gas_envelope_mass_fraction:0.0,solid_composition:SolidCompositionFractions{iron:0.32,silicates:0.48,water_ice:0.15,carbonaceous:0.05},surface_temperature_k:288.0,mean_geothermal_gradient_k_per_m:None,radial_shell_count_per_layer:Some(8),maximum_compression_iterations:None};
        let x=model_planetary_interior(&i).unwrap();assert!((x.solid_mass_kg-i.total_mass_kg).abs()/i.total_mass_kg<1e-12);assert!(x.radial_profile.windows(2).all(|w|w[0].radius_m<w[1].radius_m));assert!(x.physical_radius_m>0.0);
    }
    #[test]
    fn atmospheric_surface_pressure_is_applied_to_interior_boundary() {
        let input=InteriorModelInput{
            id:"pressurized-surface".into(),total_mass_kg:5.9722e24,
            gas_envelope_mass_fraction:0.0,
            solid_composition:SolidCompositionFractions{iron:0.32,silicates:0.48,water_ice:0.20,carbonaceous:0.0},
            surface_temperature_k:493.0,mean_geothermal_gradient_k_per_m:Some(5.0e-4),
            radial_shell_count_per_layer:Some(16),maximum_compression_iterations:Some(24),
        };
        let baseline=model_planetary_interior(&input).unwrap();
        let pressured=model_planetary_interior_with_surface_pressure(&input,1.657e9).unwrap();
        assert!((pressured.surface_pressure_pa-1.657e9).abs()<1.0);
        assert!(pressured.radial_profile.last().unwrap().pressure_pa>baseline.radial_profile.last().unwrap().pressure_pa);
        assert!(pressured.central_pressure_pa>baseline.central_pressure_pa);
        assert!(pressured.mass_conservation_error_kg.abs()/input.total_mass_kg<1.0e-10);
    }

    #[test]
    fn hydrostatic_eos_profile_is_ordered_and_mass_closed() {
        let input = InteriorModelInput {
            id: "hydrostatic-eos".into(), total_mass_kg: 5.9722e24,
            gas_envelope_mass_fraction: 0.0,
            solid_composition: SolidCompositionFractions { iron: 0.32, silicates: 0.48, water_ice: 0.15, carbonaceous: 0.05 },
            surface_temperature_k: 288.0, mean_geothermal_gradient_k_per_m: None,
            radial_shell_count_per_layer: Some(16), maximum_compression_iterations: Some(40),
        };
        let result = model_planetary_interior(&input).unwrap();
        assert!((result.mass_conservation_error_kg / result.solid_mass_kg).abs() < 1.0e-12);
        assert!(result.radial_profile.windows(2).all(|pair| pair[0].radius_m < pair[1].radius_m));
        assert!(result.radial_profile.windows(2).all(|pair| pair[0].pressure_pa >= pair[1].pressure_pa));
        assert!(result.radial_profile.iter().all(|sample| sample.density_kg_m3.is_finite() && sample.density_kg_m3 > 0.0));
        assert!(result.radial_profile.windows(2).any(|pair| {
            pair[0].layer == pair[1].layer
                && (pair[0].density_kg_m3 - pair[1].density_kg_m3).abs() / pair[0].density_kg_m3 > 1.0e-7
        }));
        assert!(result.layers.iter().all(|layer| layer.effective_bulk_modulus_pa > 0.0 && !layer.eos_materials.is_empty()));
        assert!(result.central_pressure_pa > result.radial_profile.first().unwrap().pressure_pa);
    }

    #[test]
    fn stronger_gravity_compresses_the_same_condensed_composition() {
        let make = |mass| InteriorModelInput {
            id: "compression-test".into(), total_mass_kg: mass, gas_envelope_mass_fraction: 0.0,
            solid_composition: SolidCompositionFractions { iron: 0.32, silicates: 0.58, water_ice: 0.08, carbonaceous: 0.02 },
            surface_temperature_k: 300.0, mean_geothermal_gradient_k_per_m: None,
            radial_shell_count_per_layer: Some(12), maximum_compression_iterations: Some(40),
        };
        let small = model_planetary_interior(&make(5.9722e24)).unwrap();
        let large = model_planetary_interior(&make(2.0 * 5.9722e24)).unwrap();
        assert!(large.bulk_density_kg_m3 > small.bulk_density_kg_m3);
        assert!(large.central_pressure_pa > small.central_pressure_pa);
    }

    #[test] fn thermal_energy_ledger_closes(){
        let i=PlanetaryThermalEvolutionInput{id:"p".into(),solid_mass_kg:5e24,physical_radius_m:6e6,initial_interior_temperature_k:2000.0,equilibrium_temperature_k:300.0,initial_radiogenic_power_w:1e13,radiogenic_half_life_seconds:1e17,thermal_relaxation_time_seconds:1e16,evolution_duration_seconds:1e15,specific_heat_capacity_j_per_kg_k:None,integration_steps:Some(64)};
        let x=evolve_planetary_thermal_state(&i).unwrap();assert!(x.energy_conservation_error_j.abs()<1e-8*x.radiogenic_energy_added_j.max(1.0));assert_eq!(x.history.len(),65);
    }
}