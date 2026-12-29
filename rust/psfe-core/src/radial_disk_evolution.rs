//! Conservative one-dimensional radial evolution of a viscous gas/dust disk.
//! SI units throughout. This is the Rust/WASM counterpart of
//! src/formation/disk-evolution.ts; keep the TypeScript implementation as the
//! regression oracle until numerical parity is established.
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const G: f64 = 6.6743e-11;
const KB: f64 = 1.380649e-23;
const MP: f64 = 1.67262192369e-27;
const SIGMA_SB: f64 = 5.670374419e-8;
const CELLS: usize = 128;

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskModelParameters {
    pub stellar_mass_kg: f64,
    pub stellar_luminosity_w: f64,
    pub disk_mass_kg: f64,
    pub inner_radius_m: f64,
    pub outer_radius_m: f64,
    pub characteristic_radius_m: f64,
    #[serde(default = "default_exponent")] pub surface_density_exponent: f64,
    #[serde(default = "default_gtd")] pub gas_to_dust_ratio: f64,
    #[serde(default)] pub metallicity_dex: f64,
    #[serde(default = "default_alpha")] pub alpha_viscosity: f64,
    #[serde(default)] pub accretion_rate_kg_per_second: f64,
    #[serde(default = "default_irradiation")] pub irradiation_factor: f64,
    #[serde(default = "default_mu")] pub mean_molecular_weight: f64,
    #[serde(default = "default_star_radius")] pub stellar_radius_m: f64,
    #[serde(default = "default_snow")] pub water_condensation_temperature_k: f64,
    #[serde(default = "default_stokes")] pub dust_stokes_number: f64,
}
fn default_exponent() -> f64 { 1.0 }
fn default_gtd() -> f64 { 100.0 }
fn default_alpha() -> f64 { 1e-3 }
fn default_irradiation() -> f64 { 0.1 }
fn default_mu() -> f64 { 2.34 }
fn default_star_radius() -> f64 { 6.957e8 }
fn default_snow() -> f64 { 170.0 }
fn default_stokes() -> f64 { 1e-2 }

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskEvolutionOptions {
    #[serde(default)] pub photoevaporation_rate_kg_per_second: f64,
    pub photoevaporation_radius_m: Option<f64>,
    #[serde(default = "default_wind_width")] pub photoevaporation_log_width: f64,
    #[serde(default)] pub pressure_bumps: Vec<PressureBump>,
    #[serde(default = "default_max_dt")] pub maximum_time_step_seconds: f64,
    #[serde(default = "default_stability")] pub stability_factor: f64,
    #[serde(default = "default_substeps")] pub maximum_substeps: usize,
}
fn default_wind_width() -> f64 { 0.35 }
fn default_max_dt() -> f64 { 1e12 }
fn default_stability() -> f64 { 0.2 }
fn default_substeps() -> usize { 200_000 }

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PressureBump { pub radius_m: f64, pub width_m: f64, pub amplitude: f64 }

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RadialDiskInitial {
    #[serde(default)] pub gas_surface_density_kg_m2: Vec<f64>,
    #[serde(default)] pub dust_surface_density_kg_m2: Vec<f64>,
    #[serde(default)] pub dust_stokes_number: Vec<f64>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RadialDiskEvolutionInput {
    pub disk: DiskModelParameters,
    #[serde(default)] pub options: DiskEvolutionOptions,
    #[serde(default)] pub initial: RadialDiskInitial,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskEvolutionSnapshot {
    pub elapsed_time_seconds: f64,
    pub gas_mass_kg: f64,
    pub planet_accreted_gas_kg: f64,
    pub planetesimal_dust_transferred_kg: f64,
    pub planet_accreted_dust_kg: f64,
    pub dust_mass_kg: f64,
    pub accreted_gas_kg: f64,
    pub accreted_dust_kg: f64,
    pub photoevaporated_gas_kg: f64,
    pub photoevaporated_dust_kg: f64,
    pub stellar_accretion_rate_kg_per_second: f64,
    pub water_snow_line_radius_m: Option<f64>,
    pub radial_edges_m: Vec<f64>,
    pub gas_radial_flux_kg_per_second: Vec<f64>,
    pub gas_surface_density_kg_m2: Vec<f64>,
    pub dust_surface_density_kg_m2: Vec<f64>,
    pub temperature_k: Vec<f64>,
    pub toomre_q: Vec<f64>,
    pub pressure_gradient: Vec<f64>,
    pub dust_stokes_number: Vec<f64>,
    pub dust_radial_velocity_m_per_second: Vec<f64>,
    pub gravitationally_unstable_cell_count: usize,
}
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiskEvolutionSummary {
    pub elapsed_time_seconds: f64,
    pub initial_gas_mass_kg: f64,
    pub planet_accreted_gas_kg: f64,
    pub planetesimal_dust_transferred_kg: f64,
    pub planet_accreted_dust_kg: f64,
    pub initial_dust_mass_kg: f64,
    pub gas_mass_kg: f64,
    pub dust_mass_kg: f64,
    pub accreted_gas_kg: f64,
    pub accreted_dust_kg: f64,
    pub photoevaporated_gas_kg: f64,
    pub photoevaporated_dust_kg: f64,
    pub gas_mass_conservation_error_kg: f64,
    pub dust_mass_conservation_error_kg: f64,
    pub stellar_accretion_rate_kg_per_second: f64,
    pub water_snow_line_radius_m: Option<f64>,
    pub radial_cell_count: usize,
    pub gravitationally_unstable_cell_count: usize,
}
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GasAccretionRequest { pub id: String, pub radius_m: f64, pub requested_mass_kg: f64 }
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DustTransferRequest { pub id: String, pub cell_index: usize, pub requested_mass_kg: f64 }
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccretionAllocation { pub id: String, pub cell_index: usize, pub requested_mass_kg: f64, pub accreted_mass_kg: f64 }
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccretionResult { pub total_requested_mass_kg: f64, pub total_accreted_mass_kg: f64, pub allocations: Vec<AccretionAllocation> }

#[derive(Clone)]
struct Cell { inner: f64, outer: f64, centre: f64, area: f64, width: f64 }
struct Fields {
    temperature: Vec<f64>, viscosity: Vec<f64>, pressure_gradient: Vec<f64>,
    gas_flux: Vec<f64>, dust_velocity: Vec<f64>,
    dust_diffusivity: Vec<f64>, gas_pressure_velocity: Vec<f64>,
    gas_viscous_factor: Vec<f64>, toomre_q: Vec<f64>,
}

