//! Two-dimensional (r, phi), vertically integrated circumplanetary gas-disk evolution.
//! The solver conserves cell mass with finite-volume radial viscous and periodic
//! azimuthal transport. It is a reduced 2D alpha-disk model, not full radiation hydro.
use serde::{Deserialize, Serialize};

const G: f64 = 6.67430e-11;
const KB: f64 = 1.380649e-23;
const MP: f64 = 1.67262192369e-27;
const MAX_RADIAL_CELLS: usize = 512;
const MAX_AZIMUTHAL_CELLS: usize = 512;
const MAX_TOTAL_CELLS: usize = 65_536;
const MAX_STEPS: usize = 2_000_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryHydro2DInput {
    pub id: String,
    pub planet_mass_kg: f64,
    pub planet_radius_m: f64,
    pub radial_edges_m: Vec<f64>,
    pub azimuthal_cells: usize,
    /// Row-major: radial index * azimuthal_cells + azimuthal index.
    pub initial_gas_surface_density_kg_m2: Vec<f64>,
    /// Temperature is supplied per cell; no unrequested thermal closure is inferred.
    pub temperature_k: Vec<f64>,
    pub mean_molecular_weight: f64,
    pub alpha_viscosity: f64,
    pub duration_seconds: f64,
    /// Optional cell-centred photoevaporation sink, kg m^-2 s^-1.
    pub photoevaporation_rate_kg_m2_s: Option<Vec<f64>>,
    pub planet_accretion_inner_boundary: Option<bool>,
    /// Optional cumulative H/He mass that may cross the inner boundary onto the planet.
    /// Excess inner flux is returned to the innermost CPD annulus.
    pub maximum_accreted_by_planet_mass_kg: Option<f64>,
    pub maximum_time_steps: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryGasAccretionFrame {
    pub elapsed_time_seconds: f64,
    pub cumulative_accreted_by_planet_kg: f64,
    pub remaining_disk_gas_mass_kg: f64,
    pub instantaneous_accretion_rate_kg_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryHydro2DResult {
    pub id: String,
    pub radial_cells: usize,
    pub azimuthal_cells: usize,
    pub initial_gas_mass_kg: f64,
    pub final_gas_mass_kg: f64,
    pub accreted_by_planet_kg: f64,
    pub photoevaporated_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    /// Bounded time series (at most 257 frames) for downstream envelope coupling.
    pub accretion_history: Vec<CircumplanetaryGasAccretionFrame>,
    pub completed_steps: usize,
    pub elapsed_time_seconds: f64,
    pub radial_edges_m: Vec<f64>,
    pub gas_surface_density_kg_m2: Vec<f64>,
    pub viscosity_m2_s: Vec<f64>,
    pub azimuthal_angular_velocity_rad_s: Vec<f64>,
    pub maximum_timestep_seconds: f64,
    pub status: String,
    pub caveats: Vec<String>,
}

fn positive(x: f64, name: &str) -> Result<(), String> {
    if !x.is_finite() || x <= 0.0 { Err(format!("{name} must be finite and positive.")) } else { Ok(()) }
}
fn nonnegative(x: f64, name: &str) -> Result<(), String> {
    if !x.is_finite() || x < 0.0 { Err(format!("{name} must be finite and non-negative.")) } else { Ok(()) }
}
fn cell_area(r0: f64, r1: f64, dphi: f64) -> f64 {
    0.5 * (r1 * r1 - r0 * r0) * dphi
}
fn total_mass(edges: &[f64], nphi: usize, sigma: &[f64], dphi: f64) -> f64 {
    let mut sum = 0.0;
    for r in 0..edges.len() - 1 {
        let a = cell_area(edges[r], edges[r + 1], dphi);
        for p in 0..nphi { sum += sigma[r * nphi + p] * a; }
    }
    sum
}

/// Solve a tridiagonal system with the Thomas algorithm.
fn solve_tridiagonal(
    lower: &[f64],
    diagonal: &[f64],
    upper: &[f64],
    rhs: &[f64],
) -> Result<Vec<f64>, String> {
    let n = diagonal.len();
    if n == 0 || lower.len() != n || upper.len() != n || rhs.len() != n {
        return Err("Invalid tridiagonal system dimensions.".into());
    }
    let mut c = vec![0.0; n];
    let mut d = vec![0.0; n];
    let mut pivot = diagonal[0];
    if !pivot.is_finite() || pivot.abs() <= f64::MIN_POSITIVE {
        return Err("Singular CPD implicit radial operator.".into());
    }
    if n > 1 { c[0] = upper[0] / pivot; }
    d[0] = rhs[0] / pivot;
    for i in 1..n {
        pivot = diagonal[i] - lower[i] * c[i - 1];
        if !pivot.is_finite() || pivot.abs() <= f64::MIN_POSITIVE {
            return Err("Singular CPD implicit radial operator.".into());
        }
        if i + 1 < n { c[i] = upper[i] / pivot; }
        d[i] = (rhs[i] - lower[i] * d[i - 1]) / pivot;
    }
    let mut solution = vec![0.0; n];
    solution[n - 1] = d[n - 1];
    for i in (0..n - 1).rev() {
        solution[i] = d[i] - c[i] * solution[i + 1];
    }
    if solution.iter().any(|value| !value.is_finite() || *value < -1.0e-12) {
        return Err("Implicit CPD radial solve produced a negative or non-finite density.".into());
    }
    for value in &mut solution { *value = value.max(0.0); }
    Ok(solution)
}

/// Backward-Euler radial viscous diffusion. The implicit M-matrix preserves
/// non-negative surface density without the explicit dr^2/nu stability limit.
fn implicit_axisymmetric_radial_step(
    edges: &[f64],
    radii: &[f64],
    viscosity: &[f64],
    sigma: &[f64],
    nr: usize,
    np: usize,
    dt: f64,
) -> Result<Vec<f64>, String> {
    let mut result = vec![0.0; nr * np];
    let mut lower = vec![0.0; nr];
    let mut diagonal = vec![1.0; nr];
    let mut upper = vec![0.0; nr];
    let mut rhs = vec![0.0; nr];
    let mut area = vec![0.0; nr];
    for r in 0..nr {
        area[r] = 0.5 * (edges[r + 1] * edges[r + 1] - edges[r] * edges[r]);
    }

    // The absorbing inner boundary is an implicit linear sink.
    let inner_coefficient = 3.0 * edges[0].sqrt()
        * viscosity[0] * radii[0].sqrt() / (radii[0] - edges[0]);
    diagonal[0] += dt * inner_coefficient / area[0];

    for edge_index in 1..nr {
        let edge = edges[edge_index];
        let conductance = 3.0 * edge.sqrt() / (radii[edge_index] - radii[edge_index - 1]);
        let left = edge_index - 1;
        let right = edge_index;
        let left_q = viscosity[left] * radii[left].sqrt();
        let right_q = viscosity[right] * radii[right].sqrt();
        diagonal[left] += dt * conductance * left_q / area[left];
        upper[left] -= dt * conductance * right_q / area[left];
        lower[right] -= dt * conductance * left_q / area[right];
        diagonal[right] += dt * conductance * right_q / area[right];
    }

    for p in 0..np {
        for r in 0..nr { rhs[r] = sigma[r * np + p]; }
        let column = solve_tridiagonal(&lower, &diagonal, &upper, &rhs)?;
        for r in 0..nr { result[r * np + p] = column[r]; }
    }
    Ok(result)
}

/// Evolve a non-axisymmetric CPD using conservative polar finite volumes.
pub fn evolve_circumplanetary_hydrodynamics_2d(
    input: &CircumplanetaryHydro2DInput,
) -> Result<CircumplanetaryHydro2DResult, String> {
    if input.id.trim().is_empty() { return Err("id must not be empty.".into()); }
    for (v, n) in [
        (input.planet_mass_kg, "planetMassKg"),
        (input.planet_radius_m, "planetRadiusM"),
        (input.mean_molecular_weight, "meanMolecularWeight"),
        (input.duration_seconds, "durationSeconds"),
    ] { positive(v, n)?; }
    if !input.alpha_viscosity.is_finite() || !(0.0..=1.0).contains(&input.alpha_viscosity) {
        return Err("alphaViscosity must be within [0,1].".into());
    }
    let nr = input.radial_edges_m.len().saturating_sub(1);
    let np = input.azimuthal_cells;
    if !(4..=MAX_RADIAL_CELLS).contains(&nr)
        || !(4..=MAX_AZIMUTHAL_CELLS).contains(&np)
        || nr.saturating_mul(np) > MAX_TOTAL_CELLS {
        return Err("2D CPD grid exceeds supported radial/azimuthal dimensions.".into());
    }
    let count = nr * np;
    if input.initial_gas_surface_density_kg_m2.len() != count || input.temperature_k.len() != count {
        return Err("2D CPD surface-density and temperature arrays must contain radialCells*azimuthalCells values.".into());
    }
    if let Some(sink) = &input.photoevaporation_rate_kg_m2_s {
        if sink.len() != count { return Err("2D photoevaporation profile must match the flattened grid.".into()); }
        for (k, v) in sink.iter().enumerate() { nonnegative(*v, &format!("photoevaporationRate[{k}]"))?; }
    }
    if input.radial_edges_m.len() != nr + 1 { return Err("Invalid radial edge array.".into()); }
    for (k, edge) in input.radial_edges_m.iter().enumerate() {
        positive(*edge, &format!("radialEdgesM[{k}]"))?;
        if k > 0 && *edge <= input.radial_edges_m[k - 1] {
            return Err("radialEdgesM must be strictly increasing.".into());
        }
    }
    if input.radial_edges_m[0] < input.planet_radius_m {
        return Err("Inner disk edge lies inside the planet.".into());
    }
    let mut sigma = input.initial_gas_surface_density_kg_m2.clone();
    for (k, v) in sigma.iter().enumerate() { nonnegative(*v, &format!("surfaceDensity[{k}]"))?; }
    for (k, v) in input.temperature_k.iter().enumerate() { positive(*v, &format!("temperatureK[{k}]"))?; }

    let dphi = 2.0 * std::f64::consts::PI / np as f64;
    let radii: Vec<f64> = (0..nr).map(|r| 0.5 * (input.radial_edges_m[r] + input.radial_edges_m[r + 1])).collect();
    let mut nu = vec![0.0; count];
    let mut omega = vec![0.0; count];
    for r in 0..nr {
        for p in 0..np {
            let k = r * np + p;
            let om = (G * input.planet_mass_kg / radii[r].powi(3)).sqrt();
            let cs2 = KB * input.temperature_k[k] / (input.mean_molecular_weight * MP);
            let h = cs2.sqrt() / om;
            if h >= radii[r] { return Err(format!("2D CPD cell ({r},{p}) is not geometrically thin.")); }
            omega[k] = om;
            nu[k] = input.alpha_viscosity * cs2 / om;
        }
    }

    let initial = total_mass(&input.radial_edges_m, np, &sigma, dphi);
    let sink = input.photoevaporation_rate_kg_m2_s.clone().unwrap_or_else(|| vec![0.0; count]);
    let mut inner_accretion = input.planet_accretion_inner_boundary.unwrap_or(true);
    let maximum_accreted = input.maximum_accreted_by_planet_mass_kg.unwrap_or(f64::INFINITY);
    if !maximum_accreted.is_finite() && maximum_accreted != f64::INFINITY {
        return Err("maximumAccretedByPlanetMassKg must be finite and non-negative.".into());
    }
    if maximum_accreted < 0.0 {
        return Err("maximumAccretedByPlanetMassKg must be finite and non-negative.".into());
    }
    let max_steps = input.maximum_time_steps.unwrap_or(500_000);
    if max_steps == 0 || max_steps > MAX_STEPS {
        return Err(format!("maximumTimeSteps must be 1..={MAX_STEPS}."));
    }
    // An axisymmetric state is invariant under Keplerian azimuthal advection.
    // Detect it explicitly so orbital motion does not impose an artificial
    // sub-orbit timestep on a profile whose azimuthal flux divergence is zero.
    let axisymmetric = (0..nr).all(|r| {
        let base = r * np;
        (1..np).all(|p| {
            let k = base + p;
            let close = |a: f64, b: f64| (a - b).abs() <= 1.0e-12 * a.abs().max(b.abs()).max(1.0);
            close(sigma[k], sigma[base])
                && close(input.temperature_k[k], input.temperature_k[base])
                && close(sink[k], sink[base])
        })
    });

    // Radial flux is positive inward and expressed per radian; azimuthal
    // flux is positive toward increasing phi and spans each radial cell.
    let mut radial_flux = vec![0.0; (nr + 1) * np];
    let mut azimuthal_flux = vec![0.0; nr * np];
    let mut elapsed = 0.0;
    let mut steps = 0usize;
    let mut accreted = 0.0;
    let mut evaporated = 0.0;
    let mut max_dt: f64 = 0.0;
    // Keep output history bounded and within the caller's step budget.
    let history_intervals = 256usize.min(max_steps);
    let mut accretion_history = vec![CircumplanetaryGasAccretionFrame {
        elapsed_time_seconds: 0.0,
        cumulative_accreted_by_planet_kg: 0.0,
        remaining_disk_gas_mass_kg: initial,
        instantaneous_accretion_rate_kg_s: 0.0,
    }];
    let mut history_index = 0usize;

    while elapsed < input.duration_seconds {
        if steps >= max_steps { return Err(format!("2D CPD hydro exceeded maximumTimeSteps={max_steps}.")); }
        let final_history_interval = history_index + 1 >= history_intervals;
        // Derive each frame boundary from its integer index rather than
        // repeatedly adding a floating-point interval (which can leave a
        // tiny remainder after the caller's exact step budget is exhausted).
        let next_history_time = if final_history_interval {
            input.duration_seconds
        } else {
            input.duration_seconds * (history_index + 1) as f64 / history_intervals as f64
        };
        let mut dt = input.duration_seconds - elapsed;
        for r in 0..nr {
            let dr = input.radial_edges_m[r + 1] - input.radial_edges_m[r];
            for p in 0..np {
                let k = r * np + p;
                if axisymmetric {
                    // The radial operator is solved with positivity-preserving
                    // backward Euler. Advance to the next retained history frame
                    // rather than taking millions of substeps below the temporal
                    // resolution exposed by this API (256 intervals).
                    // Sink depletion may still impose a smaller accuracy step.
                    dt = dt.min((next_history_time - elapsed).max(0.0));
                } else {
                    if nu[k] > 0.0 { dt = dt.min(0.08 * dr * dr / nu[k]); }
                    dt = dt.min(0.4 * dphi / omega[k]);
                }
                if !axisymmetric && sink[k] > 0.0 && sigma[k] > 0.0 {
                    // Explicit non-axisymmetric sink update needs a positivity
                    // limit. Axisymmetric sink loss is capped conservatively
                    // by available cell mass in the update below.
                    dt = dt.min(0.2 * sigma[k] / sink[k]);
                }
            }
        }
        if !dt.is_finite() || dt <= 0.0 { return Err("Invalid adaptive 2D CPD timestep.".into()); }

        radial_flux.fill(0.0);
        // Zero-torque absorbing inner boundary; zero mass flux at outer edge.
        if inner_accretion {
            let edge = input.radial_edges_m[0];
            for p in 0..np {
                let k = p;
                let q = sigma[k] * nu[k] * radii[0].sqrt();
                radial_flux[p] = 3.0 * edge.sqrt() * q / (radii[0] - edge);
            }
        }
        for edge_index in 1..nr {
            let re = input.radial_edges_m[edge_index];
            for p in 0..np {
                let kl = (edge_index - 1) * np + p;
                let kr = edge_index * np + p;
                let ql = sigma[kl] * nu[kl] * radii[edge_index - 1].sqrt();
                let qr = sigma[kr] * nu[kr] * radii[edge_index].sqrt();
                radial_flux[edge_index * np + p] =
                    3.0 * re.sqrt() * (qr - ql) / (radii[edge_index] - radii[edge_index - 1]);
            }
        }

        azimuthal_flux.fill(0.0);
        if !axisymmetric {
            for r in 0..nr {
                let dr = input.radial_edges_m[r + 1] - input.radial_edges_m[r];
                for p in 0..np {
                    let k = r * np + p;
                    let face_sigma = sigma[k];
                    let vphi = radii[r] * omega[k];
                    azimuthal_flux[k] = face_sigma * vphi * dr;
                }
            }
        }

        let mut next_sigma = if axisymmetric {
            implicit_axisymmetric_radial_step(
                &input.radial_edges_m, &radii, &nu, &sigma, nr, np, dt,
            )?
        } else {
            sigma.clone()
        };
        if axisymmetric {
            // Reconstruct conservative interface fluxes from the implicit state.
            // This makes the accreted-mass ledger use the same backward-Euler
            // boundary flux as the density update.
            for p in 0..np {
                let k = p;
                radial_flux[p] = 3.0 * input.radial_edges_m[0].sqrt()
                    * next_sigma[k] * nu[k] * radii[0].sqrt()
                    / (radii[0] - input.radial_edges_m[0]);
            }
            for edge_index in 1..nr {
                let edge = input.radial_edges_m[edge_index];
                let conductance = 3.0 * edge.sqrt()
                    / (radii[edge_index] - radii[edge_index - 1]);
                for p in 0..np {
                    let kl = (edge_index - 1) * np + p;
                    let kr = edge_index * np + p;
                    let ql = next_sigma[kl] * nu[kl] * radii[edge_index - 1].sqrt();
                    let qr = next_sigma[kr] * nu[kr] * radii[edge_index].sqrt();
                    radial_flux[edge_index * np + p] = conductance * (qr - ql);
                }
            }
            for r in 0..nr {
                let area = cell_area(input.radial_edges_m[r], input.radial_edges_m[r + 1], dphi);
                for p in 0..np {
                    let k = r * np + p;
                    let current_mass = next_sigma[k] * area;
                    let photo_loss = (sink[k] * area).min(current_mass / dt);
                    next_sigma[k] = (current_mass - dt * photo_loss).max(0.0) / area;
                    evaporated += dt * photo_loss;
                }
            }
        } else {
            for r in 0..nr {
                let area = cell_area(input.radial_edges_m[r], input.radial_edges_m[r + 1], dphi);
                for p in 0..np {
                    let k = r * np + p;
                    let radial_in = radial_flux[r * np + p] * dphi;
                    let radial_out = radial_flux[(r + 1) * np + p] * dphi;
                    let phi_in = azimuthal_flux[r * np + (p + np - 1) % np];
                    let phi_out = azimuthal_flux[k];
                    let current_mass = sigma[k] * area;
                    let photo_loss = (sink[k] * area).min(current_mass / dt);
                    let updated_mass = current_mass + dt * (radial_out - radial_in + phi_in - phi_out - photo_loss);
                    if !updated_mass.is_finite() || updated_mass < -initial.max(1.0) * 1.0e-12 {
                        return Err(format!("Negative/non-finite 2D CPD cell mass at ({r},{p}); reduce timestep."));
                    }
                    next_sigma[k] = updated_mass.max(0.0) / area;
                    evaporated += dt * photo_loss;
                }
            }
        }
        let inner_rate: f64 = (0..np).map(|p| radial_flux[p] * dphi).sum();
        if inner_rate < -initial.max(1.0) * 1.0e-14 {
            return Err("The inner CPD boundary produced an unphysical outward mass sink.".into());
        }
        let requested_inner_mass = dt * inner_rate.max(0.0);
        let remaining_planet_capacity = (maximum_accreted - accreted).max(0.0);
        let accepted_inner_mass = requested_inner_mass.min(remaining_planet_capacity);
        let returned_inner_mass = requested_inner_mass - accepted_inner_mass;
        if returned_inner_mass > 0.0 && requested_inner_mass > 0.0 {
            let inner_area = cell_area(input.radial_edges_m[0], input.radial_edges_m[1], dphi);
            let positive_flux_total = (0..np)
                .map(|p| radial_flux[p].max(0.0) * dphi)
                .sum::<f64>();
            if positive_flux_total > 0.0 {
                for p in 0..np {
                    let sector_flux_mass = dt * radial_flux[p].max(0.0) * dphi;
                    let returned_sector_mass = returned_inner_mass
                        * sector_flux_mass / (dt * positive_flux_total);
                    next_sigma[p] += returned_sector_mass / inner_area;
                }
            }
        }
        accreted += accepted_inner_mass;
        let accepted_inner_rate = if dt > 0.0 { accepted_inner_mass / dt } else { 0.0 };
        if remaining_planet_capacity <= requested_inner_mass {
            inner_accretion = false;
        }
        sigma = next_sigma;
        elapsed += dt;
        let history_tolerance = input.duration_seconds * 1.0e-14;
        if final_history_interval && elapsed + history_tolerance >= input.duration_seconds {
            elapsed = input.duration_seconds;
        }
        steps += 1;
        if elapsed + history_tolerance >= next_history_time
            || elapsed >= input.duration_seconds {
            let remaining = total_mass(&input.radial_edges_m, np, &sigma, dphi);
            accretion_history.push(CircumplanetaryGasAccretionFrame {
                elapsed_time_seconds: elapsed.min(input.duration_seconds),
                cumulative_accreted_by_planet_kg: accreted,
                remaining_disk_gas_mass_kg: remaining,
                instantaneous_accretion_rate_kg_s: accepted_inner_rate,
            });
            while history_index < history_intervals {
                let following_time = if history_index + 1 >= history_intervals {
                    input.duration_seconds
                } else {
                    input.duration_seconds * (history_index + 1) as f64 / history_intervals as f64
                };
                if following_time > elapsed + history_tolerance { break; }
                history_index += 1;
            }
        }
        max_dt = max_dt.max(dt);
    }

    let final_mass = total_mass(&input.radial_edges_m, np, &sigma, dphi);
    let residual = initial - final_mass - accreted - evaporated;
    if residual.abs() / initial.max(1.0) > 1.0e-7 {
        return Err(format!("2D CPD mass ledger residual {:.6e}.", residual / initial.max(1.0)));
    }
    Ok(CircumplanetaryHydro2DResult {
        id: input.id.clone(), radial_cells: nr, azimuthal_cells: np,
        initial_gas_mass_kg: initial, final_gas_mass_kg: final_mass,
        accreted_by_planet_kg: accreted, photoevaporated_mass_kg: evaporated,
        mass_conservation_error_kg: residual, accretion_history, completed_steps: steps,
        elapsed_time_seconds: elapsed, radial_edges_m: input.radial_edges_m.clone(),
        gas_surface_density_kg_m2: sigma, viscosity_m2_s: nu,
        azimuthal_angular_velocity_rad_s: omega, maximum_timestep_seconds: max_dt,
        status: if final_mass > 0.0 { "evolved" } else { "depleted" }.into(),
        caveats: vec![
            "This is a 2D (r,phi), vertically integrated alpha-viscous transport model with periodic Keplerian azimuthal advection.".into(),
            "Radial viscous transport uses the axisymmetric thin-disk diffusion operator independently at each azimuth; non-axisymmetric pressure forces, spiral shocks and wave torques are not solved.".into(),
            "Temperature is prescribed per cell; radiative transfer, energy conservation, magnetic stresses, self-gravity and vertical structure are not included.".into(),
            "The outer radial boundary is closed; mass supply from the circumstellar disk must be coupled explicitly.".into(),
            "An optional parent-envelope cap limits cumulative inner-boundary accretion; excess flux is retained in the innermost CPD annulus.".into(),
            "This module produces a gas-disk state only. Satellite solids/accretion must consume its output through an explicit dust/solid coupling model.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(np: usize, alpha: f64) -> CircumplanetaryHydro2DInput {
        let nr = 12;
        let edges: Vec<f64> = (0..=nr).map(|k| 1.5e8 + k as f64 * 7.0e8 / nr as f64).collect();
        let mut density = vec![1000.0; nr * np];
        for r in 0..nr { density[r * np] *= 1.5; }
        CircumplanetaryHydro2DInput {
            id: "cpd-2d-test".into(), planet_mass_kg: 1.898e27, planet_radius_m: 7.0e7,
            radial_edges_m: edges, azimuthal_cells: np,
            initial_gas_surface_density_kg_m2: density,
            temperature_k: vec![150.0; nr * np], mean_molecular_weight: 2.34,
            alpha_viscosity: alpha, duration_seconds: 2.0e4,
            photoevaporation_rate_kg_m2_s: None, planet_accretion_inner_boundary: Some(alpha > 0.0), maximum_accreted_by_planet_mass_kg: None,
            maximum_time_steps: Some(200_000),
        }
    }

    #[test]
    fn parent_envelope_cap_returns_excess_inner_flux_to_cpd() {
        let mut unlimited_input = fixture(8, 1.0e-3);
        let unlimited = evolve_circumplanetary_hydrodynamics_2d(&unlimited_input).unwrap();
        assert!(unlimited.accreted_by_planet_kg > 0.0);
        let cap = unlimited.accreted_by_planet_kg * 0.5;
        unlimited_input.maximum_accreted_by_planet_mass_kg = Some(cap);
        let limited = evolve_circumplanetary_hydrodynamics_2d(&unlimited_input).unwrap();
        assert!((limited.accreted_by_planet_kg - cap).abs() <= cap * 1.0e-10);
        assert!(limited.final_gas_mass_kg > unlimited.final_gas_mass_kg);
        assert!(limited.mass_conservation_error_kg.abs()
            <= limited.initial_gas_mass_kg.max(1.0) * 1.0e-7);
    }

    #[test]
    fn periodic_azimuthal_advection_preserves_mass_and_moves_asymmetry() {
        let input = fixture(16, 0.0);
        let result = evolve_circumplanetary_hydrodynamics_2d(&input).unwrap();
        assert_eq!(result.gas_surface_density_kg_m2.len(), 12 * 16);
        assert!(result.mass_conservation_error_kg.abs() / result.initial_gas_mass_kg.max(1.0) < 1.0e-10);
        assert_ne!(result.gas_surface_density_kg_m2, input.initial_gas_surface_density_kg_m2);
        assert_eq!(result.accreted_by_planet_kg, 0.0);
    }

    #[test]
    fn axisymmetric_long_duration_avoids_artificial_orbital_cfl_limit() {
        let mut input = fixture(8, 1.0e-3);
        input.initial_gas_surface_density_kg_m2 = vec![1000.0; 12 * 8];
        input.duration_seconds = 1.0e9;
        input.maximum_time_steps = Some(2_000);
        let result = evolve_circumplanetary_hydrodynamics_2d(&input).unwrap();
        assert!(result.completed_steps < 2_000);
        assert!(result.mass_conservation_error_kg.abs() / result.initial_gas_mass_kg < 1.0e-7);
    }

    #[test]
    fn implicit_axisymmetric_radial_transport_avoids_explicit_cfl_step_count() {
        let mut input = fixture(8, 1.0e-3);
        input.initial_gas_surface_density_kg_m2 = vec![1000.0; 12 * 8];
        input.duration_seconds = 1.0e12;
        input.maximum_time_steps = Some(20_000);
        let result = evolve_circumplanetary_hydrodynamics_2d(&input).unwrap();
        assert!(result.completed_steps < 20_000);
        assert!(result.final_gas_mass_kg < result.initial_gas_mass_kg);
        assert!(result.mass_conservation_error_kg.abs() / result.initial_gas_mass_kg < 1.0e-7);
        assert!(result.gas_surface_density_kg_m2.iter().all(|value| value.is_finite() && *value >= 0.0));
    }

    #[test]
    fn axisymmetric_implicit_transport_respects_history_resolution_for_very_long_intervals() {
        let mut input = fixture(8, 1.0e-3);
        input.initial_gas_surface_density_kg_m2 = vec![1000.0; 12 * 8];
        input.duration_seconds = 1.0e15;
        input.maximum_time_steps = Some(300);
        let result = evolve_circumplanetary_hydrodynamics_2d(&input).unwrap();

        assert!(result.completed_steps <= 256);
        assert_eq!(result.accretion_history.len(), 257);
        assert!((result.elapsed_time_seconds - input.duration_seconds).abs()
            <= input.duration_seconds * 1.0e-12);
        assert!(result.mass_conservation_error_kg.abs() / result.initial_gas_mass_kg < 1.0e-7);
        assert!(result.gas_surface_density_kg_m2.iter().all(|value| value.is_finite() && *value >= 0.0));
    }

    #[test]
    fn axisymmetric_photoevaporation_respects_small_step_budget_without_subcycling() {
        let mut input = fixture(8, 1.0e-3);
        input.duration_seconds = 1.0e12;
        input.initial_gas_surface_density_kg_m2 = vec![1000.0; 12 * 8];
        input.photoevaporation_rate_kg_m2_s = Some(vec![1.0e-10; 12 * 8]);
        input.maximum_time_steps = Some(100);
        let result = evolve_circumplanetary_hydrodynamics_2d(&input).unwrap();

        assert!(result.completed_steps <= 100);
        assert!(result.photoevaporated_mass_kg > 0.0);
        assert!(result.mass_conservation_error_kg.abs() / result.initial_gas_mass_kg < 1.0e-7);
        assert!(result.gas_surface_density_kg_m2.iter().all(|value| value.is_finite() && *value >= 0.0));
    }

    #[test]
    fn viscous_radial_transport_and_photoevaporation_close_mass_ledger() {
        let mut input = fixture(8, 1.0e-3);
        input.duration_seconds = 1.0e6;
        input.photoevaporation_rate_kg_m2_s = Some(vec![1.0e-14; 12 * 8]);
        let result = evolve_circumplanetary_hydrodynamics_2d(&input).unwrap();
        assert!(result.accreted_by_planet_kg > 0.0);
        assert!(result.photoevaporated_mass_kg > 0.0);
        assert!(result.final_gas_mass_kg < result.initial_gas_mass_kg);
        assert!(result.mass_conservation_error_kg.abs() / result.initial_gas_mass_kg < 1.0e-7);
        assert!(result.gas_surface_density_kg_m2.iter().all(|x| x.is_finite() && *x >= 0.0));
    }

    #[test]
    fn zero_gas_disk_remains_empty_and_closes_mass_ledger() {
        let mut input = fixture(8, 1.0e-3);
        input.initial_gas_surface_density_kg_m2.fill(0.0);
        input.duration_seconds = 1.0e8;
        let result = evolve_circumplanetary_hydrodynamics_2d(&input).unwrap();
        assert_eq!(result.initial_gas_mass_kg, 0.0);
        assert_eq!(result.final_gas_mass_kg, 0.0);
        assert_eq!(result.accreted_by_planet_kg, 0.0);
        assert_eq!(result.photoevaporated_mass_kg, 0.0);
        assert_eq!(result.mass_conservation_error_kg, 0.0);
        assert!(result.gas_surface_density_kg_m2.iter().all(|x| *x == 0.0));
    }

    #[test]
    fn accretion_history_is_bounded_monotonic_and_closes_against_final_disk_mass() {
        let mut input = fixture(8, 1.0e-3);
        input.duration_seconds = 1.0e6;
        let result = evolve_circumplanetary_hydrodynamics_2d(&input).unwrap();
        assert!(result.accretion_history.len() >= 2);
        assert!(result.accretion_history.len() <= 257);
        assert_eq!(result.accretion_history.first().unwrap().elapsed_time_seconds, 0.0);
        let last = result.accretion_history.last().unwrap();
        assert!((last.elapsed_time_seconds - input.duration_seconds).abs()
            <= input.duration_seconds * 1.0e-12);
        assert!((last.cumulative_accreted_by_planet_kg - result.accreted_by_planet_kg).abs()
            <= result.initial_gas_mass_kg.max(1.0) * 1.0e-12);
        assert!((last.remaining_disk_gas_mass_kg - result.final_gas_mass_kg).abs()
            <= result.initial_gas_mass_kg.max(1.0) * 1.0e-12);
        assert!(result.accretion_history.windows(2).all(|w|
            w[1].elapsed_time_seconds > w[0].elapsed_time_seconds
            && w[1].cumulative_accreted_by_planet_kg >= w[0].cumulative_accreted_by_planet_kg
            && w[1].remaining_disk_gas_mass_kg <= w[0].remaining_disk_gas_mass_kg
                + result.initial_gas_mass_kg * 1.0e-12
        ));
    }

    #[test]
    fn rejects_bad_dimensions_and_non_thin_disk() {
        let mut input = fixture(8, 1.0e-3);
        input.azimuthal_cells = 7;
        assert!(evolve_circumplanetary_hydrodynamics_2d(&input).unwrap_err().contains("arrays"));
        let mut input = fixture(8, 1.0e-3);
        input.temperature_k = vec![1.0e10; 12 * 8];
        assert!(evolve_circumplanetary_hydrodynamics_2d(&input).unwrap_err().contains("not geometrically thin"));
    }
}
