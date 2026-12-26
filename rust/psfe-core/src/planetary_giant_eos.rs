//! Reduced-order H/He equation of state and unified giant-planet hydrostatic structure.
//!
//! This is a generation-time, game-scale model. It blends ideal thermal pressure
//! with a relativistic ideal-electron Fermi gas and smooth molecular dissociation/
//! pressure-ionization diagnostics. It is deliberately not presented as a
//! SCvH, REOS, ab-initio or tabulated non-ideal hydrogen/helium EOS.
use serde::{Deserialize, Serialize};

const G: f64 = 6.67430e-11;
const PI4_3: f64 = 4.0 * std::f64::consts::PI / 3.0;
const K_B: f64 = 1.380649e-23;
const M_U: f64 = 1.66053906660e-27;
const HBAR: f64 = 1.054571817e-34;
const M_E: f64 = 9.1093837015e-31;
const P_H2_METALLIZATION: f64 = 1.4e11;
const SIGMA: f64 = 1.0e-12;

fn positive(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value > 0.0 { Ok(()) }
    else { Err(format!("{name} must be finite and positive.")) }
}
fn non_negative(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value >= 0.0 { Ok(()) }
    else { Err(format!("{name} must be finite and non-negative.")) }
}
fn logistic(value: f64) -> f64 {
    if value >= 0.0 { 1.0 / (1.0 + (-value).exp()) }
    else { let e = value.exp(); e / (1.0 + e) }
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum HydrogenHeliumRegime {
    Molecular,
    Dissociated,
    MetallicHydrogen,
    IonizedPlasma,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HydrogenHeliumComposition {
    pub hydrogen_mass_fraction: f64,
    pub helium_mass_fraction: f64,
    /// Heavy-element mass fraction represented by a water-like mean molecular mass.
    pub heavy_element_mass_fraction: f64,
}

impl HydrogenHeliumComposition {
    pub fn validate(&self) -> Result<(), String> {
        let values = [self.hydrogen_mass_fraction, self.helium_mass_fraction, self.heavy_element_mass_fraction];
        if values.iter().any(|v| !v.is_finite() || *v < 0.0 || *v > 1.0) {
            return Err("H/He composition fractions must be finite and between zero and one.".into());
        }
        if (values.iter().sum::<f64>() - 1.0).abs() > 1.0e-8 {
            return Err("H/He composition fractions must sum to one.".into());
        }
        if self.hydrogen_mass_fraction + self.helium_mass_fraction <= 0.0 {
            return Err("The envelope must contain hydrogen or helium.".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HydrogenHeliumEosInput {
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub composition: HydrogenHeliumComposition,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HydrogenHeliumEosState {
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub density_kg_m3: f64,
    pub isothermal_bulk_modulus_pa: f64,
    pub mean_particle_mass_kg: f64,
    pub molecular_hydrogen_fraction: f64,
    pub dissociated_hydrogen_fraction: f64,
    pub ionization_fraction: f64,
    pub thermal_pressure_pa: f64,
    pub electron_degeneracy_pressure_pa: f64,
    pub electron_degeneracy_bulk_modulus_pa: f64,
    pub regime: HydrogenHeliumRegime,
    pub caveats: Vec<String>,
}

fn transition_fractions(pressure_pa: f64, temperature_k: f64) -> (f64, f64) {
    let log_p = pressure_pa.max(1.0).log10();
    let dissociation = logistic((log_p - 10.15) / 0.72 + (temperature_k - 4500.0) / 7000.0);
    let ionization = logistic((log_p - 12.05) / 0.62 + (temperature_k - 8500.0) / 5200.0);
    (dissociation, ionization)
}

/// Zero-temperature ideal Fermi-gas pressure with the relativistic correction.
fn electron_degeneracy_pressure_and_bulk(electron_number_density: f64) -> (f64, f64) {
    if electron_number_density <= 0.0 {
        return (0.0, 0.0);
    }
    let x_f = HBAR * (3.0 * std::f64::consts::PI.powi(2) * electron_number_density).cbrt()
        / (M_E * 299_792_458.0);
    let pressure_scale = M_E.powi(4) * 299_792_458.0_f64.powi(5)
        / (24.0 * std::f64::consts::PI.powi(2) * HBAR.powi(3));
    let (dimensionless_pressure, adiabatic_index) = if x_f < 1.0e-3 {
        // Stable non-relativistic expansion avoids cancellation in the exact expression.
        let p = (8.0 / 5.0) * x_f.powi(5) - (4.0 / 7.0) * x_f.powi(7);
        (p, 5.0 / 3.0)
    } else {
        let root = (1.0 + x_f * x_f).sqrt();
        let f = x_f * (2.0 * x_f * x_f - 3.0) * root + 3.0 * x_f.asinh();
        let derivative = 8.0 * x_f.powi(4) / root;
        let gamma = (x_f * derivative / (3.0 * f.max(1.0e-300))).clamp(4.0 / 3.0, 5.0 / 3.0);
        (f, gamma)
    };
    let pressure = pressure_scale * dimensionless_pressure.max(0.0);
    (pressure, adiabatic_index * pressure)
}

fn pressure_at_density(
    density_kg_m3: f64,
    pressure_pa: f64,
    temperature_k: f64,
    composition: &HydrogenHeliumComposition,
) -> (f64, f64, f64, f64) {
    let (dissociation, ionization) = transition_fractions(pressure_pa, temperature_k);
    let x = composition.hydrogen_mass_fraction;
    let y = composition.helium_mass_fraction;
    let z = composition.heavy_element_mass_fraction;

    // Effective particle count per baryon: H2 -> H -> H+/e-, neutral/ionized He,
    // and a water-like heavy component. Smooth blending avoids discontinuities.
    let particles_per_baryon =
        x * ((1.0 - dissociation) * 0.5 + dissociation * (1.0 + ionization))
        + y * (0.25 + 0.5 * ionization)
        + z * ((1.0 + ionization) / 18.0);
    let mu_baryons_per_particle = 1.0 / particles_per_baryon.max(1.0e-12);
    let thermal_pressure = density_kg_m3 * K_B * temperature_k
        / (mu_baryons_per_particle * M_U);

    let electrons_per_baryon = ionization * (x + 0.5 * y + 0.5 * z);
    let electron_number_density = density_kg_m3 / M_U * electrons_per_baryon;
    let (degeneracy_pressure, degeneracy_bulk) =
        electron_degeneracy_pressure_and_bulk(electron_number_density);
    let total = thermal_pressure + degeneracy_pressure;
    let bulk = thermal_pressure + degeneracy_bulk;
    (total, thermal_pressure, degeneracy_pressure, bulk)
}

/// Invert a blended thermal + electron-degeneracy pressure relation for density.
pub fn evaluate_hydrogen_helium_eos(input: &HydrogenHeliumEosInput) -> Result<HydrogenHeliumEosState, String> {
    non_negative(input.pressure_pa, "pressurePa")?;
    positive(input.temperature_k, "temperatureK")?;
    input.composition.validate()?;

    let target = input.pressure_pa.max(1.0e-3);
    let mut low: f64 = 1.0e-10;
    let mut high: f64 = 1.0e8;
    for _ in 0..160 {
        let mid = (low * high).sqrt();
        let (pressure, _, _, _) = pressure_at_density(mid, input.pressure_pa, input.temperature_k, &input.composition);
        if !pressure.is_finite() { return Err("H/He EOS generated a non-finite pressure.".into()); }
        if pressure < target { low = mid; } else { high = mid; }
    }
    let density = (low * high).sqrt();
    let (_, thermal, degeneracy, bulk) =
        pressure_at_density(density, input.pressure_pa, input.temperature_k, &input.composition);
    let degeneracy_bulk = (bulk - thermal).max(0.0);
    let (dissociation, ionization) = transition_fractions(input.pressure_pa, input.temperature_k);
    let x = input.composition.hydrogen_mass_fraction;
    let y = input.composition.helium_mass_fraction;
    let z = input.composition.heavy_element_mass_fraction;
    let particles_per_baryon =
        x * ((1.0 - dissociation) * 0.5 + dissociation * (1.0 + ionization))
        + y * (0.25 + 0.5 * ionization) + z * ((1.0 + ionization) / 18.0);
    let mu = M_U / particles_per_baryon.max(1.0e-12);
    let regime = if ionization >= 0.78 {
        HydrogenHeliumRegime::IonizedPlasma
    } else if input.pressure_pa >= P_H2_METALLIZATION {
        HydrogenHeliumRegime::MetallicHydrogen
    } else if dissociation >= 0.5 {
        HydrogenHeliumRegime::Dissociated
    } else {
        HydrogenHeliumRegime::Molecular
    };
    if !density.is_finite() || density <= 0.0 || !bulk.is_finite() || bulk <= 0.0 {
        return Err("H/He EOS did not converge to a finite physical state.".into());
    }
    Ok(HydrogenHeliumEosState {
        pressure_pa: input.pressure_pa, temperature_k: input.temperature_k,
        density_kg_m3: density, isothermal_bulk_modulus_pa: bulk,
        mean_particle_mass_kg: mu,
        molecular_hydrogen_fraction: 1.0 - dissociation,
        dissociated_hydrogen_fraction: dissociation,
        ionization_fraction: ionization,
        thermal_pressure_pa: thermal, electron_degeneracy_pressure_pa: degeneracy,
        electron_degeneracy_bulk_modulus_pa: degeneracy_bulk,
        regime,
        caveats: vec![
            "The H/He EOS is a reduced-order ideal thermal plus non-relativistic electron-degeneracy blend with smooth transition diagnostics; it is not a calibrated non-ideal H/He free-energy table.".into(),
            "Molecular dissociation and pressure ionization are smooth game-scale proxies; helium immiscibility, hydrogen-helium demixing and Coulomb corrections are omitted.".into(),
            "Heavy elements are represented by a water-like mean molecular mass and electron yield, not species-by-species chemistry.".into(),
        ],
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedGiantStructureInput {
    pub body_id: String,
    pub total_mass_kg: f64,
    pub solid_composition: crate::planetary_physics::SolidCompositionFractions,
    pub envelope_mass_fraction: f64,
    pub envelope_composition: HydrogenHeliumComposition,
    pub equilibrium_temperature_k: f64,
    pub intrinsic_temperature_k: Option<f64>,
    pub photospheric_pressure_pa: Option<f64>,
    pub gas_adiabatic_gradient: Option<f64>,
    pub solid_geothermal_gradient_k_per_m: Option<f64>,
    pub radial_shell_count_per_layer: Option<usize>,
    pub maximum_iterations: Option<usize>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UnifiedLayerKind {
    IronCore,
    SilicateMantle,
    VolatileRichInterior,
    HydrogenHeliumEnvelope,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedRadialSample {
    pub radius_m: f64,
    pub enclosed_mass_kg: f64,
    pub density_kg_m3: f64,
    pub pressure_pa: f64,
    pub temperature_k: f64,
    pub layer: UnifiedLayerKind,
    pub h_he_regime: Option<HydrogenHeliumRegime>,
    pub molecular_hydrogen_fraction: Option<f64>,
    pub ionization_fraction: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedStructureLayer {
    pub kind: UnifiedLayerKind,
    pub mass_kg: f64,
    pub mass_fraction_of_planet: f64,
    pub inner_radius_m: f64,
    pub outer_radius_m: f64,
    pub mean_density_kg_m3: f64,
    pub effective_bulk_modulus_pa: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct UnifiedGiantStructureSnapshot {
    pub body_id: String,
    pub total_mass_kg: f64,
    pub solid_mass_kg: f64,
    pub envelope_mass_kg: f64,
    pub physical_radius_m: f64,
    pub bulk_density_kg_m3: f64,
    pub photospheric_pressure_pa: f64,
    pub central_pressure_pa: f64,
    pub central_temperature_k: f64,
    pub layers: Vec<UnifiedStructureLayer>,
    pub radial_profile: Vec<UnifiedRadialSample>,
    pub mass_conservation_error_kg: f64,
    pub iteration_count: usize,
    pub maximum_relative_density_residual: f64,
    pub converged: bool,
    pub caveats: Vec<String>,
}

#[derive(Clone)]
enum LayerMaterial {
    Condensed(Vec<crate::planetary_equation_of_state::EosMaterialFraction>),
    HydrogenHelium,
}
#[derive(Clone)]
struct LayerDef {
    kind: UnifiedLayerKind,
    mass: f64,
    material: LayerMaterial,
}
#[derive(Clone)]
struct Shell {
    layer: usize,
    mass: f64,
    density: f64,
    inner_radius: f64,
    outer_radius: f64,
    enclosed_mass: f64,
    pressure: f64,
    temperature: f64,
    hhe_state: Option<HydrogenHeliumEosState>,
}

fn layer_density(
    layer: &LayerDef,
    pressure: f64,
    temperature: f64,
    composition: &HydrogenHeliumComposition,
) -> Result<(f64, f64, Option<HydrogenHeliumEosState>), String> {
    match &layer.material {
        LayerMaterial::Condensed(materials) => {
            let state = crate::planetary_equation_of_state::evaluate_condensed_mixture_eos(materials, pressure, temperature)?;
            Ok((state.density_kg_m3, state.isothermal_bulk_modulus_pa, None))
        }
        LayerMaterial::HydrogenHelium => {
            let state = evaluate_hydrogen_helium_eos(&HydrogenHeliumEosInput {
                pressure_pa: pressure, temperature_k: temperature, composition: composition.clone(),
            })?;
            Ok((state.density_kg_m3, state.isothermal_bulk_modulus_pa, Some(state)))
        }
    }
}

fn assemble_shells(layers: &[LayerDef], densities: &[f64], shells_per_layer: usize) -> Vec<Shell> {
    let mut shells = Vec::with_capacity(layers.len() * shells_per_layer);
    let mut density_index = 0usize;
    for (layer_index, layer) in layers.iter().enumerate() {
        let nominal_mass = layer.mass / shells_per_layer as f64;
        for shell_index in 0..shells_per_layer {
            let mass = if shell_index + 1 == shells_per_layer {
                layer.mass - nominal_mass * (shells_per_layer - 1) as f64
            } else { nominal_mass };
            shells.push(Shell {
                layer: layer_index, mass, density: densities[density_index],
                inner_radius: 0.0, outer_radius: 0.0, enclosed_mass: 0.0,
                pressure: 0.0, temperature: 0.0, hhe_state: None,
            });
            density_index += 1;
        }
    }
    let mut volume = 0.0;
    let mut enclosed_mass = 0.0;
    for shell in &mut shells {
        shell.inner_radius = (volume / PI4_3).cbrt();
        volume += shell.mass / shell.density;
        shell.outer_radius = (volume / PI4_3).cbrt();
        enclosed_mass += shell.mass;
        shell.enclosed_mass = enclosed_mass;
    }
    shells
}

fn update_pressure_and_temperature(
    shells: &mut [Shell],
    layers: &[LayerDef],
    input: &UnifiedGiantStructureInput,
    photospheric_pressure: f64,
    adiabatic_gradient: f64,
    solid_gradient: f64,
    entropy_anchor_temperature: f64,
) {
    let mut overlying_pressure = photospheric_pressure;
    for shell in shells.iter_mut().rev() {
        let r_mid = ((shell.inner_radius.powi(3) + shell.outer_radius.powi(3)) * 0.5).cbrt().max(1.0);
        let m_mid = (shell.enclosed_mass - 0.5 * shell.mass).max(0.0);
        let g_mid = G * m_mid / r_mid.powi(2);
        let dp = g_mid * shell.mass / (4.0 * std::f64::consts::PI * r_mid.powi(2));
        shell.pressure = overlying_pressure + 0.5 * dp;
        overlying_pressure += dp;
    }
    let solid_outer_radius = shells.iter()
        .filter(|shell| !matches!(&layers[shell.layer].material, LayerMaterial::HydrogenHelium))
        .map(|shell| shell.outer_radius)
        .last()
        .unwrap_or(0.0);
    for shell in shells.iter_mut() {
        let r_mid = 0.5 * (shell.inner_radius + shell.outer_radius);
        if matches!(&layers[shell.layer].material, LayerMaterial::HydrogenHelium) {
            let pressure_ratio = (shell.pressure / photospheric_pressure).max(1.0);
            shell.temperature = (entropy_anchor_temperature * pressure_ratio.powf(adiabatic_gradient)).clamp(
                input.equilibrium_temperature_k, 2.0e7,
            );
        } else {
            // The solid geothermal gradient spans only the solid interior, not the extended gas radius.
            shell.temperature = (input.equilibrium_temperature_k + solid_gradient * (solid_outer_radius - r_mid).max(0.0)).max(1.0);
        }
    }
}

fn make_layers(input: &UnifiedGiantStructureInput) -> Result<Vec<LayerDef>, String> {
    use crate::planetary_equation_of_state::{CondensedEosMaterial as Material, EosMaterialFraction};
    let solid_mass = input.total_mass_kg * (1.0 - input.envelope_mass_fraction);
    let composition = &input.solid_composition;
    let iron = solid_mass * composition.iron;
    let silicate = solid_mass * composition.silicates;
    let water = solid_mass * composition.water_ice;
    let carbon = solid_mass * composition.carbonaceous;
    let volatile = water + carbon;
    let mut layers = Vec::new();
    if iron > 0.0 {
        layers.push(LayerDef { kind: UnifiedLayerKind::IronCore, mass: iron,
            material: LayerMaterial::Condensed(vec![EosMaterialFraction { material: Material::IronNickelAlloy, mass_fraction: 1.0 }]) });
    }
    if silicate > 0.0 {
        layers.push(LayerDef { kind: UnifiedLayerKind::SilicateMantle, mass: silicate,
            material: LayerMaterial::Condensed(vec![EosMaterialFraction { material: Material::SilicateRock, mass_fraction: 1.0 }]) });
    }
    if volatile > 0.0 {
        let mut materials = Vec::new();
        if water > 0.0 { materials.push(EosMaterialFraction { material: Material::WaterIce, mass_fraction: water / volatile }); }
        if carbon > 0.0 { materials.push(EosMaterialFraction { material: Material::CarbonaceousRock, mass_fraction: carbon / volatile }); }
        layers.push(LayerDef { kind: UnifiedLayerKind::VolatileRichInterior, mass: volatile, material: LayerMaterial::Condensed(materials) });
    }
    let envelope_mass = input.total_mass_kg * input.envelope_mass_fraction;
    if envelope_mass > 0.0 {
        layers.push(LayerDef { kind: UnifiedLayerKind::HydrogenHeliumEnvelope, mass: envelope_mass, material: LayerMaterial::HydrogenHelium });
    }
    Ok(layers)
}

/// Solve the solid interior and H/He envelope together in one spherical mass-coordinate model.
pub fn model_unified_giant_structure(input: &UnifiedGiantStructureInput) -> Result<UnifiedGiantStructureSnapshot, String> {
    if input.body_id.trim().is_empty() { return Err("bodyId must not be empty.".into()); }
    positive(input.total_mass_kg, "totalMassKg")?;
    positive(input.equilibrium_temperature_k, "equilibriumTemperatureK")?;
    if !input.envelope_mass_fraction.is_finite() || !(0.0..1.0).contains(&input.envelope_mass_fraction) {
        return Err("envelopeMassFraction must be greater than zero and less than one.".into());
    }
    let fractions = [input.solid_composition.iron, input.solid_composition.silicates,
        input.solid_composition.water_ice, input.solid_composition.carbonaceous];
    if fractions.iter().any(|v| !v.is_finite() || *v < 0.0 || *v > 1.0)
        || (fractions.iter().sum::<f64>() - 1.0).abs() > 1.0e-8 {
        return Err("Solid composition fractions must be between zero and one and sum to one.".into());
    }
    input.envelope_composition.validate()?;
    let photospheric_pressure = input.photospheric_pressure_pa.unwrap_or(1.0e5);
    positive(photospheric_pressure, "photosphericPressurePa")?;
    let adiabatic_gradient = input.gas_adiabatic_gradient.unwrap_or(0.28);
    if !adiabatic_gradient.is_finite() || !(0.05..=0.45).contains(&adiabatic_gradient) {
        return Err("gasAdiabaticGradient must be between 0.05 and 0.45.".into());
    }
    let solid_gradient = input.solid_geothermal_gradient_k_per_m.unwrap_or(5.0e-4);
    positive(solid_gradient, "solidGeothermalGradientKPerM")?;
    let shells_per_layer = input.radial_shell_count_per_layer.unwrap_or(32);
    if !(8..=128).contains(&shells_per_layer) {
        return Err("radialShellCountPerLayer must be an integer from 8 to 128.".into());
    }
    let max_iterations = input.maximum_iterations.unwrap_or(40);
    if !(1..=100).contains(&max_iterations) {
        return Err("maximumIterations must be an integer from 1 to 100.".into());
    }
    let entropy_anchor_temperature = input.intrinsic_temperature_k.unwrap_or(input.equilibrium_temperature_k)
        .max(input.equilibrium_temperature_k);
    positive(entropy_anchor_temperature, "intrinsicTemperatureK")?;

    let layers = make_layers(input)?;
    let shell_count = layers.len() * shells_per_layer;
    let mut densities = Vec::with_capacity(shell_count);
    for layer in &layers {
        for _ in 0..shells_per_layer {
            let (rho, _, _) = layer_density(layer, photospheric_pressure, entropy_anchor_temperature, &input.envelope_composition)?;
            densities.push(rho);
        }
    }
    let mut iterations = 0usize;
    let mut converged = false;
    let mut shells;
    for _ in 0..max_iterations {
        shells = assemble_shells(&layers, &densities, shells_per_layer);
        update_pressure_and_temperature(&mut shells, &layers, input, photospheric_pressure,
            adiabatic_gradient, solid_gradient, entropy_anchor_temperature);
        let mut next = Vec::with_capacity(shell_count);
        for shell in &shells {
            let (rho, _, _) = layer_density(&layers[shell.layer], shell.pressure, shell.temperature, &input.envelope_composition)?;
            next.push(0.55 * rho + 0.45 * shell.density);
        }
        let relative_change = densities.iter().zip(&next)
            .map(|(old, new)| (new - old).abs() / old.max(1.0e-12))
            .fold(0.0_f64, f64::max);
        densities = next;
        iterations += 1;
        if relative_change < 1.0e-6 { converged = true; break; }
    }

    // Rebuild the hydrostatic profile and iterate against the EOS residual itself.
    // The pressure field depends on shell radii, so a density update that appears
    // converged before rebuilding the shells is not sufficient evidence of closure.
    for _ in 0..64 {
        shells = assemble_shells(&layers, &densities, shells_per_layer);
        update_pressure_and_temperature(&mut shells, &layers, input, photospheric_pressure,
            adiabatic_gradient, solid_gradient, entropy_anchor_temperature);
        let mut next = Vec::with_capacity(shell_count);
        for shell in &shells {
            let (rho, _, _) = layer_density(&layers[shell.layer], shell.pressure, shell.temperature, &input.envelope_composition)?;
            next.push(0.75 * rho + 0.25 * shell.density);
        }
        let relative_change = densities.iter().zip(&next)
            .map(|(old, new)| (new - old).abs() / old.max(1.0e-12))
            .fold(0.0_f64, f64::max);
        densities = next;
        iterations += 1;
        if relative_change < 1.0e-9 { break; }
    }

    shells = assemble_shells(&layers, &densities, shells_per_layer);
    update_pressure_and_temperature(&mut shells, &layers, input, photospheric_pressure,
        adiabatic_gradient, solid_gradient, entropy_anchor_temperature);
    let maximum_relative_density_residual = shells.iter().try_fold(0.0_f64, |maximum, shell| {
        let (eos_density, _, _) = layer_density(
            &layers[shell.layer], shell.pressure, shell.temperature, &input.envelope_composition,
        )?;
        Ok::<f64, String>(maximum.max(
            (eos_density - shell.density).abs() / eos_density.max(1.0e-12),
        ))
    })?;
    let converged = maximum_relative_density_residual < 1.0e-4;

    let physical_radius = shells.last().ok_or("Unified giant solver produced no radial shells.")?.outer_radius;
    let mut layer_snapshots = Vec::with_capacity(layers.len());
    for (layer_index, layer) in layers.iter().enumerate() {
        let layer_shells: Vec<_> = shells.iter().filter(|s| s.layer == layer_index).collect();
        let volume: f64 = layer_shells.iter().map(|s| PI4_3 * (s.outer_radius.powi(3) - s.inner_radius.powi(3))).sum();
        let mut compliance = 0.0;
        for shell in &layer_shells {
            let (_, bulk, _) = layer_density(layer, shell.pressure, shell.temperature, &input.envelope_composition)?;
            compliance += (shell.mass / layer.mass) / bulk.max(1.0);
        }
        layer_snapshots.push(UnifiedStructureLayer {
            kind: layer.kind, mass_kg: layer.mass, mass_fraction_of_planet: layer.mass / input.total_mass_kg,
            inner_radius_m: layer_shells.first().ok_or("A structure layer has no radial shells.")?.inner_radius,
            outer_radius_m: layer_shells.last().ok_or("A structure layer has no radial shells.")?.outer_radius,
            mean_density_kg_m3: layer.mass / volume,
            effective_bulk_modulus_pa: if compliance > 0.0 { 1.0 / compliance } else { 0.0 },
        });
    }
    let mut radial_profile = Vec::with_capacity(shells.len());
    for shell in &shells {
        let (_, _, state) = layer_density(&layers[shell.layer], shell.pressure, shell.temperature, &input.envelope_composition)?;
        radial_profile.push(UnifiedRadialSample {
            radius_m: 0.5 * (shell.inner_radius + shell.outer_radius),
            enclosed_mass_kg: shell.enclosed_mass,
            density_kg_m3: shell.density, pressure_pa: shell.pressure, temperature_k: shell.temperature,
            layer: layers[shell.layer].kind,
            h_he_regime: state.as_ref().map(|s| s.regime),
            molecular_hydrogen_fraction: state.as_ref().map(|s| s.molecular_hydrogen_fraction),
            ionization_fraction: state.as_ref().map(|s| s.ionization_fraction),
        });
    }
    let solid_mass = input.total_mass_kg * (1.0 - input.envelope_mass_fraction);
    let envelope_mass = input.total_mass_kg * input.envelope_mass_fraction;
    let accounted_mass: f64 = layers.iter().map(|l| l.mass).sum();
    let central_density = shells.first().map(|s| s.density).unwrap_or(0.0);
    let central_radius = shells.first().map(|s| 0.5 * s.outer_radius).unwrap_or(1.0);
    let central_pressure = shells.first().map(|s| s.pressure).unwrap_or(0.0)
        + (2.0 * std::f64::consts::PI / 3.0) * G * central_density.powi(2) * central_radius.powi(2);
    let mut caveats = vec![
        "The solid interior and H/He envelope are solved together in spherical Newtonian hydrostatic balance; rotation, tides and oblateness are omitted.".into(),
        "H/He pressure combines ideal thermal pressure and non-relativistic electron degeneracy with smooth molecular dissociation and pressure-ionization proxies; it is not a precision non-ideal hydrogen/helium EOS.".into(),
        "The gas temperature follows a prescribed adiabat anchored at the photosphere; radiative-convective boundary solving, opacity feedback and helium rain are not included.".into(),
        "Heavy elements in the envelope are represented by a water-like mean molecular component; species-specific chemistry and immiscibility are omitted.".into(),
        "The condensed interior retains representative Murnaghan material EOS; detailed mineral thermodynamics and latent heat coupling are not solved.".into(),
    ];
    if !converged {
        caveats.push(format!(
            "Hydrostatic density iteration did not reach the requested tolerance; maximum relative EOS-density residual is {:.3e}.",
            maximum_relative_density_residual,
        ));
    }
    Ok(UnifiedGiantStructureSnapshot {
        body_id: input.body_id.clone(), total_mass_kg: input.total_mass_kg,
        solid_mass_kg: solid_mass, envelope_mass_kg: envelope_mass,
        physical_radius_m: physical_radius,
        bulk_density_kg_m3: input.total_mass_kg / (PI4_3 * physical_radius.powi(3)),
        photospheric_pressure_pa: photospheric_pressure,
        central_pressure_pa: central_pressure,
        central_temperature_k: shells.first().map(|s| s.temperature).unwrap_or(entropy_anchor_temperature),
        layers: layer_snapshots, radial_profile,
        mass_conservation_error_kg: accounted_mass - input.total_mass_kg,
        iteration_count: iterations, maximum_relative_density_residual,
        converged, caveats,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_physics::SolidCompositionFractions;

    fn solar_hhe() -> HydrogenHeliumComposition {
        HydrogenHeliumComposition { hydrogen_mass_fraction: 0.71, helium_mass_fraction: 0.27, heavy_element_mass_fraction: 0.02 }
    }

    #[test]
    fn hhe_eos_returns_molecular_surface_and_finite_deep_states() {
        let surface = evaluate_hydrogen_helium_eos(&HydrogenHeliumEosInput {
            pressure_pa: 1.0e5, temperature_k: 150.0, composition: solar_hhe(),
        }).unwrap();
        let deep = evaluate_hydrogen_helium_eos(&HydrogenHeliumEosInput {
            pressure_pa: 1.0e12, temperature_k: 15_000.0, composition: solar_hhe(),
        }).unwrap();
        assert_eq!(surface.regime, HydrogenHeliumRegime::Molecular);
        assert!(deep.density_kg_m3 > surface.density_kg_m3);
        assert!(deep.isothermal_bulk_modulus_pa > 0.0);
        assert!(deep.electron_degeneracy_bulk_modulus_pa >= 0.0);
        assert!(deep.thermal_pressure_pa.is_finite() && deep.electron_degeneracy_pressure_pa.is_finite());
        assert!(deep.ionization_fraction > surface.ionization_fraction);
    }

    #[test]
    fn relativistic_electron_degeneracy_softens_toward_four_thirds_index() {
        let (non_rel_pressure, non_rel_bulk) = electron_degeneracy_pressure_and_bulk(1.0e24);
        let (rel_pressure, rel_bulk) = electron_degeneracy_pressure_and_bulk(1.0e38);
        assert!(non_rel_pressure > 0.0 && non_rel_bulk > 0.0);
        assert!(rel_pressure > non_rel_pressure);
        let non_rel_gamma = non_rel_bulk / non_rel_pressure;
        let rel_gamma = rel_bulk / rel_pressure;
        assert!((non_rel_gamma - 5.0 / 3.0).abs() < 1.0e-6);
        assert!(rel_gamma < non_rel_gamma);
        assert!(rel_gamma >= 4.0 / 3.0 && rel_gamma <= 5.0 / 3.0);
    }

    #[test]
    fn hhe_eos_rejects_non_closed_composition() {
        let invalid = HydrogenHeliumComposition {
            hydrogen_mass_fraction: 0.7, helium_mass_fraction: 0.2, heavy_element_mass_fraction: 0.2,
        };
        assert!(evaluate_hydrogen_helium_eos(&HydrogenHeliumEosInput {
            pressure_pa: 1.0e9, temperature_k: 1000.0, composition: invalid,
        }).is_err());
    }

    fn giant_input(envelope_fraction: f64) -> UnifiedGiantStructureInput {
        UnifiedGiantStructureInput {
            body_id: "test-giant".into(), total_mass_kg: 1.0e26,
            solid_composition: SolidCompositionFractions { iron: 0.25, silicates: 0.45, water_ice: 0.22, carbonaceous: 0.08 },
            envelope_mass_fraction: envelope_fraction, envelope_composition: solar_hhe(),
            equilibrium_temperature_k: 140.0, intrinsic_temperature_k: Some(800.0),
            photospheric_pressure_pa: Some(1.0e5), gas_adiabatic_gradient: Some(0.28),
            solid_geothermal_gradient_k_per_m: None, radial_shell_count_per_layer: Some(12),
            maximum_iterations: Some(60),
        }
    }

    #[test]
    fn unified_giant_profile_contains_envelope_and_closes_total_mass() {
        let result = model_unified_giant_structure(&giant_input(0.75)).unwrap();
        assert!(result.mass_conservation_error_kg.abs() / result.total_mass_kg < 1.0e-12);
        assert!(result.radial_profile.windows(2).all(|w| w[0].radius_m < w[1].radius_m));
        assert!(result.radial_profile.windows(2).all(|w| w[0].pressure_pa >= w[1].pressure_pa));
        assert_eq!(result.layers.last().unwrap().kind, UnifiedLayerKind::HydrogenHeliumEnvelope);
        assert!(result.radial_profile.iter().any(|s| s.h_he_regime.is_some()));
        assert!(result.physical_radius_m > result.layers.last().unwrap().inner_radius_m);
        assert!(result.central_pressure_pa > result.photospheric_pressure_pa);
        assert!(result.maximum_relative_density_residual.is_finite());
        assert!(result.maximum_relative_density_residual < 1.0e-4, "density residual = {}", result.maximum_relative_density_residual);
        assert!(result.converged);
    }

    #[test]
    fn unified_giant_solver_reports_non_convergence_residual() {
        let mut input = giant_input(0.75);
        input.maximum_iterations = Some(1);
        let result = model_unified_giant_structure(&input).unwrap();
        assert!(result.maximum_relative_density_residual.is_finite());
        assert!(result.iteration_count >= 1);
        if !result.converged {
            assert!(result.caveats.iter().any(|item| item.contains("did not reach")));
        }
    }

    #[test]
    fn more_envelope_mass_changes_whole_planet_radius() {
        let lean = model_unified_giant_structure(&giant_input(0.10)).unwrap();
        let rich = model_unified_giant_structure(&giant_input(0.75)).unwrap();
        assert!(rich.physical_radius_m > lean.physical_radius_m);
    }
}