fn positive(x: f64, name: &str) -> Result<(), String> {
    if x.is_finite() && x > 0.0 { Ok(()) } else { Err(format!("{name} must be finite and positive.")) }
}
fn nonnegative(x: f64, name: &str) -> Result<(), String> {
    if x.is_finite() && x >= 0.0 { Ok(()) } else { Err(format!("{name} must be finite and non-negative.")) }
}
fn clamp(x: f64, lo: f64, hi: f64) -> f64 { x.max(lo).min(hi) }
fn dust_ratio(dust: f64, gas: f64) -> f64 {
    if dust > 0.0 && gas > 0.0 { (dust / gas).min(1e100) } else { 0.0 }
}
fn shape(r: f64, rc: f64, exponent: f64) -> f64 {
    let x = r / rc;
    x.powf(-exponent) * (-(x.powf(2.0 - exponent))).exp()
}
fn simpson_log<F: Fn(f64) -> f64>(f: F, inner: f64, outer: f64) -> f64 {
    let n = 2048usize;
    let a = inner.ln();
    let h = (outer.ln() - a) / n as f64;
    let mut sum = f(inner) + f(outer);
    for i in 1..n {
        let r = (a + h * i as f64).exp();
        sum += if i % 2 == 0 { 2.0 } else { 4.0 } * f(r);
    }
    sum * h / 3.0
}
fn disk_temperature(r: f64, d: &DiskModelParameters, accretion: f64) -> (f64, f64) {
    let irradiation4 = d.irradiation_factor * d.stellar_luminosity_w /
        (4.0 * PI * SIGMA_SB * r * r);
    let boundary = (1.0 - (d.stellar_radius_m / r).sqrt()).max(0.0);
    let viscous4 = if accretion > 0.0 {
        3.0 * G * d.stellar_mass_kg * accretion * boundary /
            (8.0 * PI * SIGMA_SB * r.powi(3))
    } else { 0.0 };
    (irradiation4.powf(0.25), (irradiation4 + viscous4).powf(0.25))
}
fn solve_tridiagonal(lower: &[f64], diagonal: &[f64], upper: &[f64], rhs: &[f64]) -> Result<Vec<f64>, String> {
    let n = diagonal.len();
    if n == 0 { return Err("Implicit disk solve requires at least one cell.".into()); }
    let mut c = vec![0.0; n];
    let mut d = vec![0.0; n];
    let mut pivot = diagonal[0];
    if !pivot.is_finite() || pivot <= 0.0 { return Err("Implicit disk solve has an invalid pivot.".into()); }
    if n > 1 { c[0] = upper[0] / pivot; }
    d[0] = rhs[0] / pivot;
    for i in 1..n {
        pivot = diagonal[i] - lower[i] * c[i - 1];
        if !pivot.is_finite() || pivot <= 0.0 { return Err("Implicit disk solve lost diagonal dominance.".into()); }
        if i + 1 < n { c[i] = upper[i] / pivot; }
        d[i] = (rhs[i] - lower[i] * d[i - 1]) / pivot;
    }
    let mut result = vec![0.0; n];
    result[n - 1] = d[n - 1];
    for i in (0..n - 1).rev() { result[i] = d[i] - c[i] * result[i + 1]; }
    let scale = result.iter().fold(1.0_f64, |m, x| m.max(x.abs()));
    for x in &mut result {
        if !x.is_finite() || *x < -scale * 1e-12 {
            return Err("Implicit disk solve produced a non-physical surface density.".into());
        }
        if *x < 0.0 { *x = 0.0; }
    }
    Ok(result)
}


/// Conservative backward-Euler upwind transport on a radial finite-volume mesh.
fn implicit_upwind_radial_transport(
    surface_density: &[f64], cells: &[Cell], edges: &[f64],
    radial_velocity: &[f64], inner_boundary_velocity: f64, dt: f64,
) -> Result<(Vec<f64>, f64), String> {
    let n = cells.len();
    if n == 0 || surface_density.len() != n || radial_velocity.len() != n
        || edges.len() != n + 1 || !dt.is_finite() || dt <= 0.0
        || !inner_boundary_velocity.is_finite()
        || surface_density.iter().any(|x| !x.is_finite() || *x < 0.0)
        || radial_velocity.iter().any(|x| !x.is_finite()) {
        return Err("Implicit radial transport received invalid mesh, state, or timestep data.".into());
    }
    let mut lower = vec![0.0; n];
    let mut diagonal = vec![0.0; n];
    let mut upper = vec![0.0; n];
    let mut rhs = vec![0.0; n];
    for i in 0..n {
        diagonal[i] = cells[i].area;
        rhs[i] = surface_density[i] * cells[i].area;
    }
    let inner_coefficient = if inner_boundary_velocity < 0.0 {
        2.0 * PI * edges[0] * -inner_boundary_velocity
    } else { 0.0 };
    // Surface density is the unknown; keep the boundary flux coefficient
    // in the same area units as the finite-volume cell mass term.
    diagonal[0] += dt * inner_coefficient;
    for edge in 1..n {
        let left = edge - 1;
        let right = edge;
        let velocity = 0.5 * (radial_velocity[left] + radial_velocity[right]);
        let inward_flux = -2.0 * PI * edges[edge] * velocity;
        if inward_flux > 0.0 {
            // The unknowns are surface densities; face transport therefore
            // multiplies sigma directly, while cell area stays on the mass term.
            diagonal[right] += dt * inward_flux;
            upper[left] -= dt * inward_flux;
        } else if inward_flux < 0.0 {
            let outward_flux = -inward_flux;
            diagonal[left] += dt * outward_flux;
            lower[right] -= dt * outward_flux;
        }
    }
    let next_mass = solve_tridiagonal(&lower, &diagonal, &upper, &rhs)?;
    // The linear system is assembled directly for surface density:
    // area * sigma_new + dt * boundary_fluxes = area * sigma_old.
    // Its solution is already sigma, not cell mass.
    let next_density = next_mass;
    let accreted = dt * inner_coefficient * next_density[0];
    if !accreted.is_finite() || accreted < 0.0
        || next_density.iter().any(|x| !x.is_finite() || *x < 0.0) {
        return Err("Implicit radial transport produced a non-physical state.".into());
    }
    Ok((next_density, accreted))
}

