//! Vertically integrated, two-dimensional polar gas/dust hydrodynamics.
//!
//! Conservative state per cell:
//! gas = [Sigma, Sigma*vr, Sigma*vphi, total energy per area]
//! dust = [Sigma_d, Sigma_d*vr_d, Sigma_d*vphi_d]
//! SI units throughout. The solver uses Rusanov finite-volume fluxes,
//! central-star gravity, alpha viscosity/cooling, and exact local drag relaxation.

use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const G: f64 = 6.67430e-11;
const KB: f64 = 1.380649e-23;
const MP: f64 = 1.67262192369e-27;
const MAX_SUBSTEPS: usize = 2_000_000;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolarHydroConfig {
    pub radial_cells: usize,
    pub azimuthal_cells: usize,
    pub inner_radius_m: f64,
    pub outer_radius_m: f64,
    pub stellar_mass_kg: f64,
    pub adiabatic_index: f64,
    pub cfl: f64,
    pub density_floor_kg_m2: f64,
    pub pressure_floor_pa: f64,
    pub maximum_time_step_seconds: f64,
    pub alpha_viscosity: f64,
    pub cooling_time_orbits: f64,
    pub irradiation_temperature_k: f64,
    #[serde(default)]
    pub irradiation_temperature_profile_k: Vec<f64>,
    pub dust_stokes_number: f64,
    pub gas_to_dust_ratio: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolarHydroInitial {
    pub surface_density_kg_m2: f64,
    pub temperature_k: f64,
    #[serde(default)]
    pub surface_density_profile_kg_m2: Vec<f64>,
    #[serde(default)]
    pub temperature_profile_k: Vec<f64>,
    #[serde(default)]
    pub radial_velocity_m_per_second: f64,
    #[serde(default)]
    pub azimuthal_velocity_m_per_second: f64,
    #[serde(default)]
    pub radial_velocity_profile_m_per_second: Vec<f64>,
    #[serde(default)]
    pub azimuthal_velocity_profile_m_per_second: Vec<f64>,
    #[serde(default)]
    pub dust_surface_density_profile_kg_m2: Vec<f64>,
    #[serde(default)]
    pub dust_radial_velocity_profile_m_per_second: Vec<f64>,
    #[serde(default)]
    pub dust_azimuthal_velocity_profile_m_per_second: Vec<f64>,
    #[serde(default = "default_mu")]
    pub mean_molecular_weight: f64,
}

fn default_mu() -> f64 { 2.34 }

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolarHydroDiagnostics {
    pub elapsed_time_seconds: f64,
    pub gas_mass_kg: f64,
    pub initial_gas_mass_kg: f64,
    pub inner_boundary_mass_loss_kg: f64,
    pub outer_boundary_mass_loss_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub total_energy_j: f64,
    pub initial_total_energy_j: f64,
    pub inner_boundary_energy_loss_j: f64,
    pub outer_boundary_energy_loss_j: f64,
    pub stellar_gravity_work_j: f64,
    pub energy_budget_residual_j: f64,
    pub minimum_surface_density_kg_m2: f64,
    pub minimum_pressure_pa: f64,
    pub maximum_mach_number: f64,
    pub radial_cells: usize,
    pub azimuthal_cells: usize,
    pub dust_mass_kg: f64,
    pub initial_dust_mass_kg: f64,
    pub dust_mass_conservation_error_kg: f64,
    pub inner_dust_boundary_mass_loss_kg: f64,
    pub outer_dust_boundary_mass_loss_kg: f64,
    pub maximum_dust_to_gas_ratio: f64,
    pub viscous_heating_energy_j: f64,
    pub radiated_energy_j: f64,
    pub drag_dissipation_energy_j: f64,
    pub drag_energy_transfer_to_gas_j: f64,
    pub substeps: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolarHydroCell {
    pub surface_density_kg_m2: f64,
    pub radial_velocity_m_per_second: f64,
    pub azimuthal_velocity_m_per_second: f64,
    pub pressure_pa: f64,
    pub temperature_k: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PolarHydroSnapshot {
    pub diagnostics: PolarHydroDiagnostics,
    pub radial_average_surface_density_kg_m2: Vec<f64>,
    pub radial_average_dust_surface_density_kg_m2: Vec<f64>,
}

#[derive(Debug, Clone)]
struct Primitive {
    rho: f64,
    vr: f64,
    vp: f64,
    pressure: f64,
    sound: f64,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() && value > 0.0 { Ok(()) }
    else { Err(format!("{name} must be finite and positive.")) }
}

fn finite(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() { Ok(()) } else { Err(format!("{name} must be finite.")) }
}

fn profile(values: &[f64], scalar: f64, count: usize, name: &str, mode: u8) -> Result<Vec<f64>, String> {
    let result = if values.is_empty() { vec![scalar; count] } else {
        if values.len() != count { return Err(format!("{name} must match radialCells.")); }
        values.to_vec()
    };
    for (index, value) in result.iter().enumerate() {
        finite(*value, &format!("{name}[{index}]"))?;
        if mode == 1 && *value <= 0.0 { return Err(format!("{name}[{index}] must be positive.")); }
        if mode == 2 && *value < 0.0 { return Err(format!("{name}[{index}] must be non-negative.")); }
    }
    Ok(result)
}

fn primitive(u: &[f64; 4], gamma: f64, density_floor: f64, pressure_floor: f64) -> Result<Primitive, String> {
    if !u.iter().all(|x| x.is_finite()) || u[0] <= 0.0 {
        return Err("Gas state became non-finite or non-positive.".into());
    }
    let rho = u[0].max(density_floor);
    let vr = u[1] / rho;
    let vp = u[2] / rho;
    let kinetic = 0.5 * rho * (vr * vr + vp * vp);
    let pressure = ((gamma - 1.0) * (u[3] - kinetic)).max(pressure_floor);
    let sound = (gamma * pressure / rho).sqrt();
    if !pressure.is_finite() || !sound.is_finite() {
        return Err("Gas primitive state is non-finite.".into());
    }
    Ok(Primitive { rho, vr, vp, pressure, sound })
}

fn dust_primitive(u: &[f64; 3]) -> Result<(f64, f64, f64), String> {
    if !u.iter().all(|x| x.is_finite()) || u[0] < -1e-12 {
        return Err("Dust state became non-finite or negative.".into());
    }
    let rho = u[0].max(0.0);
    if rho > 0.0 { Ok((rho, u[1] / rho, u[2] / rho)) } else { Ok((0.0, 0.0, 0.0)) }
}

fn gas_flux(u: &[f64; 4], direction: usize, gamma: f64, density_floor: f64, pressure_floor: f64) -> Result<([f64; 4], f64), String> {
    let p = primitive(u, gamma, density_floor, pressure_floor)?;
    let flux = if direction == 0 {
        [p.rho * p.vr, p.rho * p.vr * p.vr + p.pressure,
         p.rho * p.vr * p.vp, (u[3] + p.pressure) * p.vr]
    } else {
        [p.rho * p.vp, p.rho * p.vr * p.vp,
         p.rho * p.vp * p.vp + p.pressure, (u[3] + p.pressure) * p.vp]
    };
    let speed = if direction == 0 { p.vr.abs() + p.sound } else { p.vp.abs() + p.sound };
    Ok((flux, speed))
}

fn dust_flux(u: &[f64; 3], direction: usize) -> Result<([f64; 3], f64), String> {
    let (rho, vr, vp) = dust_primitive(u)?;
    let flux = if direction == 0 {
        [rho * vr, rho * vr * vr, rho * vr * vp]
    } else {
        [rho * vp, rho * vr * vp, rho * vp * vp]
    };
    Ok((flux, if direction == 0 { vr.abs() } else { vp.abs() }))
}

fn rusanov<const N: usize>(
    left: &[f64; N], right: &[f64; N], left_flux: &[f64; N], right_flux: &[f64; N], speed: f64
) -> [f64; N] {
    let mut output = [0.0; N];
    for q in 0..N {
        output[q] = 0.5 * (left_flux[q] + right_flux[q]) - 0.5 * speed * (right[q] - left[q]);
    }
    output
}

pub struct PolarProtoplanetaryHydro {
    config: PolarHydroConfig,
    mu: f64,
    radial_edges: Vec<f64>,
    radial_centres: Vec<f64>,
    areas: Vec<f64>,
    irradiation: Vec<f64>,
    gas: Vec<[f64; 4]>,
    dust: Vec<[f64; 3]>,
    elapsed: f64,
    initial_gas_mass: f64,
    initial_dust_mass: f64,
    initial_total_energy: f64,
    inner_energy_loss: f64,
    outer_energy_loss: f64,
    stellar_gravity_work: f64,
    inner_loss: f64,
    outer_loss: f64,
    inner_dust_loss: f64,
    outer_dust_loss: f64,
    viscous_heating: f64,
    radiated: f64,
    drag_dissipation: f64,
    drag_energy_transfer_to_gas: f64,
    last_substeps: usize,
}

impl PolarProtoplanetaryHydro {
    pub fn new(config: PolarHydroConfig, initial: PolarHydroInitial) -> Result<Self, String> {
        let c = &config;
        if c.radial_cells < 4 || c.azimuthal_cells < 4 {
            return Err("radialCells and azimuthalCells must be integers >= 4.".into());
        }
        positive(c.inner_radius_m, "innerRadiusM")?;
        positive(c.outer_radius_m, "outerRadiusM")?;
        positive(c.stellar_mass_kg, "stellarMassKg")?;
        positive(c.density_floor_kg_m2, "densityFloorKgM2")?;
        positive(c.pressure_floor_pa, "pressureFloorPa")?;
        positive(c.maximum_time_step_seconds, "maximumTimeStepSeconds")?;
        positive(c.cooling_time_orbits, "coolingTimeOrbits")?;
        positive(c.irradiation_temperature_k, "irradiationTemperatureK")?;
        positive(c.gas_to_dust_ratio, "gasToDustRatio")?;
        if c.outer_radius_m <= c.inner_radius_m { return Err("outerRadiusM must exceed innerRadiusM.".into()); }
        if !c.adiabatic_index.is_finite() || !(1.0 < c.adiabatic_index && c.adiabatic_index <= 2.0) {
            return Err("adiabaticIndex must be in (1, 2].".into());
        }
        if !c.cfl.is_finite() || !(0.0 < c.cfl && c.cfl <= 0.45) { return Err("cfl must be in (0, 0.45].".into()); }
        if !c.alpha_viscosity.is_finite() || !(0.0..=1.0).contains(&c.alpha_viscosity) {
            return Err("alphaViscosity must be in [0, 1].".into());
        }
        if !c.dust_stokes_number.is_finite() || !(0.0 < c.dust_stokes_number && c.dust_stokes_number <= 1.0) {
            return Err("dustStokesNumber must be in (0, 1].".into());
        }
        positive(initial.surface_density_kg_m2, "initial.surfaceDensityKgM2")?;
        positive(initial.temperature_k, "initial.temperatureK")?;
        positive(initial.mean_molecular_weight, "meanMolecularWeight")?;

        let nr = c.radial_cells;
        let np = c.azimuthal_cells;
        let sigma = profile(&initial.surface_density_profile_kg_m2, initial.surface_density_kg_m2, nr, "surfaceDensityProfileKgM2", 1)?;
        let temp = profile(&initial.temperature_profile_k, initial.temperature_k, nr, "temperatureProfileK", 1)?;
        let vr = profile(&initial.radial_velocity_profile_m_per_second, initial.radial_velocity_m_per_second, nr, "radialVelocityProfileMPerSecond", 0)?;
        let vp = profile(&initial.azimuthal_velocity_profile_m_per_second, initial.azimuthal_velocity_m_per_second, nr, "azimuthalVelocityProfileMPerSecond", 0)?;
        let ds = profile(&initial.dust_surface_density_profile_kg_m2, 0.0, nr, "dustSurfaceDensityProfileKgM2", 2)?;
        let dvr = profile(&initial.dust_radial_velocity_profile_m_per_second,
            initial.radial_velocity_m_per_second, nr, "dustRadialVelocityProfileMPerSecond", 0)?;
        let dvp = profile(&initial.dust_azimuthal_velocity_profile_m_per_second,
            initial.azimuthal_velocity_m_per_second, nr, "dustAzimuthalVelocityProfileMPerSecond", 0)?;
        let dvr = if initial.dust_radial_velocity_profile_m_per_second.is_empty() { vr.clone() } else { dvr };
        let dvp = if initial.dust_azimuthal_velocity_profile_m_per_second.is_empty() { vp.clone() } else { dvp };
        let irradiation = if c.irradiation_temperature_profile_k.is_empty() {
            vec![c.irradiation_temperature_k; nr]
        } else {
            profile(&c.irradiation_temperature_profile_k, c.irradiation_temperature_k, nr, "irradiationTemperatureProfileK", 1)?
        };

        let ratio = if initial.dust_surface_density_profile_kg_m2.is_empty() {
            sigma.iter().map(|x| x / c.gas_to_dust_ratio).collect::<Vec<_>>()
        } else { ds };
        let mut radial_edges = Vec::with_capacity(nr + 1);
        let log_span = (c.outer_radius_m / c.inner_radius_m).ln();
        for i in 0..=nr {
            radial_edges.push(c.inner_radius_m * (log_span * i as f64 / nr as f64).exp());
        }
        let radial_centres = (0..nr).map(|i| (radial_edges[i] * radial_edges[i + 1]).sqrt()).collect::<Vec<_>>();
        let mut areas = vec![0.0; nr * np];
        let mut gas = vec![[0.0; 4]; nr * np];
        let mut dust = vec![[0.0; 3]; nr * np];
        let dphi = 2.0 * PI / np as f64;
        for i in 0..nr {
            let annulus_area = 0.5 * (radial_edges[i + 1].powi(2) - radial_edges[i].powi(2)) * dphi;
            let pressure = sigma[i] * KB * temp[i] / (initial.mean_molecular_weight * MP);
            for j in 0..np {
                let k = i * np + j;
                areas[k] = annulus_area;
                let kinetic = 0.5 * sigma[i] * (vr[i] * vr[i] + vp[i] * vp[i]);
                gas[k] = [sigma[i], sigma[i] * vr[i], sigma[i] * vp[i],
                    pressure / (c.adiabatic_index - 1.0) + kinetic];
                dust[k] = [ratio[i], ratio[i] * dvr[i], ratio[i] * dvp[i]];
            }
        }
        let mut solver = Self {
            config, mu: initial.mean_molecular_weight, radial_edges, radial_centres, areas, irradiation,
            gas, dust, elapsed: 0.0, initial_gas_mass: 0.0, initial_dust_mass: 0.0,
            initial_total_energy: 0.0, inner_energy_loss: 0.0, outer_energy_loss: 0.0,
            stellar_gravity_work: 0.0,
            inner_loss: 0.0, outer_loss: 0.0, inner_dust_loss: 0.0, outer_dust_loss: 0.0,
            viscous_heating: 0.0, radiated: 0.0, drag_dissipation: 0.0,
            drag_energy_transfer_to_gas: 0.0, last_substeps: 0,
        };
        let d = solver.reductions()?;
        solver.initial_gas_mass = d.0;
        solver.initial_dust_mass = d.1;
        solver.initial_total_energy = d.2;
        Ok(solver)
    }

    fn index(&self, i: usize, j: usize) -> usize { i * self.config.azimuthal_cells + j }

    fn stable_timestep(&self) -> Result<f64, String> {
        let c = &self.config;
        let mut limit = c.maximum_time_step_seconds;
        let dphi = 2.0 * PI / c.azimuthal_cells as f64;
        for i in 0..c.radial_cells {
            let dr = self.radial_edges[i + 1] - self.radial_edges[i];
            let radius = self.radial_centres[i];
            let omega = (G * c.stellar_mass_kg / radius.powi(3)).sqrt();
            let gravity_limit = 0.05 / omega;
            for j in 0..c.azimuthal_cells {
                let k = self.index(i, j);
                let p = primitive(&self.gas[k], c.adiabatic_index, c.density_floor_kg_m2, c.pressure_floor_pa)?;
                let (_, dvr, dvp) = dust_primitive(&self.dust[k])?;
                let nu = c.alpha_viscosity * p.pressure / p.rho / omega.max(1e-30);
                let viscous_limit = if nu > 0.0 { 0.2 * dr * dr / nu } else { f64::MAX };
                let drag_limit = 0.5 * c.dust_stokes_number / omega;
                limit = limit.min(c.cfl * dr / (p.vr.abs() + p.sound).max(1e-30))
                    .min(c.cfl * radius * dphi / (p.vp.abs() + p.sound).max(1e-30))
                    .min(c.cfl * dr / dvr.abs().max(1e-30))
                    .min(c.cfl * radius * dphi / dvp.abs().max(1e-30))
                    .min(gravity_limit).min(viscous_limit).min(drag_limit);
            }
        }
        if limit.is_finite() && limit > 0.0 { Ok(limit) } else { Err("Hydrodynamic solver produced an invalid timestep.".into()) }
    }

    fn step(&mut self, dt: f64) -> Result<(), String> {
        let c = &self.config;
        let nr = c.radial_cells;
        let np = c.azimuthal_cells;
        let dphi = 2.0 * PI / np as f64;
        let mut gas_r = vec![[0.0; 4]; (nr + 1) * np];
        let mut gas_p = vec![[0.0; 4]; nr * np];
        let mut dust_r = vec![[0.0; 3]; (nr + 1) * np];
        let mut dust_p = vec![[0.0; 3]; nr * np];

        for face in 0..=nr {
            let li = face.saturating_sub(1).min(nr - 1);
            let ri = face.min(nr - 1);
            for j in 0..np {
                let l = self.gas[self.index(li, j)];
                let r = self.gas[self.index(ri, j)];
                let (fl, sl) = gas_flux(&l, 0, c.adiabatic_index, c.density_floor_kg_m2, c.pressure_floor_pa)?;
                let (fr, sr) = gas_flux(&r, 0, c.adiabatic_index, c.density_floor_kg_m2, c.pressure_floor_pa)?;
                gas_r[face * np + j] = rusanov(&l, &r, &fl, &fr, sl.max(sr));
                let dl = self.dust[self.index(li, j)];
                let dr = self.dust[self.index(ri, j)];
                let (dfl, dsl) = dust_flux(&dl, 0)?;
                let (dfr, dsr) = dust_flux(&dr, 0)?;
                dust_r[face * np + j] = rusanov(&dl, &dr, &dfl, &dfr, dsl.max(dsr));
            }
        }
        for i in 0..nr {
            for j in 0..np {
                let jn = (j + 1) % np;
                let l = self.gas[self.index(i, j)];
                let r = self.gas[self.index(i, jn)];
                let (fl, sl) = gas_flux(&l, 1, c.adiabatic_index, c.density_floor_kg_m2, c.pressure_floor_pa)?;
                let (fr, sr) = gas_flux(&r, 1, c.adiabatic_index, c.density_floor_kg_m2, c.pressure_floor_pa)?;
                gas_p[self.index(i, j)] = rusanov(&l, &r, &fl, &fr, sl.max(sr));
                let dl = self.dust[self.index(i, j)];
                let dr = self.dust[self.index(i, jn)];
                let (dfl, dsl) = dust_flux(&dl, 1)?;
                let (dfr, dsr) = dust_flux(&dr, 1)?;
                dust_p[self.index(i, j)] = rusanov(&dl, &dr, &dfl, &dfr, dsl.max(dsr));
            }
        }

        let mut next_gas = vec![[0.0; 4]; nr * np];
        let mut next_dust = vec![[0.0; 3]; nr * np];
        for j in 0..np {
            self.inner_loss -= gas_r[j][0] * self.radial_edges[0] * dphi * dt;
            self.outer_loss += gas_r[nr * np + j][0] * self.radial_edges[nr] * dphi * dt;
            self.inner_energy_loss -= gas_r[j][3] * self.radial_edges[0] * dphi * dt;
            self.outer_energy_loss += gas_r[nr * np + j][3] * self.radial_edges[nr] * dphi * dt;
            self.inner_dust_loss -= dust_r[j][0] * self.radial_edges[0] * dphi * dt;
            self.outer_dust_loss += dust_r[nr * np + j][0] * self.radial_edges[nr] * dphi * dt;
        }
        for i in 0..nr {
            let dr = self.radial_edges[i + 1] - self.radial_edges[i];
            let radius = self.radial_centres[i];
            let gravity = G * c.stellar_mass_kg / radius.powi(2);
            for j in 0..np {
                let k = self.index(i, j);
                let jm = (j + np - 1) % np;
                let area = self.areas[k];
                let inner_face = self.radial_edges[i] * dphi;
                let outer_face = self.radial_edges[i + 1] * dphi;
                let p = primitive(&self.gas[k], c.adiabatic_index, c.density_floor_kg_m2, c.pressure_floor_pa)?;
                for q in 0..4 {
                    next_gas[k][q] = self.gas[k][q] - dt / area * (
                        gas_r[(i + 1) * np + j][q] * outer_face
                        - gas_r[i * np + j][q] * inner_face
                        + (gas_p[k][q] - gas_p[self.index(i, jm)][q]) * dr
                    );
                }
                next_gas[k][1] += dt * ((p.rho * p.vp * p.vp + p.pressure) / radius - p.rho * gravity);
                next_gas[k][2] -= dt * p.rho * p.vr * p.vp / radius;
                next_gas[k][3] -= dt * p.rho * p.vr * gravity;
                self.stellar_gravity_work += -dt * p.rho * p.vr * gravity * area;
                let next_kinetic = 0.5 * (next_gas[k][1].powi(2) + next_gas[k][2].powi(2)) / next_gas[k][0];
                if next_gas[k][3] - next_kinetic <= 0.0 {
                    return Err("Hydrodynamic gas internal energy became non-positive.".into());
                }
                let _ = primitive(&next_gas[k], c.adiabatic_index, c.density_floor_kg_m2, c.pressure_floor_pa)?;

                let (rho_d, vr_d, vp_d) = dust_primitive(&self.dust[k])?;
                for q in 0..3 {
                    next_dust[k][q] = self.dust[k][q] - dt / area * (
                        dust_r[(i + 1) * np + j][q] * outer_face
                        - dust_r[i * np + j][q] * inner_face
                        + (dust_p[k][q] - dust_p[self.index(i, jm)][q]) * dr
                    );
                }
                next_dust[k][1] += dt * (rho_d * vp_d * vp_d / radius - rho_d * gravity);
                next_dust[k][2] -= dt * rho_d * vr_d * vp_d / radius;
                if !next_dust[k].iter().all(|x| x.is_finite()) || next_dust[k][0] < -1e-12 {
                    return Err("Hydrodynamic dust state became non-finite or negative.".into());
                }
                if next_dust[k][0] <= 1e-30 { next_dust[k] = [0.0; 3]; }
            }
        }
        self.gas = next_gas;
        self.dust = next_dust;
        self.apply_viscosity_cooling(dt)?;
        self.apply_drag(dt)?;
        Ok(())
    }

    fn apply_viscosity_cooling(&mut self, dt: f64) -> Result<(), String> {
        let c = &self.config;
        let nr = c.radial_cells;
        let np = c.azimuthal_cells;
        let dphi = 2.0 * PI / np as f64;
        let mut torque = vec![0.0; (nr + 1) * np];
        let mut torque_work = vec![0.0; (nr + 1) * np];
        if c.alpha_viscosity > 0.0 {
            for j in 0..np {
                for i in 1..nr {
                    let left = primitive(&self.gas[self.index(i - 1, j)], c.adiabatic_index, 1e-300, c.pressure_floor_pa)?;
                    let right = primitive(&self.gas[self.index(i, j)], c.adiabatic_index, 1e-300, c.pressure_floor_pa)?;
                    let rface = self.radial_edges[i];
                    let omega_left = left.vp / self.radial_centres[i - 1];
                    let omega_right = right.vp / self.radial_centres[i];
                    let gradient = (omega_right - omega_left) / (self.radial_centres[i] - self.radial_centres[i - 1]);
                    let sigma = 0.5 * (left.rho + right.rho);
                    let sound2 = 0.5 * (left.pressure / left.rho + right.pressure / right.rho);
                    let omega = (G * c.stellar_mass_kg / rface.powi(3)).sqrt();
                    let nu = c.alpha_viscosity * sound2 / omega;
                    // The outward angular-momentum flux is -2π r² τ_rφ;
                    // for Keplerian shear (dΩ/dr < 0) this must be positive.
                    let tau = -sigma * nu * rface * gradient;
                    let face = i * np + j;
                    torque[face] = rface * rface * tau * dphi;
                    // Viscous stress transports mechanical energy at Ω * angular-momentum flux.
                    torque_work[face] = 0.5 * (omega_left + omega_right) * torque[face];
                }
            }
        }
        for i in 0..nr {
            let radius = self.radial_centres[i];
            let omega = (G * c.stellar_mass_kg / radius.powi(3)).sqrt();
            let cooling_time = c.cooling_time_orbits / omega;
            for j in 0..np {
                let k = self.index(i, j);
                let area = self.areas[k];
                let p = primitive(&self.gas[k], c.adiabatic_index, 1e-300, c.pressure_floor_pa)?;
                let inner_face = i * np + j;
                let outer_face = (i + 1) * np + j;
                let azimuthal_momentum_change =
                    dt * (torque[inner_face] - torque[outer_face]) / (area * radius);
                // Evaluate ΔK algebraically rather than subtracting two large,
                // nearly equal kinetic energies; this limits cancellation error.
                let kinetic_change = azimuthal_momentum_change
                    * (2.0 * self.gas[k][2] + azimuthal_momentum_change)
                    / (2.0 * self.gas[k][0]);
                self.gas[k][2] += azimuthal_momentum_change;
                // Conservative stress work changes total energy. Its excess over ΔK is viscous heat.
                let stress_work_change = dt
                    * (torque_work[inner_face] - torque_work[outer_face]) / area;
                self.gas[k][3] += stress_work_change;
                // Keep signed discrete dissipation; a clamp would hide a stress-work sign error.
                self.viscous_heating += (stress_work_change - kinetic_change) * area;
                let kinetic = 0.5 * (self.gas[k][1].powi(2) + self.gas[k][2].powi(2)) / self.gas[k][0];
                let internal = (self.gas[k][3] - kinetic).max(c.pressure_floor_pa / (c.adiabatic_index - 1.0));
                let equilibrium_pressure = p.rho * KB * self.irradiation[i] / (self.mu * MP);
                let equilibrium_internal = equilibrium_pressure / (c.adiabatic_index - 1.0);
                let relaxed = equilibrium_internal + (internal - equilibrium_internal) * (-dt / cooling_time).exp();
                let change = relaxed - internal;
                self.gas[k][3] += change;
                self.radiated -= change * area;
            }
        }
        Ok(())
    }

    fn apply_drag(&mut self, dt: f64) -> Result<(), String> {
        let c = &self.config;
        for i in 0..c.radial_cells {
            let radius = self.radial_centres[i];
            let omega = (G * c.stellar_mass_kg / radius.powi(3)).sqrt();
            let stopping_time = c.dust_stokes_number / omega;
            for j in 0..c.azimuthal_cells {
                let k = self.index(i, j);
                let sigma_g = self.gas[k][0];
                let sigma_d = self.dust[k][0];
                if sigma_g <= 0.0 || sigma_d <= 0.0 { continue; }
                let eps = sigma_d / sigma_g;
                let vg_r = self.gas[k][1] / sigma_g;
                let vg_p = self.gas[k][2] / sigma_g;
                let vd_r = self.dust[k][1] / sigma_d;
                let vd_p = self.dust[k][2] / sigma_d;
                let bary_r = (vg_r + eps * vd_r) / (1.0 + eps);
                let bary_p = (vg_p + eps * vd_p) / (1.0 + eps);
                let decay = (-dt * (1.0 + eps) / stopping_time).exp();
                let rel_r = (vd_r - vg_r) * decay;
                let rel_p = (vd_p - vg_p) * decay;
                let next_vg_r = bary_r - eps * rel_r / (1.0 + eps);
                let next_vg_p = bary_p - eps * rel_p / (1.0 + eps);
                let next_vd_r = bary_r + rel_r / (1.0 + eps);
                let next_vd_p = bary_p + rel_p / (1.0 + eps);
                // Track signed energy exchanged with the gas control volume. This differs
                // from relative-motion dissipation because bulk kinetic energy is redistributed.
                let gas_energy_before_drag = self.gas[k][3];
                // Compute the analytically lost relative kinetic energy directly.
                // Subtracting two large bulk kinetic energies is cancellation-prone.
                let reduced_surface_density = sigma_d / (1.0 + eps);
                let relative_velocity_squared = (vd_r - vg_r).powi(2) + (vd_p - vg_p).powi(2);
                let dissipated = 0.5 * reduced_surface_density * relative_velocity_squared
                    * -(-2.0 * dt * (1.0 + eps) / stopping_time).exp_m1();
                self.gas[k][1] = sigma_g * next_vg_r;
                self.gas[k][2] = sigma_g * next_vg_p;
                self.gas[k][3] += dissipated;
                self.dust[k][1] = sigma_d * next_vd_r;
                self.dust[k][2] = sigma_d * next_vd_p;
                self.drag_dissipation += dissipated * self.areas[k];
                self.drag_energy_transfer_to_gas += (self.gas[k][3] - gas_energy_before_drag) * self.areas[k];
            }
        }
        Ok(())
    }

    fn reductions(&self) -> Result<(f64, f64, f64, f64, f64, f64, f64), String> {
        let c = &self.config;
        let mut gas_mass = 0.0;
        let mut dust_mass = 0.0;
        let mut energy = 0.0;
        let mut min_density = f64::MAX;
        let mut min_pressure = f64::MAX;
        let mut max_mach: f64 = 0.0;
        let mut max_ratio: f64 = 0.0;
        for i in 0..c.radial_cells {
            for j in 0..c.azimuthal_cells {
                let k = self.index(i, j);
                let p = primitive(&self.gas[k], c.adiabatic_index, c.density_floor_kg_m2, c.pressure_floor_pa)?;
                gas_mass += self.gas[k][0] * self.areas[k];
                dust_mass += self.dust[k][0] * self.areas[k];
                energy += self.gas[k][3] * self.areas[k];
                min_density = min_density.min(p.rho);
                min_pressure = min_pressure.min(p.pressure);
                max_mach = max_mach.max((p.vr * p.vr + p.vp * p.vp).sqrt() / p.sound);
                max_ratio = max_ratio.max(self.dust[k][0] / self.gas[k][0].max(c.density_floor_kg_m2));
            }
        }
        Ok((gas_mass, dust_mass, energy, min_density, min_pressure, max_mach, max_ratio))
    }

    pub fn advance(&mut self, duration_seconds: f64) -> Result<PolarHydroDiagnostics, String> {
        positive(duration_seconds, "durationSeconds")?;
        let mut remaining = duration_seconds;
        let mut steps = 0usize;
        while remaining > 1e-12_f64.max(duration_seconds * 1e-13) {
            steps += 1;
            if steps > MAX_SUBSTEPS { return Err("Hydrodynamic integration exceeded the substep safety limit.".into()); }
            let dt = remaining.min(self.config.maximum_time_step_seconds).min(self.stable_timestep()?);
            if !dt.is_finite() || dt <= 0.0 { return Err("Hydrodynamic solver produced an invalid timestep.".into()); }
            self.step(dt)?;
            self.elapsed += dt;
            remaining -= dt;
        }
        self.last_substeps = steps;
        self.diagnostics()
    }

    pub fn diagnostics(&self) -> Result<PolarHydroDiagnostics, String> {
        let d = self.reductions()?;
        Ok(PolarHydroDiagnostics {
            elapsed_time_seconds: self.elapsed,
            gas_mass_kg: d.0,
            initial_gas_mass_kg: self.initial_gas_mass,
            inner_boundary_mass_loss_kg: self.inner_loss,
            outer_boundary_mass_loss_kg: self.outer_loss,
            mass_conservation_error_kg: self.initial_gas_mass - d.0 - self.inner_loss - self.outer_loss,
            total_energy_j: d.2,
            initial_total_energy_j: self.initial_total_energy,
            inner_boundary_energy_loss_j: self.inner_energy_loss,
            outer_boundary_energy_loss_j: self.outer_energy_loss,
            stellar_gravity_work_j: self.stellar_gravity_work,
            energy_budget_residual_j: d.2 - self.initial_total_energy + self.inner_energy_loss + self.outer_energy_loss
                + self.radiated - self.stellar_gravity_work - self.drag_energy_transfer_to_gas,
            drag_energy_transfer_to_gas_j: self.drag_energy_transfer_to_gas,
            minimum_surface_density_kg_m2: d.3,
            minimum_pressure_pa: d.4,
            maximum_mach_number: d.5,
            radial_cells: self.config.radial_cells,
            azimuthal_cells: self.config.azimuthal_cells,
            dust_mass_kg: d.1,
            initial_dust_mass_kg: self.initial_dust_mass,
            dust_mass_conservation_error_kg: self.initial_dust_mass - d.1 - self.inner_dust_loss - self.outer_dust_loss,
            inner_dust_boundary_mass_loss_kg: self.inner_dust_loss,
            outer_dust_boundary_mass_loss_kg: self.outer_dust_loss,
            maximum_dust_to_gas_ratio: d.6,
            viscous_heating_energy_j: self.viscous_heating,
            radiated_energy_j: self.radiated,
            drag_dissipation_energy_j: self.drag_dissipation,
            substeps: self.last_substeps,
        })
    }

    pub fn cell(&self, i: usize, j: usize) -> Result<PolarHydroCell, String> {
        if i >= self.config.radial_cells || j >= self.config.azimuthal_cells {
            return Err("Cell index is outside the mesh.".into());
        }
        let p = primitive(&self.gas[self.index(i, j)], self.config.adiabatic_index,
            self.config.density_floor_kg_m2, self.config.pressure_floor_pa)?;
        Ok(PolarHydroCell {
            surface_density_kg_m2: p.rho,
            radial_velocity_m_per_second: p.vr,
            azimuthal_velocity_m_per_second: p.vp,
            pressure_pa: p.pressure,
            temperature_k: p.pressure / p.rho * self.mu * MP / KB,
        })
    }

    pub fn snapshot(&self) -> Result<PolarHydroSnapshot, String> {
        let mut gas = vec![0.0; self.config.radial_cells];
        let mut dust = vec![0.0; self.config.radial_cells];
        for i in 0..self.config.radial_cells {
            for j in 0..self.config.azimuthal_cells {
                let k = self.index(i, j);
                gas[i] += self.gas[k][0] / self.config.azimuthal_cells as f64;
                dust[i] += self.dust[k][0] / self.config.azimuthal_cells as f64;
            }
        }
        Ok(PolarHydroSnapshot { diagnostics: self.diagnostics()?,
            radial_average_surface_density_kg_m2: gas,
            radial_average_dust_surface_density_kg_m2: dust })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn setup() -> (PolarHydroConfig, PolarHydroInitial) {
        (PolarHydroConfig {
            radial_cells: 8, azimuthal_cells: 8,
            inner_radius_m: 1.0e10, outer_radius_m: 2.0e10,
            stellar_mass_kg: 1.98847e30, adiabatic_index: 1.4, cfl: 0.2,
            density_floor_kg_m2: 1e-12, pressure_floor_pa: 1e-12,
            maximum_time_step_seconds: 100.0, alpha_viscosity: 0.0,
            cooling_time_orbits: 1.0, irradiation_temperature_k: 20.0,
            irradiation_temperature_profile_k: Vec::new(),
            dust_stokes_number: 0.01, gas_to_dust_ratio: 100.0,
        }, PolarHydroInitial {
            surface_density_kg_m2: 100.0, temperature_k: 100.0,
            surface_density_profile_kg_m2: Vec::new(), temperature_profile_k: Vec::new(),
            radial_velocity_m_per_second: 0.0, azimuthal_velocity_m_per_second: 0.0,
            radial_velocity_profile_m_per_second: Vec::new(),
            azimuthal_velocity_profile_m_per_second: Vec::new(),
            dust_surface_density_profile_kg_m2: Vec::new(),
            dust_radial_velocity_profile_m_per_second: Vec::new(),
            dust_azimuthal_velocity_profile_m_per_second: Vec::new(),
            mean_molecular_weight: 2.34,
        })
    }

    #[test]
    fn initialization_and_short_advance_preserve_finite_positive_state() {
        let (c, i) = setup();
        let mut solver = PolarProtoplanetaryHydro::new(c, i).unwrap();
        let d = solver.advance(10.0).unwrap();
        assert_eq!(d.radial_cells, 8);
        assert_eq!(d.azimuthal_cells, 8);
        assert!(d.minimum_surface_density_kg_m2 > 0.0);
        assert!(d.minimum_pressure_pa > 0.0);
        assert!(d.elapsed_time_seconds >= 10.0 - 1e-9);
    }

    #[test]
    fn gas_and_dust_mass_are_conserved_with_zero_radial_flow() {
        let (c, i) = setup();
        let mut solver = PolarProtoplanetaryHydro::new(c, i).unwrap();
        let d = solver.advance(10.0).unwrap();
        assert!(d.mass_conservation_error_kg.abs() / d.initial_gas_mass_kg < 1e-10);
        assert!(d.dust_mass_conservation_error_kg.abs() / d.initial_dust_mass_kg < 1e-10);
    }

    #[test]
    fn invalid_mesh_and_profiles_are_rejected() {
        let (mut c, i) = setup();
        c.radial_cells = 3;
        assert!(PolarProtoplanetaryHydro::new(c, i).is_err());
        let (c, mut i) = setup();
        i.surface_density_profile_kg_m2 = vec![1.0, 2.0];
        assert!(PolarProtoplanetaryHydro::new(c, i).is_err());
    }

    #[test]
    fn viscous_torque_transports_angular_momentum_outward_conservatively() {
        let (mut c, mut initial) = setup();
        c.alpha_viscosity = 1.0e-2;
        // Suppress radiative relaxation so the closed-domain viscous operator
        // can be checked independently for total-energy conservation.
        c.cooling_time_orbits = 1.0e20;
        let edges = (0..=c.radial_cells).map(|i| {
            c.inner_radius_m * (c.outer_radius_m / c.inner_radius_m)
                .powf(i as f64 / c.radial_cells as f64)
        }).collect::<Vec<_>>();
        let centres = (0..c.radial_cells).map(|i| (edges[i] * edges[i + 1]).sqrt())
            .collect::<Vec<_>>();
        initial.azimuthal_velocity_profile_m_per_second = centres.iter()
            .map(|r| (G * c.stellar_mass_kg / r).sqrt()).collect();
        let mut solver = PolarProtoplanetaryHydro::new(c, initial).unwrap();

        let angular_momentum = |s: &PolarProtoplanetaryHydro, start: usize, end: usize| {
            (start..end).map(|i| (0..s.config.azimuthal_cells).map(|j| {
                let k = s.index(i, j);
                s.gas[k][2] * s.radial_centres[i] * s.areas[k]
            }).sum::<f64>()).sum::<f64>()
        };
        let before_total = angular_momentum(&solver, 0, solver.config.radial_cells);
        let before_inner = angular_momentum(&solver, 0, solver.config.radial_cells / 2);
        let before_outer = angular_momentum(&solver, solver.config.radial_cells / 2, solver.config.radial_cells);
        let before_energy = solver.reductions().unwrap().2;

        solver.apply_viscosity_cooling(10.0).unwrap();

        let after_energy = solver.reductions().unwrap().2;
        let after_total = angular_momentum(&solver, 0, solver.config.radial_cells);
        let after_inner = angular_momentum(&solver, 0, solver.config.radial_cells / 2);
        let after_outer = angular_momentum(&solver, solver.config.radial_cells / 2, solver.config.radial_cells);
        assert!((after_total - before_total).abs() / before_total.abs() < 1e-12);
        assert!((after_energy - before_energy).abs() / before_energy.abs() < 1e-12,
            "closed-domain viscous stress work must conserve total energy");
        assert!(solver.viscous_heating > 0.0, "shear work must thermalize");
        assert!(after_inner < before_inner, "inner disk must lose angular momentum");
        assert!(after_outer > before_outer, "outer disk must gain angular momentum");
    }

    #[test]
    fn output_is_deterministic() {
        let (c, i) = setup();
        let mut a = PolarProtoplanetaryHydro::new(c.clone(), i.clone()).unwrap();
        let mut b = PolarProtoplanetaryHydro::new(c, i).unwrap();
        let da = a.advance(2.0).unwrap();
        let db = b.advance(2.0).unwrap();
        assert_eq!(serde_json::to_string(&da).unwrap(), serde_json::to_string(&db).unwrap());
    }
}