pub struct RadialDiskEvolution {
    disk: DiskModelParameters,
    gas_normalization: f64,
    dust_normalization: f64,
    options: DiskEvolutionOptions,
    edges: Vec<f64>,
    cells: Vec<Cell>,
    gas: Vec<f64>,
    dust: Vec<f64>,
    stokes: Vec<f64>,
    initial_gas: f64,
    initial_dust: f64,
    elapsed: f64,
    accreted_gas: f64,
    accreted_dust: f64,
    wind_gas: f64,
    wind_dust: f64,
    planet_gas: f64,
    planetesimal_dust: f64,
    planet_dust: f64,
    accretion_rate: f64,
}
impl RadialDiskEvolution {
    pub fn new(input: RadialDiskEvolutionInput) -> Result<Self, String> {
        let d = &input.disk;
        for (v,n) in [
            (d.stellar_mass_kg,"stellarMassKg"),(d.stellar_luminosity_w,"stellarLuminosityW"),
            (d.disk_mass_kg,"diskMassKg"),(d.inner_radius_m,"innerRadiusM"),
            (d.outer_radius_m,"outerRadiusM"),(d.characteristic_radius_m,"characteristicRadiusM"),
            (d.gas_to_dust_ratio,"gasToDustRatio"),(d.alpha_viscosity,"alphaViscosity"),
            (d.irradiation_factor,"irradiationFactor"),(d.mean_molecular_weight,"meanMolecularWeight"),
            (d.stellar_radius_m,"stellarRadiusM"),(d.water_condensation_temperature_k,"waterCondensationTemperatureK"),
            (d.dust_stokes_number,"dustStokesNumber")
        ] { positive(v,n)?; }
        nonnegative(d.accretion_rate_kg_per_second,"accretionRateKgPerSecond")?;
        if d.outer_radius_m <= d.inner_radius_m || d.inner_radius_m <= d.stellar_radius_m ||
            d.characteristic_radius_m < d.inner_radius_m || d.characteristic_radius_m > d.outer_radius_m {
            return Err("Disk radii or characteristicRadiusM are inconsistent.".into());
        }
        if !(0.0 < d.surface_density_exponent && d.surface_density_exponent < 2.0) ||
            !(-2.0..=1.5).contains(&d.metallicity_dex) || d.alpha_viscosity > 1.0 ||
            d.dust_stokes_number > 10.0 {
            return Err("Disk exponent, metallicity, viscosity, or Stokes number is outside its valid range.".into());
        }
        let o = &input.options;
        nonnegative(o.photoevaporation_rate_kg_per_second,"photoevaporationRateKgPerSecond")?;
        positive(o.photoevaporation_log_width,"photoevaporationLogWidth")?;
        positive(o.maximum_time_step_seconds,"maximumTimeStepSeconds")?;
        positive(o.stability_factor,"stabilityFactor")?;
        if o.stability_factor > 0.4 || o.maximum_substeps == 0 {
            return Err("stabilityFactor must be <= 0.4 and maximumSubsteps must be positive.".into());
        }
        let wind_radius = o.photoevaporation_radius_m.unwrap_or(d.characteristic_radius_m);
        if o.photoevaporation_rate_kg_per_second > 0.0 {
            positive(wind_radius, "photoevaporationRadiusM")?;
            if wind_radius < d.inner_radius_m || wind_radius > d.outer_radius_m {
                return Err("photoevaporationRadiusM must lie inside the disk.".into());
            }
        }
        for (i,b) in o.pressure_bumps.iter().enumerate() {
            positive(b.radius_m,&format!("pressureBumps[{i}].radiusM"))?;
            positive(b.width_m,&format!("pressureBumps[{i}].widthM"))?;
            if !(0.0..=5.0).contains(&b.amplitude) || b.radius_m < d.inner_radius_m || b.radius_m > d.outer_radius_m {
                return Err(format!("pressureBumps[{i}] is outside its valid range."));
            }
        }
        let effective_gtd = d.gas_to_dust_ratio / 10f64.powf(d.metallicity_dex);
        let dust_mass = d.disk_mass_kg / (1.0 + effective_gtd);
        let gas_mass = d.disk_mass_kg - dust_mass;
        let gas_norm = gas_mass / (2.0 * PI * simpson_log(
            |r| shape(r,d.characteristic_radius_m,d.surface_density_exponent) * r * r,
            d.inner_radius_m,d.outer_radius_m));
        let dust_norm = dust_mass / (2.0 * PI * simpson_log(
            |r| shape(r,d.characteristic_radius_m,d.surface_density_exponent) * r * r,
            d.inner_radius_m,d.outer_radius_m));
        let mut edges = Vec::with_capacity(CELLS+1);
        for i in 0..=CELLS {
            edges.push(d.inner_radius_m * (d.outer_radius_m/d.inner_radius_m).powf(i as f64/CELLS as f64));
        }
        let cells: Vec<Cell> = (0..CELLS).map(|i| {
            let inner=edges[i]; let outer=edges[i+1];
            Cell { inner, outer, centre:(inner*outer).sqrt(),
                area:PI*(outer*outer-inner*inner), width:outer-inner }
        }).collect();
        let annulus_average = |cell: &Cell, norm: f64| {
            let mid=0.5*(cell.inner+cell.outer);
            let f=|r:f64| norm*shape(r,d.characteristic_radius_m,d.surface_density_exponent)*r;
            let integral=2.0*PI*(cell.outer-cell.inner)*(f(cell.inner)+4.0*f(mid)+f(cell.outer))/6.0;
            integral/cell.area
        };
        let gas = if input.initial.gas_surface_density_kg_m2.is_empty() {
            cells.iter().map(|c|annulus_average(c,gas_norm)).collect()
        } else { input.initial.gas_surface_density_kg_m2.clone() };
        let dust = if input.initial.dust_surface_density_kg_m2.is_empty() {
            cells.iter().map(|c|annulus_average(c,dust_norm)).collect()
        } else { input.initial.dust_surface_density_kg_m2.clone() };
        let stokes = if input.initial.dust_stokes_number.is_empty() {
            vec![d.dust_stokes_number;CELLS]
        } else { input.initial.dust_stokes_number.clone() };
        if gas.len()!=CELLS || dust.len()!=CELLS || stokes.len()!=CELLS {
            return Err("Initial gas, dust, and Stokes profiles must contain exactly 128 cells.".into());
        }
        if gas.iter().any(|x|!x.is_finite()||*x<=0.0) ||
            dust.iter().any(|x|!x.is_finite()||*x<0.0) ||
            stokes.iter().any(|x|!x.is_finite()||*x<=0.0||*x>1.0) {
            return Err("Initial disk profiles contain invalid values.".into());
        }
        let mass = |v:&[f64]| v.iter().zip(&cells).map(|(s,c)|s*c.area).sum::<f64>();
        let initial_gas=mass(&gas); let initial_dust=mass(&dust);
        let initial_accretion_rate=d.accretion_rate_kg_per_second;
        Ok(Self { disk:input.disk, gas_normalization:gas_norm, dust_normalization:dust_norm, options:input.options, edges, cells, gas,dust,stokes,
            initial_gas,initial_dust,elapsed:0.0,accreted_gas:0.0,accreted_dust:0.0,
            wind_gas:0.0,wind_dust:0.0,planet_gas:0.0,planetesimal_dust:0.0,
            planet_dust:0.0,accretion_rate:initial_accretion_rate })
    }
    /// Point-sampled initial gas/dust surface density, matching TypeScript DiskModel.surfaceDensityAt().
    pub fn surface_density_at(&self, radius_m: f64) -> Result<(f64, f64), String> {
        positive(radius_m, "radiusM")?;
        if radius_m < self.disk.inner_radius_m || radius_m > self.disk.outer_radius_m {
            return Err("radiusM must lie inside the disk boundaries.".into());
        }
        let profile = shape(radius_m, self.disk.characteristic_radius_m, self.disk.surface_density_exponent);
        Ok((self.gas_normalization * profile, self.dust_normalization * profile))
    }

    /// Returns (irradiation temperature, total temperature), matching TypeScript temperatureComponents().
    pub fn temperature_components_at(&self, radius_m: f64) -> Result<(f64, f64), String> {
        positive(radius_m, "radiusM")?;
        if radius_m < self.disk.inner_radius_m || radius_m > self.disk.outer_radius_m {
            return Err("radiusM must lie inside the disk boundaries.".into());
        }
        Ok(disk_temperature(radius_m, &self.disk, self.accretion_rate))
    }

    /// Reference-disk temperature (fixed initial accretion rate), matching TypeScript DiskModel.stateAt().
    pub fn reference_temperature_components_at(&self, radius_m: f64) -> Result<(f64, f64), String> {
        positive(radius_m, "radiusM")?;
        if radius_m < self.disk.inner_radius_m || radius_m > self.disk.outer_radius_m {
            return Err("radiusM must lie inside the disk boundaries.".into());
        }
        Ok(disk_temperature(radius_m, &self.disk, self.disk.accretion_rate_kg_per_second))
    }

    /// Pressure-supported gas orbital velocity, matching TypeScript DiskModel.stateAt().
    pub fn gas_orbital_velocity_at(&self, radius_m: f64) -> Result<f64, String> {
        let (_, temperature) = self.temperature_components_at(radius_m)?;
        let sound_speed = (KB * temperature /
            (self.disk.mean_molecular_weight * MP)).sqrt();
        let angular_frequency = (G * self.disk.stellar_mass_kg / radius_m.powi(3)).sqrt();
        let keplerian = (G * self.disk.stellar_mass_kg / radius_m).sqrt();
        let epsilon = 1e-3;
        let lower = (radius_m * (1.0 - epsilon)).max(self.disk.inner_radius_m);
        let upper = (radius_m * (1.0 + epsilon)).min(self.disk.outer_radius_m);
        let local_shape = shape(
            radius_m,
            self.disk.characteristic_radius_m,
            self.disk.surface_density_exponent,
        );
        // The exponential taper can enter a very low-density outer tail
        // where the thin-disk circular-orbit approximation ceases to be valid:
        // its formal pressure correction may become zero or negative even
        // though the residual gas is dynamically negligible. The 2-D hydro
        // solver applies its density floor there, so initialize these cells
        // with the Keplerian limit rather than rejecting the whole star system.
        // The cutoff is relative to the characteristic surface-density scale,
        // not an absolute density, and leaves the dynamically important disk
        // (Sigma/Sigma_c >= 1e-6) on the full pressure-supported calculation.
        if !local_shape.is_finite() || local_shape <= 1.0e-6 {
            return Ok(keplerian);
        }
        // Work in log-pressure space so very low, but still dynamically
        // relevant, surface densities do not underflow before differentiation.
        let log_pressure_at = |radius: f64| {
            let (_, local_temperature) = disk_temperature(radius, &self.disk, self.accretion_rate);
            let local_sound = (KB * local_temperature /
                (self.disk.mean_molecular_weight * MP)).sqrt();
            let x = radius / self.disk.characteristic_radius_m;
            self.gas_normalization.ln()
                - self.disk.surface_density_exponent * x.ln()
                - x.powf(2.0 - self.disk.surface_density_exponent)
                + local_sound.ln()
                + 0.5 * (G * self.disk.stellar_mass_kg / radius.powi(3)).ln()
                - 0.5 * (2.0 * PI).ln()
        };
        let pressure_gradient = if lower == upper { 0.0 } else {
            (log_pressure_at(upper) - log_pressure_at(lower)) /
                (upper.ln() - lower.ln())
        };
        let correction = 1.0 + pressure_gradient * (sound_speed / keplerian).powi(2);
        if !correction.is_finite() || correction <= 0.0 {
            return Err(format!(
                "Disk pressure support is non-physical at r={radius_m:.6e} m (Sigma/Sigma_c={local_shape:.3e}, dlnP/dlnr={pressure_gradient:.3e}, H/r={:.3e}, correction={correction:.3e}).",
                sound_speed / keplerian,
            ));
        }
        let _ = angular_frequency;
        Ok(keplerian * correction.sqrt())
    }

    fn mass(&self, values:&[f64])->f64 {
        values.iter().zip(&self.cells).map(|(s,c)|s*c.area).sum()
    }
    fn wind_weights(&self)->Vec<f64> {
        let radius=self.options.photoevaporation_radius_m.unwrap_or(self.disk.characteristic_radius_m);
        let width=self.options.photoevaporation_log_width;
        self.cells.iter().map(|c|(-0.5*((c.centre/radius).ln()/width).powi(2)).exp()*c.area).collect()
    }
    fn derive(&self)->Fields {
        let n=self.cells.len();
        let mut temperature=vec![0.0;n]; let mut sound=vec![0.0;n]; let mut viscosity=vec![0.0;n];
        let mut pressure=vec![0.0;n]; let mut pressure_gradient=vec![0.0;n];
        let mut gas_flux=vec![0.0;n+1]; let mut gas_velocity=vec![0.0;n];
        let mut dust_velocity=vec![0.0;n]; let mut dust_diffusivity=vec![0.0;n];
        let mut gas_pressure_velocity=vec![0.0;n]; let mut gas_viscous_factor=vec![0.0;n];
        let mut toomre_q=vec![0.0;n];
        let mu=self.disk.mean_molecular_weight*MP;
        for i in 0..n {
            let r=self.cells[i].centre;
            let (irr,t)=disk_temperature(r,&self.disk,self.accretion_rate);
            temperature[i]=t;
            sound[i]=(KB*t/mu).sqrt();
            let omega=(G*self.disk.stellar_mass_kg/r.powi(3)).sqrt();
            viscosity[i]=self.disk.alpha_viscosity*sound[i]*sound[i]/omega;
            pressure[i]=self.gas[i]*sound[i]*omega/(2.0*PI).sqrt();
            toomre_q[i]=if self.gas[i]>0.0 {sound[i]*omega/(PI*G*self.gas[i])} else {f64::MAX};
            let _=irr;
        }
        for i in 0..n {
            let left=i.saturating_sub(1); let right=(i+1).min(n-1);
            pressure_gradient[i]=if left==right {0.0} else {
                (pressure[right].max(1e-300).ln()-pressure[left].max(1e-300).ln())/
                    (self.cells[right].centre.ln()-self.cells[left].centre.ln())
            };
            for b in &self.options.pressure_bumps {
                let delta=self.cells[i].centre-b.radius_m;
                pressure_gradient[i]+=-b.amplitude*delta/(b.width_m*b.width_m)*self.cells[i].centre*
                    (-0.5*(delta/b.width_m).powi(2)).exp();
            }
        }
        let torque:Vec<f64>=(0..n).map(|i|viscosity[i]*self.gas[i]*self.cells[i].centre.sqrt()).collect();
        let first=&self.cells[0];
        gas_flux[0]=6.0*PI*first.inner.sqrt()*torque[0]/
            (first.centre-self.disk.stellar_radius_m).max(first.width*0.25);
        for edge in 1..n {
            gas_flux[edge]=6.0*PI*self.edges[edge].sqrt()*(torque[edge]-torque[edge-1])/
                (self.cells[edge].centre-self.cells[edge-1].centre);
        }
        for i in 0..n {
            let r=self.cells[i].centre;
            let mean_flux=0.5*(gas_flux[i]+gas_flux[i+1]);
            let raw_viscous=if self.gas[i]>0.0 {-mean_flux/(2.0*PI*r*self.gas[i])} else {0.0};
            let viscous=if raw_viscous.is_finite(){clamp(raw_viscous,-sound[i],sound[i])}else{-mean_flux.signum()*sound[i]};
            let st=self.stokes[i]; let vk=(G*self.disk.stellar_mass_kg/r).sqrt();
            let eta=-0.5*(sound[i]/vk).powi(2)*pressure_gradient[i];
            let eps=dust_ratio(self.dust[i],self.gas[i]);
            let denominator=(1.0+eps).powi(2)+st*st;
            let vf=(1.0+eps+st*st)/denominator;
            let pressure_gas=2.0*eps*st*eta*vk/denominator;
            let raw_gas=vf*viscous+pressure_gas;
            let raw_dust=((1.0+eps)*viscous-2.0*st*eta*vk)/denominator;
            gas_viscous_factor[i]=vf;
            gas_pressure_velocity[i]=if pressure_gas.is_finite(){clamp(pressure_gas,-sound[i],sound[i])}else{-eta.signum()*sound[i]};
            gas_velocity[i]=if raw_gas.is_finite(){clamp(raw_gas,-sound[i],sound[i])}else{-mean_flux.signum()*sound[i]};
            dust_velocity[i]=if raw_dust.is_finite(){clamp(raw_dust,-sound[i],sound[i])}else{-eta.signum()*sound[i]};
            dust_diffusivity[i]=viscosity[i]/(1.0+st*st);
        }
        gas_flux[0]=(-2.0*PI*self.edges[0]*self.gas[0]*gas_velocity[0]).max(0.0);
        for edge in 1..n {
            let mass_velocity=0.5*(self.gas[edge-1]*gas_velocity[edge-1]+self.gas[edge]*gas_velocity[edge]);
            gas_flux[edge]=-2.0*PI*self.edges[edge]*mass_velocity;
        }
        Fields {temperature,viscosity,pressure_gradient,gas_flux,dust_velocity,
            dust_diffusivity,gas_pressure_velocity,gas_viscous_factor,toomre_q}
    }
    fn stable_dt(&self, _fields: &Fields) -> f64 {
        // Gas advection, dust drift, dust diffusion and viscous transport are
        // all advanced with conservative backward-Euler operators. An explicit
        // radial CFL bound is therefore not a stability requirement and can
        // force hundreds of thousands of redundant global steps in compact,
        // low-mass-star disks. Keep the configured maximum step as the temporal
        // accuracy control; inventory-limited sinks cannot overdraw a cell.
        self.options.maximum_time_step_seconds
    }
    fn advance_viscosity(&mut self,dt:f64,f:&Fields)->Result<f64,String>{
        let n=self.cells.len(); let mut lower=vec![0.0;n]; let mut diagonal=vec![0.0;n];
        let mut upper=vec![0.0;n]; let mut rhs=vec![0.0;n];
        let b:Vec<f64>=(0..n).map(|i|f.viscosity[i]*self.cells[i].centre.sqrt()).collect();
        let mut face=vec![0.0;n+1];
        for edge in 1..n {
            let factor=0.5*(f.gas_viscous_factor[edge-1]+f.gas_viscous_factor[edge]);
            face[edge]=6.0*PI*self.edges[edge].sqrt()*factor/
                (self.cells[edge].centre-self.cells[edge-1].centre);
        }
        let first=&self.cells[0];
        let distance=(first.centre-self.disk.stellar_radius_m).max(first.width*0.25);
        face[0]=6.0*PI*first.inner.sqrt()*f.gas_viscous_factor[0]/distance;
        for i in 0..n {
            let c=&self.cells[i]; let left=face[i]; let right=face[i+1];
            diagonal[i]=c.area+dt*(left+right)*b[i];
            if i>0 {lower[i]=-dt*left*b[i-1];}
            if i+1<n {upper[i]=-dt*right*b[i+1];}
            rhs[i]=self.gas[i]*c.area;
        }
        let next=solve_tridiagonal(&lower,&diagonal,&upper,&rhs)?;
        let accreted=dt*face[0]*b[0]*next[0];
        self.gas=next;
        Ok(accreted)
    }
    fn advance_dust_diffusion(&mut self,dt:f64,f:&Fields)->Result<(),String>{
        let n=self.cells.len(); let mut lower=vec![0.0;n]; let mut diagonal=vec![0.0;n];
        let mut upper=vec![0.0;n]; let mut rhs=vec![0.0;n];
        let gas:Vec<f64>=self.gas.iter().map(|x|x.max(1e-100)).collect();
        let mut face=vec![0.0;n+1];
        for edge in 1..n {
            let diffusivity=0.5*(f.dust_diffusivity[edge-1]+f.dust_diffusivity[edge]);
            let gas_sigma=0.5*(gas[edge-1]+gas[edge]);
            face[edge]=2.0*PI*self.edges[edge]*diffusivity*gas_sigma/
                (self.cells[edge].centre-self.cells[edge-1].centre);
        }
        for i in 0..n {
            let c=&self.cells[i]; let left=face[i]; let right=face[i+1];
            diagonal[i]=c.area+dt*(left+right)/gas[i];
            if i>0 {lower[i]=-dt*left/gas[i-1];}
            if i+1<n {upper[i]=-dt*right/gas[i+1];}
            rhs[i]=self.dust[i]*c.area;
        }
        self.dust=solve_tridiagonal(&lower,&diagonal,&upper,&rhs)?;
        Ok(())
    }
    fn advance_step(&mut self, dt: f64, f: &Fields) -> Result<(), String> {
        let viscous_accreted = self.advance_viscosity(dt, f)?;
        self.advance_dust_diffusion(dt, f)?;
        let (next_gas, advective_gas_accreted) = implicit_upwind_radial_transport(
            &self.gas, &self.cells, &self.edges, &f.gas_pressure_velocity,
            f.gas_pressure_velocity[0], dt,
        )?;
        let total_gas_rate = (viscous_accreted + advective_gas_accreted) / dt;
        let dust_inner_velocity = if total_gas_rate > 0.0 && next_gas[0] > 0.0 {
            -total_gas_rate / (2.0 * PI * self.edges[0] * next_gas[0])
        } else { 0.0 };
        let (next_dust, advective_dust_accreted) = implicit_upwind_radial_transport(
            &self.dust, &self.cells, &self.edges, &f.dust_velocity,
            dust_inner_velocity, dt,
        )?;
        let weights = self.wind_weights();
        let weight_sum: f64 = weights.iter().sum();
        let mut wind_gas = 0.0;
        let mut wind_dust = 0.0;
        let mut final_gas = vec![0.0; self.cells.len()];
        let mut final_dust = vec![0.0; self.cells.len()];
        for i in 0..self.cells.len() {
            let area = self.cells[i].area;
            let gas_mass = next_gas[i] * area;
            let dust_mass = next_dust[i] * area;
            let requested = if weight_sum > 0.0 {
                self.options.photoevaporation_rate_kg_per_second * weights[i] / weight_sum * dt
            } else { 0.0 };
            let gas_loss = gas_mass.min(requested);
            let dust_loss = dust_mass.min(gas_loss * dust_ratio(dust_mass, gas_mass));
            final_gas[i] = (gas_mass - gas_loss).max(0.0) / area;
            final_dust[i] = (dust_mass - dust_loss).max(0.0) / area;
            wind_gas += gas_loss;
            wind_dust += dust_loss;
        }
        let accreted_gas = viscous_accreted + advective_gas_accreted;
        self.gas = final_gas;
        self.dust = final_dust;
        self.accreted_gas += accreted_gas;
        self.accreted_dust += advective_dust_accreted;
        self.wind_gas += wind_gas;
        self.wind_dust += wind_dust;
        self.accretion_rate = accreted_gas / dt;
        Ok(())
    }
    fn snow_line(&self,temperature:&[f64])->Option<f64>{
        let target=self.disk.water_condensation_temperature_k;
        for i in 0..temperature.len().saturating_sub(1){
            if temperature[i]>=target&&temperature[i+1]<target{
                let inner=self.cells[i].centre;let outer=self.cells[i+1].centre;
                let fraction=(target-temperature[i])/(temperature[i+1]-temperature[i]);
                return Some(inner*(outer/inner).powf(fraction));
            }
        }
        None
    }
    pub fn advance(&mut self,duration:f64)->Result<DiskEvolutionSnapshot,String>{
        positive(duration,"durationSeconds")?;
        let mut remaining=duration;let mut steps=0usize;
        while remaining>(1e-9_f64).max(duration*1e-14){
            if steps>=self.options.maximum_substeps{return Err("Disk evolution exceeded maximumSubsteps; split the requested interval.".into());}
            let fields=self.derive();
            let dt=remaining.min(self.options.maximum_time_step_seconds).min(self.stable_dt(&fields));
            if !dt.is_finite()||dt<=0.0{return Err("Disk evolution produced an invalid timestep.".into());}
            self.advance_step(dt,&fields)?;
            remaining-=dt;self.elapsed+=dt;steps+=1;
        }
        Ok(self.snapshot())
    }
    pub fn disperse_gas(&mut self)->DiskEvolutionSnapshot{
        let mass=self.mass(&self.gas);
        if mass>0.0{self.gas.fill(0.0);self.wind_gas+=mass;self.accretion_rate=0.0;}
        self.snapshot()
    }
    pub fn set_dust_stokes_profile(&mut self,values:Vec<f64>)->Result<(),String>{
        if values.len()!=CELLS||values.iter().any(|x|!x.is_finite()||*x<=0.0||*x>1.0){
            return Err("Dust Stokes profile must contain 128 finite values in (0, 1].".into());
        }
        self.stokes=values;Ok(())
    }

    /// TypeScript ProtoplanetaryDisk::stateAt pressure gradient, evaluated on
    /// the unperturbed analytic profile rather than live zonal/condensation bumps.
    pub fn unperturbed_pressure_gradient_at(&self, radius_m: f64) -> Result<f64, String> {
        if !radius_m.is_finite() || radius_m < self.disk.inner_radius_m
            || radius_m > self.disk.outer_radius_m {
            return Err("Unperturbed pressure-gradient radius must lie inside the disk.".into());
        }
        let pressure_at = |radius: f64| {
            let (_, temperature) = disk_temperature(
                radius, &self.disk, self.disk.accretion_rate_kg_per_second,
            );
            let sound_speed = (KB * temperature
                / (self.disk.mean_molecular_weight * MP)).sqrt();
            let omega = (G * self.disk.stellar_mass_kg / radius.powi(3)).sqrt();
            let surface_density = self.gas_normalization * shape(
                radius, self.disk.characteristic_radius_m,
                self.disk.surface_density_exponent,
            );
            surface_density * sound_speed * omega / (2.0 * PI).sqrt()
        };
        let epsilon = 1.0e-3;
        let lower_radius = (radius_m * (1.0 - epsilon)).max(self.disk.inner_radius_m);
        let upper_radius = (radius_m * (1.0 + epsilon)).min(self.disk.outer_radius_m);
        if lower_radius == upper_radius { return Ok(0.0); }
        let lower = pressure_at(lower_radius);
        let upper = pressure_at(upper_radius);
        if lower <= 0.0 || upper <= 0.0 || !lower.is_finite() || !upper.is_finite() {
            return Err("Unperturbed midplane pressure is not finite and positive.".into());
        }
        Ok((upper.ln() - lower.ln()) / (upper_radius.ln() - lower_radius.ln()))
    }
    pub fn accrete_gas_at_radii(&mut self,requests:Vec<GasAccretionRequest>)->Result<AccretionResult,String>{
        let mut ids=std::collections::HashSet::new();
        let mut allocations=Vec::new();
        let mut groups:std::collections::BTreeMap<usize,Vec<usize>>=std::collections::BTreeMap::new();
        for (index,r) in requests.iter().enumerate(){
            if r.id.trim().is_empty()||!ids.insert(r.id.clone()){return Err("Gas accretion request IDs must be non-empty and unique.".into());}
            positive(r.radius_m,"gas accretion radius")?;nonnegative(r.requested_mass_kg,"requested gas mass")?;
            if r.radius_m<self.edges[0]||r.radius_m>self.edges[CELLS]{return Err("Gas accretion radius must lie inside the disk.".into());}
            let cell=(0..CELLS).find(|i|r.radius_m>=self.cells[*i].inner&&r.radius_m<self.cells[*i].outer).unwrap_or(CELLS-1);
            groups.entry(cell).or_default().push(index);
            allocations.push(AccretionAllocation{id:r.id.clone(),cell_index:cell,requested_mass_kg:r.requested_mass_kg,accreted_mass_kg:0.0});
        }
        let mut requested=0.0;let mut accepted=0.0;
        for (cell,indices) in groups{
            let available=self.gas[cell]*self.cells[cell].area;
            let req:f64=indices.iter().map(|i|requests[*i].requested_mass_kg).sum();
            let take=available.min(req);let fraction=if req>0.0{take/req}else{0.0};
            self.gas[cell]=(available-take)/self.cells[cell].area;
            for i in indices{allocations[i].accreted_mass_kg=requests[i].requested_mass_kg*fraction;}
            requested+=req;accepted+=take;
        }
        self.planet_gas+=accepted;
        Ok(AccretionResult{total_requested_mass_kg:requested,total_accreted_mass_kg:accepted,allocations})
    }
    fn transfer_dust(&mut self,requests:Vec<DustTransferRequest>,planetesimals:bool)->Result<AccretionResult,String>{
        let mut ids=std::collections::HashSet::new();let mut allocations=Vec::new();
        let mut groups:std::collections::BTreeMap<usize,Vec<usize>>=std::collections::BTreeMap::new();
        for(i,r)in requests.iter().enumerate(){
            if r.id.trim().is_empty()||!ids.insert(r.id.clone()){return Err("Dust transfer request IDs must be non-empty and unique.".into());}
            if r.cell_index>=CELLS{return Err("Dust transfer cellIndex must identify a modeled annulus.".into());}
            nonnegative(r.requested_mass_kg,"requested dust mass")?;
            groups.entry(r.cell_index).or_default().push(i);
            allocations.push(AccretionAllocation{id:r.id.clone(),cell_index:r.cell_index,requested_mass_kg:r.requested_mass_kg,accreted_mass_kg:0.0});
        }
        let mut requested=0.0;let mut accepted=0.0;
        for(cell,indices)in groups{
            let available=self.dust[cell]*self.cells[cell].area;
            let req:f64=indices.iter().map(|i|requests[*i].requested_mass_kg).sum();
            let take=available.min(req);let fraction=if req>0.0{take/req}else{0.0};
            self.dust[cell]=(available-take)/self.cells[cell].area;
            for i in indices{allocations[i].accreted_mass_kg=requests[i].requested_mass_kg*fraction;}
            requested+=req;accepted+=take;
        }
        if planetesimals{self.planetesimal_dust+=accepted}else{self.planet_dust+=accepted}
        Ok(AccretionResult{total_requested_mass_kg:requested,total_accreted_mass_kg:accepted,allocations})
    }
    pub fn accrete_dust_at_cells(&mut self,r:Vec<DustTransferRequest>)->Result<AccretionResult,String>{self.transfer_dust(r,false)}
    pub fn transfer_dust_to_planetesimals_at_cells(&mut self,r:Vec<DustTransferRequest>)->Result<AccretionResult,String>{self.transfer_dust(r,true)}
    /// Apply conservative planet-driven gap carving and redistribute displaced material
    /// into the neighbouring disk shoulders instead of deleting disk mass.
    pub fn apply_planet_gap_feedback(
        &mut self,
        planets: &[(f64, f64)],
        alpha_viscosity: f64,
        duration_seconds: f64,
    ) -> Result<(f64, f64), String> {
        positive(alpha_viscosity, "gap-feedback alpha viscosity")?;
        positive(duration_seconds, "gap-feedback duration")?;
        if planets.iter().any(|(radius, mass)| !radius.is_finite() || *radius <= self.edges[0]
            || *radius >= self.edges[CELLS] || !mass.is_finite() || *mass <= 0.0) {
            return Err("Planet gap-feedback inputs must have positive finite masses and radii inside the disk.".into());
        }
        let temperature = self.derive().temperature;
        let mut redistributed_gas = 0.0;
        let mut redistributed_dust = 0.0;
        for &(radius, planet_mass) in planets {
            let cell = self.cells.iter().enumerate()
                .min_by(|(_, a), (_, b)| (a.centre-radius).abs().total_cmp(&(b.centre-radius).abs()))
                .map(|(index, _)| index).unwrap_or(0);
            let sound_speed = (KB * temperature[cell] / (self.disk.mean_molecular_weight * MP)).sqrt();
            let omega = (G * self.disk.stellar_mass_kg / radius.powi(3)).sqrt();
            let scale_height = sound_speed / omega;
            let aspect = (scale_height / radius).max(1e-4);
            let mass_ratio = planet_mass / self.disk.stellar_mass_kg;
            let hill = radius * (mass_ratio / 3.0).cbrt();
            let gap_parameter = mass_ratio.powi(2) / (alpha_viscosity * aspect.powi(5));
            let gap_depth = (1.0 / (1.0 + 0.04 * gap_parameter)).clamp(0.01, 1.0);
            let opening_timescale = aspect.powi(5)
                / (mass_ratio.powi(2) * omega).max(1e-30);
            let relaxation = (1.0 - (-duration_seconds / opening_timescale).exp()).clamp(0.0, 1.0);
            let width = (2.5 * hill).max(1.5 * scale_height).max(self.cells[cell].width);
            let mut redistribution_weights = vec![0.0; CELLS];
            for i in 0..CELLS {
                let distance = (self.cells[i].centre - radius).abs();
                if distance >= 1.25 * width {
                    let shoulder = (distance - 1.75 * width) / (0.8 * width);
                    redistribution_weights[i] = (-0.5 * shoulder * shoulder).exp() * self.cells[i].area;
                }
            }
            let weight_sum: f64 = redistribution_weights.iter().sum();
            if weight_sum <= 0.0 { continue; }
            let mut removed_gas = 0.0;
            let mut removed_dust = 0.0;
            let mut next_gas = self.gas.clone();
            let mut next_dust = self.dust.clone();
            for i in 0..CELLS {
                let normalized = (self.cells[i].centre - radius) / width;
                let carve = relaxation * (1.0 - gap_depth) * (-0.5 * normalized * normalized).exp();
                let gas_delta = self.gas[i] * carve;
                let dust_delta = self.dust[i] * carve;
                next_gas[i] -= gas_delta;
                next_dust[i] -= dust_delta;
                removed_gas += gas_delta * self.cells[i].area;
                removed_dust += dust_delta * self.cells[i].area;
            }
            for i in 0..CELLS {
                let fraction = redistribution_weights[i] / weight_sum;
                next_gas[i] += removed_gas * fraction / self.cells[i].area;
                next_dust[i] += removed_dust * fraction / self.cells[i].area;
            }
            self.gas = next_gas;
            self.dust = next_dust;
            redistributed_gas += removed_gas;
            redistributed_dust += removed_dust;
        }
        Ok((redistributed_gas, redistributed_dust))
    }
    pub fn summary(&self)->DiskEvolutionSummary{
        let gas=self.mass(&self.gas);let dust=self.mass(&self.dust);let f=self.derive();
        let unstable=f.toomre_q.iter().filter(|q|**q<1.0).count();
        DiskEvolutionSummary{elapsed_time_seconds:self.elapsed,initial_gas_mass_kg:self.initial_gas,
            planet_accreted_gas_kg:self.planet_gas,planetesimal_dust_transferred_kg:self.planetesimal_dust,
            planet_accreted_dust_kg:self.planet_dust,initial_dust_mass_kg:self.initial_dust,
            gas_mass_kg:gas,dust_mass_kg:dust,accreted_gas_kg:self.accreted_gas,
            accreted_dust_kg:self.accreted_dust,photoevaporated_gas_kg:self.wind_gas,
            photoevaporated_dust_kg:self.wind_dust,
            gas_mass_conservation_error_kg:self.initial_gas-gas-self.accreted_gas-self.wind_gas-self.planet_gas,
            dust_mass_conservation_error_kg:self.initial_dust-dust-self.accreted_dust-self.wind_dust-self.planetesimal_dust-self.planet_dust,
            stellar_accretion_rate_kg_per_second:self.accretion_rate,
            water_snow_line_radius_m:self.snow_line(&f.temperature),radial_cell_count:CELLS,
            gravitationally_unstable_cell_count:unstable}
    }
    pub fn snapshot(&self)->DiskEvolutionSnapshot{
        let f=self.derive();let unstable=f.toomre_q.iter().filter(|q|**q<1.0).count();
        DiskEvolutionSnapshot{elapsed_time_seconds:self.elapsed,gas_mass_kg:self.mass(&self.gas),
            planet_accreted_gas_kg:self.planet_gas,planetesimal_dust_transferred_kg:self.planetesimal_dust,
            planet_accreted_dust_kg:self.planet_dust,dust_mass_kg:self.mass(&self.dust),
            accreted_gas_kg:self.accreted_gas,accreted_dust_kg:self.accreted_dust,
            photoevaporated_gas_kg:self.wind_gas,photoevaporated_dust_kg:self.wind_dust,
            stellar_accretion_rate_kg_per_second:self.accretion_rate,
            water_snow_line_radius_m:self.snow_line(&f.temperature),radial_edges_m:self.edges.clone(),
            gas_radial_flux_kg_per_second:f.gas_flux,
            gas_surface_density_kg_m2:self.gas.clone(),dust_surface_density_kg_m2:self.dust.clone(),
            temperature_k:f.temperature,toomre_q:f.toomre_q,pressure_gradient:f.pressure_gradient,
            dust_stokes_number:self.stokes.clone(),dust_radial_velocity_m_per_second:f.dust_velocity,
            gravitationally_unstable_cell_count:unstable}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input()->RadialDiskEvolutionInput{
        RadialDiskEvolutionInput{
            disk:DiskModelParameters{stellar_mass_kg:1.98847e30,stellar_luminosity_w:3.828e26,
                disk_mass_kg:0.03*1.98847e30,inner_radius_m:0.05*1.495978707e11,
                outer_radius_m:100.0*1.495978707e11,characteristic_radius_m:30.0*1.495978707e11,
                surface_density_exponent:1.0,gas_to_dust_ratio:100.0,metallicity_dex:0.0,
                alpha_viscosity:1e-3,accretion_rate_kg_per_second:1e-8*1.98847e30/(365.25*86400.0),
                irradiation_factor:0.1,mean_molecular_weight:2.34,stellar_radius_m:6.957e8,
                water_condensation_temperature_k:170.0,dust_stokes_number:0.01},
            options:DiskEvolutionOptions{photoevaporation_rate_kg_per_second:1e10,
                photoevaporation_radius_m:None,photoevaporation_log_width:0.35,
                pressure_bumps:vec![],maximum_time_step_seconds:1e9,stability_factor:0.2,maximum_substeps:200000},
            initial:RadialDiskInitial::default()
        }
    }
    #[test]
    fn gas_orbital_velocity_uses_keplerian_limit_in_depleted_outer_tail() {
        let mut value = input();
        // Keep the entire initialized profile representable while placing the
        // outermost annuli in the low-density exponential taper.
        value.disk.characteristic_radius_m = 6.7 * 1.495978707e11;
        let disk = RadialDiskEvolution::new(value).unwrap();
        let radius = 99.0 * 1.495978707e11;
        let relative_surface_density = shape(
            radius,
            disk.disk.characteristic_radius_m,
            disk.disk.surface_density_exponent,
        );
        assert!(relative_surface_density > 0.0 && relative_surface_density <= 1.0e-6);
        let velocity = disk.gas_orbital_velocity_at(radius).unwrap();
        let keplerian = (G * disk.disk.stellar_mass_kg / radius).sqrt();
        assert!(velocity.is_finite() && velocity > 0.0);
        assert!((velocity - keplerian).abs() <= keplerian * 1.0e-12);
    }

    #[test]
    fn metallicity_scales_the_solar_reference_gas_to_dust_ratio_once() {
        let mut value = input();
        value.disk.gas_to_dust_ratio = 100.0;
        value.disk.metallicity_dex = 2.0_f64.log10();
        let disk = RadialDiskEvolution::new(value).unwrap();
        let summary = disk.summary();
        let actual = summary.gas_mass_kg / summary.dust_mass_kg;
        assert!((actual - 50.0).abs() < 1e-8, "expected 50:1 at twice-solar metallicity, got {actual}");
    }

    #[test]
    fn planet_gap_feedback_redistributes_gas_and_dust_without_losing_mass() {
        let mut disk = RadialDiskEvolution::new(input()).unwrap();
        let before = disk.summary();
        let before_snapshot = disk.snapshot();
        let (gas_redistributed, dust_redistributed) = disk.apply_planet_gap_feedback(
            &[(2.0 * 1.495978707e11, 30.0 * 5.9722e24)],
            1e-3, 1.0e9,
        ).unwrap();
        let after = disk.summary();
        let after_snapshot = disk.snapshot();
        assert!(gas_redistributed > 0.0);
        assert!(dust_redistributed > 0.0);
        assert!((before.gas_mass_kg - after.gas_mass_kg).abs() <= before.gas_mass_kg * 2e-12);
        assert!((before.dust_mass_kg - after.dust_mass_kg).abs() <= before.dust_mass_kg * 2e-12);
        assert_ne!(before_snapshot.gas_surface_density_kg_m2, after_snapshot.gas_surface_density_kg_m2);
        assert_ne!(before_snapshot.dust_surface_density_kg_m2, after_snapshot.dust_surface_density_kg_m2);
        assert!(after.gas_mass_conservation_error_kg.abs() <= after.initial_gas_mass_kg * 2e-9);
        assert!(after.dust_mass_conservation_error_kg.abs() <= after.initial_dust_mass_kg * 2e-9);
    }

    #[test]
    fn radial_mesh_initializes_positive_profiles_and_mass_ledger(){
        let s=RadialDiskEvolution::new(input()).unwrap();let snap=s.snapshot();let sum=s.summary();
        assert_eq!(snap.gas_surface_density_kg_m2.len(),128);
        assert_eq!(snap.dust_surface_density_kg_m2.len(),128);
        assert!(snap.gas_surface_density_kg_m2.iter().all(|x|x.is_finite()&&*x>0.0));
        assert!(sum.gas_mass_kg>0.0&&sum.dust_mass_kg>0.0);
        assert!(sum.gas_mass_conservation_error_kg.abs()<sum.initial_gas_mass_kg*1e-12);
        assert!(sum.dust_mass_conservation_error_kg.abs()<sum.initial_dust_mass_kg*1e-12);
    }
    #[test]
    fn empty_dust_cells_do_not_control_the_global_disk_timestep() {
        let mut value = input();
        value.initial.dust_surface_density_kg_m2 = vec![0.0; CELLS];
        let disk = RadialDiskEvolution::new(value).unwrap();
        let fields = disk.derive();
        assert_eq!(
            disk.stable_dt(&fields),
            disk.options.maximum_time_step_seconds,
            "dust drift in a dust-free disk must not impose an irrelevant CFL limit",
        );
    }

    #[test]
    fn implicit_radial_transport_uses_configured_accuracy_step_without_cfl_substeps() {
        let mut value = input();
        value.options.maximum_time_step_seconds = 1.0e9;
        value.options.maximum_substeps = 20;
        let mut disk = RadialDiskEvolution::new(value).unwrap();
        let fields = disk.derive();
        assert_eq!(
            disk.stable_dt(&fields),
            disk.options.maximum_time_step_seconds,
            "implicit radial transport must not inherit an explicit velocity CFL limit",
        );

        let duration = 1.0e10;
        let snapshot = disk.advance(duration).expect(
            "ten configured implicit steps must cover this finite evolution interval",
        );
        assert!((snapshot.elapsed_time_seconds - duration).abs() <= duration * 1.0e-12);
        let summary = disk.summary();
        assert!(summary.gas_mass_conservation_error_kg.abs()
            <= summary.initial_gas_mass_kg * 2.0e-9);
        assert!(summary.dust_mass_conservation_error_kg.abs()
            <= summary.initial_dust_mass_kg * 2.0e-9);
    }

    #[test]
    fn photoevaporation_does_not_geometrically_stall_in_low_density_wind_tails() {
        let mut value = input();
        value.disk.disk_mass_kg = 1.0e-5 * 1.98847e30;
        value.options.photoevaporation_rate_kg_per_second = 1.0e16;
        value.options.maximum_time_step_seconds = 1.0e8;
        value.options.maximum_substeps = 20_000;
        let mut disk = RadialDiskEvolution::new(value).unwrap();
        let duration = 1.0e10;
        let snapshot = disk.advance(duration).expect(
            "inventory-limited wind losses must reach the end of a finite interval",
        );
        assert!((snapshot.elapsed_time_seconds - duration).abs() <= duration * 1e-12);
        let summary = disk.summary();
        assert!(summary.photoevaporated_gas_kg > 0.0);
        assert!(summary.gas_mass_conservation_error_kg.abs()
            <= summary.initial_gas_mass_kg * 2e-9);
    }

    #[test]
    fn evolution_conserves_gas_and_dust_across_transport_and_wind(){
        let mut s=RadialDiskEvolution::new(input()).unwrap();
        s.advance(1e8).unwrap();let sum=s.summary();
        assert!(sum.gas_mass_conservation_error_kg.abs()<sum.initial_gas_mass_kg*2e-9,
            "gas ledger residual {}",sum.gas_mass_conservation_error_kg);
        assert!(sum.dust_mass_conservation_error_kg.abs()<sum.initial_dust_mass_kg*2e-9,
            "dust ledger residual {}",sum.dust_mass_conservation_error_kg);
        assert!(sum.photoevaporated_gas_kg>0.0);
    }
    #[test]
    fn accretion_and_planetesimal_transfers_are_bounded_by_local_inventory(){
        let mut s=RadialDiskEvolution::new(input()).unwrap();
        let before=s.summary();
        let gas=s.accrete_gas_at_radii(vec![
            GasAccretionRequest{id:"a".into(),radius_m:2.0*1.495978707e11,requested_mass_kg:1e40},
            GasAccretionRequest{id:"b".into(),radius_m:2.0*1.495978707e11,requested_mass_kg:1e40}
        ]).unwrap();
        assert!(gas.total_accreted_mass_kg<=before.gas_mass_kg);
        let dust=s.transfer_dust_to_planetesimals_at_cells(vec![
            DustTransferRequest{id:"p".into(),cell_index:40,requested_mass_kg:1e40}
        ]).unwrap();
        assert!(dust.total_accreted_mass_kg<=before.dust_mass_kg);
        let sum=s.summary();
        assert!(sum.gas_mass_conservation_error_kg.abs()<sum.initial_gas_mass_kg*1e-12);
        assert!(sum.dust_mass_conservation_error_kg.abs()<sum.initial_dust_mass_kg*1e-12);
    }
    #[test]
    fn implicit_radial_upwind_transport_conserves_mass_and_accretes_at_inner_boundary() {
        let cells = vec![
            Cell { inner: 1.0, outer: 2.0, centre: 1.5, area: 1.0, width: 1.0 },
            Cell { inner: 2.0, outer: 3.0, centre: 2.5, area: 1.0, width: 1.0 },
            Cell { inner: 3.0, outer: 4.0, centre: 3.5, area: 1.0, width: 1.0 },
        ];
        let edges = vec![1.0, 2.0, 3.0, 4.0];
        let initial = vec![0.5, 1.0, 2.0];
        let velocity = vec![-0.2, -0.2, -0.2];
        let initial_mass: f64 = initial.iter().zip(&cells).map(|(sigma, cell)| sigma * cell.area).sum();
        let (next, accreted) = implicit_upwind_radial_transport(
            &initial, &cells, &edges, &velocity, velocity[0], 1.0e5,
        ).unwrap();
        let remaining: f64 = next.iter().zip(&cells).map(|(sigma, cell)| sigma * cell.area).sum();
        assert!(next.iter().all(|sigma| sigma.is_finite() && *sigma >= 0.0));
        assert!(accreted > 0.0);
        assert!((initial_mass - remaining - accreted).abs() <= initial_mass * 2.0e-12);
    }

    #[test]
    fn implicit_radial_upwind_transport_conserves_mass_on_logarithmic_annuli() {
        let edges = vec![1.0e10, 2.0e10, 4.0e10, 8.0e10];
        let cells: Vec<Cell> = (0..3).map(|i| Cell {
            inner: edges[i],
            outer: edges[i + 1],
            centre: (edges[i] * edges[i + 1]).sqrt(),
            area: PI * (edges[i + 1].powi(2) - edges[i].powi(2)),
            width: edges[i + 1] - edges[i],
        }).collect();
        let initial = vec![2.0e3, 7.0e2, 1.0e2];
        let velocity = vec![-3.0, -2.0, -1.0];
        let initial_mass: f64 = initial.iter().zip(&cells)
            .map(|(sigma, cell)| sigma * cell.area).sum();
        let (next, accreted) = implicit_upwind_radial_transport(
            &initial, &cells, &edges, &velocity, velocity[0], 5.0e8,
        ).unwrap();
        let remaining: f64 = next.iter().zip(&cells)
            .map(|(sigma, cell)| sigma * cell.area).sum();
        assert!(next.iter().all(|sigma| sigma.is_finite() && *sigma >= 0.0));
        assert!(accreted > 0.0);
        assert!((initial_mass - remaining - accreted).abs() <= initial_mass * 2.0e-12);
    }

    #[test]
    fn implicit_radial_upwind_transport_remains_stable_for_long_intervals() {
        let cells = vec![
            Cell { inner: 1.0, outer: 2.0, centre: 1.5, area: 1.0, width: 1.0 },
            Cell { inner: 2.0, outer: 3.0, centre: 2.5, area: 1.0, width: 1.0 },
        ];
        let edges = vec![1.0, 2.0, 3.0];
        let initial = vec![1.0, 0.0];
        let velocity = vec![1.0, 1.0];
        let (next, accreted) = implicit_upwind_radial_transport(
            &initial, &cells, &edges, &velocity, 0.0, 1.0e15,
        ).unwrap();
        assert!(next.iter().all(|sigma| sigma.is_finite() && *sigma >= 0.0));
        assert!(next.iter().sum::<f64>() > 0.0);
        assert_eq!(accreted, 0.0);
        assert!((next.iter().sum::<f64>() - 1.0).abs() < 2.0e-12);
    }

    #[test]
    fn dispersal_moves_all_remaining_gas_to_wind_sink(){
        let mut s=RadialDiskEvolution::new(input()).unwrap();
        let snap=s.disperse_gas();let sum=s.summary();
        assert_eq!(snap.gas_mass_kg,0.0);
        assert!(sum.gas_mass_conservation_error_kg.abs()<sum.initial_gas_mass_kg*1e-12);
    }
}
