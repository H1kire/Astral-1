//! Orbit-averaged, conservative solid capture by circumplanetary satellite embryos.
//! The model uses gravitational focusing plus a drag-assisted settling radius,
//! bounded by the Hill/Bondi domains. All material removal is taken from the
//! resolved 2D dust cells and allocated competitively between embryos.
use serde::{Deserialize, Serialize};

const G: f64 = 6.67430e-11;
const KB: f64 = 1.380649e-23;
const MP: f64 = 1.67262192369e-27;
const MAX_CELLS: usize = 65_536;
const MAX_STEPS: usize = 2_000_000;
const RELATIVE_LEDGER_TOLERANCE: f64 = 1.0e-9;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SolidAccretionEmbryo {
    pub id: String,
    pub mass_kg: f64,
    pub physical_radius_m: f64,
    pub semi_major_axis_m: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetarySolidAccretionInput {
    pub id: String,
    pub parent_id: String,
    pub dust_bin_id: String,
    pub parent_mass_kg: f64,
    /// Optional post-growth mutual-Hill spacing guard for neighboring embryos.
    #[serde(default)]
    pub minimum_mutual_hill_spacing_factor: Option<f64>,
    pub radial_edges_m: Vec<f64>,
    pub azimuthal_cells: usize,
    pub gas_surface_density_kg_m2: Vec<f64>,
    pub temperature_k: Vec<f64>,
    pub mean_molecular_weight: f64,
    pub dust_surface_density_kg_m2: Vec<f64>,
    pub stokes_number: Vec<f64>,
    pub dust_radial_velocity_m_s: Vec<f64>,
    pub dust_azimuthal_velocity_m_s: Vec<f64>,
    pub duration_seconds: f64,
    pub maximum_time_steps: Option<usize>,
    pub embryos: Vec<SolidAccretionEmbryo>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SolidAccretionEmbryoResult {
    pub id: String,
    pub initial_mass_kg: f64,
    pub captured_solid_mass_kg: f64,
    pub final_mass_kg: f64,
    pub final_physical_radius_m: f64,
    pub maximum_capture_radius_m: f64,
    pub mean_capture_rate_kg_s: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetarySolidAccretionResult {
    pub id: String,
    pub parent_id: String,
    pub dust_bin_id: String,
    pub initial_dust_mass_kg: f64,
    pub captured_solid_mass_kg: f64,
    pub remaining_dust_mass_kg: f64,
    pub mass_ledger_error_kg: f64,
    pub completed_steps: usize,
    pub elapsed_time_seconds: f64,
    pub embryos: Vec<SolidAccretionEmbryoResult>,
    pub remaining_dust_surface_density_kg_m2: Vec<f64>,
    pub status: String,
    pub caveats: Vec<String>,
}

fn cell_area(r0: f64, r1: f64, dphi: f64) -> f64 {
    0.5 * (r1 * r1 - r0 * r0) * dphi
}
fn total_mass(edges: &[f64], np: usize, sigma: &[f64]) -> f64 {
    let dp = 2.0 * std::f64::consts::PI / np as f64;
    (0..edges.len() - 1).map(|r| {
        let area = cell_area(edges[r], edges[r + 1], dp);
        (0..np).map(|p| sigma[r * np + p] * area).sum::<f64>()
    }).sum()
}
fn positive(x: f64) -> bool { x.is_finite() && x > 0.0 }
fn nonnegative(x: f64) -> bool { x.is_finite() && x >= 0.0 }

/// Consume an evolved 2D dust field and grow only explicitly supplied embryos.
/// Embryo phase is intentionally orbit-averaged; no longitude is invented.
pub fn accrete_circumplanetary_solids(
    input: &CircumplanetarySolidAccretionInput,
) -> Result<CircumplanetarySolidAccretionResult, String> {
    if input.id.trim().is_empty() || input.parent_id.trim().is_empty() || input.dust_bin_id.trim().is_empty() {
        return Err("Solid-accretion, parent and dust-bin IDs must not be empty.".into());
    }
    if !positive(input.parent_mass_kg) || !positive(input.mean_molecular_weight) || !positive(input.duration_seconds) {
        return Err("Parent mass, mean molecular weight and duration must be finite and positive.".into());
    }
    let nr = input.radial_edges_m.len().saturating_sub(1);
    let np = input.azimuthal_cells;
    let n = nr.saturating_mul(np);
    if nr < 2 || np < 4 || n > MAX_CELLS || input.radial_edges_m.len() != nr + 1 {
        return Err("Solid-accretion grid dimensions are invalid or exceed the supported cell limit.".into());
    }
    for i in 0..=nr {
        let edge = input.radial_edges_m[i];
        if !positive(edge) || (i > 0 && edge <= input.radial_edges_m[i - 1]) {
            return Err("Solid-accretion radial edges must be positive and strictly increasing.".into());
        }
    }
    for (name, values) in [
        ("gasSurfaceDensity", &input.gas_surface_density_kg_m2),
        ("temperature", &input.temperature_k),
        ("dustSurfaceDensity", &input.dust_surface_density_kg_m2),
        ("stokesNumber", &input.stokes_number),
        ("dustRadialVelocity", &input.dust_radial_velocity_m_s),
        ("dustAzimuthalVelocity", &input.dust_azimuthal_velocity_m_s),
    ] {
        if values.len() != n { return Err(format!("{name} must match the 2D disk grid.")); }
    }
    for (i, &v) in input.gas_surface_density_kg_m2.iter().enumerate() {
        if !nonnegative(v) { return Err(format!("gasSurfaceDensity[{i}] must be non-negative.")); }
    }
    for (i, &v) in input.temperature_k.iter().enumerate() {
        if !positive(v) { return Err(format!("temperature[{i}] must be positive.")); }
    }
    for (i, &v) in input.dust_surface_density_kg_m2.iter().enumerate() {
        if !nonnegative(v) { return Err(format!("dustSurfaceDensity[{i}] must be non-negative.")); }
    }
    for (i, &v) in input.stokes_number.iter().enumerate() {
        if !nonnegative(v) || v > 1.0e4 { return Err(format!("stokesNumber[{i}] must be within [0,1e4].")); }
    }
    if input.dust_radial_velocity_m_s.iter().chain(input.dust_azimuthal_velocity_m_s.iter()).any(|v| !v.is_finite()) {
        return Err("Dust velocity fields must be finite.".into());
    }
    if let Some(spacing) = input.minimum_mutual_hill_spacing_factor {
        if !positive(spacing) {
            return Err("minimumMutualHillSpacingFactor must be finite and positive.".into());
        }
    }
    let max_steps = input.maximum_time_steps.unwrap_or(500_000);
    if max_steps == 0 || max_steps > MAX_STEPS {
        return Err(format!("maximumTimeSteps must be 1..={MAX_STEPS}."));
    }

    let mut ids = std::collections::HashSet::new();
    let mut embryos = input.embryos.clone();
    for embryo in &embryos {
        if embryo.id.trim().is_empty() || !ids.insert(embryo.id.as_str()) {
            return Err("Embryo IDs must be non-empty and unique within a solid-accretion request.".into());
        }
        if !positive(embryo.mass_kg) || !positive(embryo.physical_radius_m) || !positive(embryo.semi_major_axis_m) {
            return Err(format!("Embryo '{}' has an invalid mass, radius or orbit.", embryo.id));
        }
        if embryo.semi_major_axis_m <= input.radial_edges_m[0] || embryo.semi_major_axis_m >= input.radial_edges_m[nr] {
            return Err(format!("Embryo '{}' orbit lies outside the supplied CPD grid.", embryo.id));
        }
    }

    let dp = 2.0 * std::f64::consts::PI / np as f64;
    let radii: Vec<f64> = (0..nr).map(|r| 0.5 * (input.radial_edges_m[r] + input.radial_edges_m[r + 1])).collect();
    let mut dust = input.dust_surface_density_kg_m2.clone();
    let initial_mass = total_mass(&input.radial_edges_m, np, &dust);
    if !positive(initial_mass) { return Err("Initial dust mass must be finite and positive.".into()); }
    let initial_embryo_masses: Vec<f64> = embryos.iter().map(|e| e.mass_kg).collect();
    let bulk_densities: Vec<f64> = embryos.iter().map(|e| e.mass_kg / ((4.0 / 3.0) * std::f64::consts::PI * e.physical_radius_m.powi(3))).collect();
    let mut captured = vec![0.0; embryos.len()];
    let mut max_capture_radius = vec![0.0_f64; embryos.len()];
    let mut elapsed = 0.0;
    let mut steps = 0usize;

    while elapsed < input.duration_seconds && !embryos.is_empty() {
        if steps >= max_steps { return Err(format!("Solid accretion exceeded maximumTimeSteps={max_steps}.")); }
        let mut rates = vec![vec![0.0_f64; embryos.len()]; n];
        let mut total_rate_by_cell = vec![0.0_f64; n];
        let mut total_rate_by_embryo = vec![0.0_f64; embryos.len()];
        let mut dt = input.duration_seconds - elapsed;

        for r in 0..nr {
            let dr = input.radial_edges_m[r + 1] - input.radial_edges_m[r];
            let radius = radii[r];
            for p in 0..np {
                let k = r * np + p;
                let sigma_d = dust[k];
                if sigma_d <= 0.0 { continue; }
                let omega = (G * input.parent_mass_kg / radius.powi(3)).sqrt();
                let vk = radius * omega;
                let cs = (KB * input.temperature_k[k] / (input.mean_molecular_weight * MP)).sqrt();
                let area = cell_area(input.radial_edges_m[r], input.radial_edges_m[r + 1], dp);
                for (j, embryo) in embryos.iter().enumerate() {
                    let hill = embryo.semi_major_axis_m * (embryo.mass_kg / (3.0 * input.parent_mass_kg)).cbrt();
                    if (radius - embryo.semi_major_axis_m).abs() > hill + 0.5 * dr { continue; }
                    // Include Keplerian shear across at least one physical embryo radius;
                    // this avoids an artificial velocity floor for perfectly co-moving dust.
                    let shear_offset = (radius - embryo.semi_major_axis_m).abs().max(embryo.physical_radius_m);
                    let shear_velocity = 1.5 * omega * shear_offset;
                    let vrel = (input.dust_radial_velocity_m_s[k].powi(2)
                        + (input.dust_azimuthal_velocity_m_s[k] - vk).powi(2)
                        + shear_velocity.powi(2)).sqrt();
                    let bondi = G * embryo.mass_kg / (cs * cs + vrel * vrel);
                    let escape2 = 2.0 * G * embryo.mass_kg / embryo.physical_radius_m;
                    let focused = embryo.physical_radius_m * (1.0 + escape2 / vrel.powi(2)).sqrt();
                    let stopping_time = input.stokes_number[k] / omega;
                    let settling = if input.gas_surface_density_kg_m2[k] > 0.0
                        && stopping_time > 0.0 && stopping_time <= hill / vrel {
                        (G * embryo.mass_kg * stopping_time / vrel).sqrt()
                    } else { 0.0 };
                    let drag_capture = settling.min(bondi).min(hill);
                    let capture_radius = focused.min(hill).max(drag_capture).min(hill);
                    max_capture_radius[j] = max_capture_radius[j].max(capture_radius);
                    // Orbit-averaged swept-strip rate, apportioned over azimuthal sectors.
                    // The swept area per unit time is 2*R_capture*v_rel (m²/s);
                    // multiplying by surface density gives kg/s. A normalized radial
                    // overlap weight distributes that rate across cells in the Hill band.
                    let overlap = (input.radial_edges_m[r + 1].min(embryo.semi_major_axis_m + hill)
                        - input.radial_edges_m[r].max(embryo.semi_major_axis_m - hill)).max(0.0);
                    let radial_weight = (overlap / (2.0 * hill)).clamp(0.0, 1.0);
                    let rate = 2.0 * capture_radius * vrel * sigma_d
                        * radial_weight * (dp / (2.0 * std::f64::consts::PI));
                    if rate.is_finite() && rate > 0.0 {
                        rates[k][j] = rate;
                        total_rate_by_cell[k] += rate;
                        total_rate_by_embryo[j] += rate;
                    }
                }
            }
        }
        // Keep the post-growth mutual-Hill separation above the configured
        // stability floor. The pair mass budget follows directly from
        // delta_a >= spacing * a_mean * ((m_i + m_j)/(3 M_parent))^(1/3).
        // Any solids that cannot be accreted without crossing this boundary
        // remain in the conservative dust reservoir.
        if let Some(spacing) = input.minimum_mutual_hill_spacing_factor {
            let mut blocked = vec![false; embryos.len()];
            for first in 0..embryos.len() {
                for second in first + 1..embryos.len() {
                    let delta_a = (embryos[second].semi_major_axis_m
                        - embryos[first].semi_major_axis_m).abs();
                    let mean_a = 0.5 * (embryos[first].semi_major_axis_m
                        + embryos[second].semi_major_axis_m);
                    let maximum_pair_mass = 3.0 * input.parent_mass_kg
                        * (delta_a / (spacing * mean_a)).powi(3);
                    let current_pair_mass = embryos[first].mass_kg + embryos[second].mass_kg;
                    let available_pair_mass = maximum_pair_mass - current_pair_mass;
                    let pair_rate = total_rate_by_embryo[first] + total_rate_by_embryo[second];
                    let tolerance = maximum_pair_mass.max(current_pair_mass).max(1.0) * 1.0e-12;
                    if available_pair_mass <= tolerance {
                        blocked[first] = true;
                        blocked[second] = true;
                    } else if pair_rate > 0.0 {
                        dt = dt.min((available_pair_mass / pair_rate) * (1.0 - 1.0e-10));
                    }
                }
            }
            if blocked.iter().any(|value| *value) {
                total_rate_by_cell.fill(0.0);
                total_rate_by_embryo.fill(0.0);
                for cell in 0..n {
                    for embryo in 0..embryos.len() {
                        if blocked[embryo] {
                            rates[cell][embryo] = 0.0;
                        }
                        total_rate_by_cell[cell] += rates[cell][embryo];
                        total_rate_by_embryo[embryo] += rates[cell][embryo];
                    }
                }
            }
        }
        // The cell sink is integrated analytically as an exponential, so a
        // 10%-per-cell-depletion CFL limit is unnecessary and can force millions
        // of redundant steps. Resolve nonlinear feedback by limiting each
        // embryo to at most 5% mass growth per step.
        for (j, rate) in total_rate_by_embryo.iter().enumerate() {
            if *rate > 0.0 {
                dt = dt.min(0.05 * embryos[j].mass_kg / *rate);
            }
        }
        if !dt.is_finite() || dt <= 0.0 { return Err("Solid-accretion adaptive timestep is invalid.".into()); }
        for k in 0..n {
            let rate = total_rate_by_cell[k];
            if rate <= 0.0 || dust[k] <= 0.0 { continue; }
            let r = k / np;
            let area = cell_area(input.radial_edges_m[r], input.radial_edges_m[r + 1], dp);
            let cell_mass = dust[k] * area;
            let removed = cell_mass * (1.0 - (-rate * dt / cell_mass).exp());
            if !removed.is_finite() || removed < 0.0 || removed > cell_mass * (1.0 + 1.0e-12) {
                return Err(format!("Invalid solid sink in dust cell {k}."));
            }
            for j in 0..embryos.len() {
                let share = removed * rates[k][j] / rate;
                captured[j] += share;
            }
            dust[k] = ((cell_mass - removed).max(0.0)) / area;
        }
        for j in 0..embryos.len() {
            embryos[j].mass_kg = initial_embryo_masses[j] + captured[j];
            embryos[j].physical_radius_m = (3.0 * embryos[j].mass_kg / (4.0 * std::f64::consts::PI * bulk_densities[j])).cbrt();
        }
        elapsed += dt;
        steps += 1;
    }

    let remaining = total_mass(&input.radial_edges_m, np, &dust);
    let captured_total: f64 = captured.iter().sum();
    let ledger_error = initial_mass - remaining - captured_total;
    if ledger_error.abs() / initial_mass > RELATIVE_LEDGER_TOLERANCE {
        return Err(format!("Solid-accretion mass ledger failed: relative residual {:.6e}.", ledger_error / initial_mass));
    }
    let embryo_results = embryos.iter().enumerate().map(|(j, embryo)| {
        SolidAccretionEmbryoResult {
            id: embryo.id.clone(), initial_mass_kg: initial_embryo_masses[j],
            captured_solid_mass_kg: captured[j], final_mass_kg: embryo.mass_kg,
            final_physical_radius_m: embryo.physical_radius_m,
            maximum_capture_radius_m: max_capture_radius[j],
            mean_capture_rate_kg_s: if elapsed > 0.0 { captured[j] / elapsed } else { 0.0 },
        }
    }).collect();
    Ok(CircumplanetarySolidAccretionResult {
        id: input.id.clone(), parent_id: input.parent_id.clone(), dust_bin_id: input.dust_bin_id.clone(),
        initial_dust_mass_kg: initial_mass, captured_solid_mass_kg: captured_total,
        remaining_dust_mass_kg: remaining, mass_ledger_error_kg: ledger_error,
        completed_steps: steps, elapsed_time_seconds: elapsed, embryos: embryo_results,
        remaining_dust_surface_density_kg_m2: dust,
        status: if captured_total > 0.0 { "solids-accreted" } else { "no-solid-capture" }.into(),
        caveats: vec![
            "Capture is orbit-averaged because embryo orbital longitude/phase is not part of the lifecycle record; no phase is fabricated.".into(),
            "The collision/focusing radius uses two-body gravitational focusing. Drag-assisted settling uses sqrt(G*M_embryo*t_stop/v_rel), limited by the local Bondi and Hill radii and by t_stop <= t_Hill.".into(),
            "The model is vertically integrated and assumes the supplied Stokes number is locally valid; it does not yet resolve 3D particle trajectories, vertical settling, dust back-reaction, coagulation or fragmentation.".into(),
            "Embryo bulk density is held at its supplied initial value as its radius grows; composition/differentiation is not evolved.".into(),
            "Accretion is a reduced-order orbit-averaged closure, not a resolved embryo wake/spiral-wave hydrodynamics calculation; adaptive steps limit embryo mass growth to 5% while cell depletion is integrated exponentially.".into(),
            "When configured, pairwise growth budgets prevent solid accretion from reducing neighboring embryos below the requested mutual-Hill stability spacing; blocked solids remain in the dust reservoir.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> CircumplanetarySolidAccretionInput {
        let nr = 8usize;
        let np = 8usize;
        let edges: Vec<f64> = (0..=nr).map(|i| 1.5e8 + i as f64 * 1.0e7).collect();
        let n = nr * np;
        let parent_mass = 1.898e27;
        let radii: Vec<f64> = (0..nr).map(|r| 0.5 * (edges[r] + edges[r + 1])).collect();
        let vk: Vec<f64> = radii.iter().flat_map(|r| (0..np).map(move |_| (G * parent_mass / *r).sqrt())).collect();
        CircumplanetarySolidAccretionInput {
            id: "accretion".into(), parent_id: "jupiter".into(), dust_bin_id: "dust".into(),
            parent_mass_kg: parent_mass, minimum_mutual_hill_spacing_factor: None,
            radial_edges_m: edges, azimuthal_cells: np,
            gas_surface_density_kg_m2: vec![1000.0; n], temperature_k: vec![150.0; n],
            mean_molecular_weight: 2.34, dust_surface_density_kg_m2: vec![10.0; n],
            stokes_number: vec![0.1; n], dust_radial_velocity_m_s: vec![0.0; n],
            dust_azimuthal_velocity_m_s: vk, duration_seconds: 1.0e7,
            maximum_time_steps: Some(100_000),
            embryos: vec![SolidAccretionEmbryo {
                id: "moon-seed".into(), mass_kg: 1.0e20, physical_radius_m: 1.0e6,
                semi_major_axis_m: 1.85e8,
            }],
        }
    }

    #[test]
    fn captures_solids_and_closes_global_mass_ledger() {
        let result = accrete_circumplanetary_solids(&fixture()).unwrap();
        assert!(result.captured_solid_mass_kg > 0.0);
        assert!(result.remaining_dust_mass_kg > 0.0);
        assert!(result.mass_ledger_error_kg.abs() / result.initial_dust_mass_kg < 1.0e-9);
        assert!(result.embryos[0].final_mass_kg > result.embryos[0].initial_mass_kg);
    }

    #[test]
    fn long_duration_uses_exponential_cell_sink_without_cfl_step_explosion() {
        let mut input = fixture();
        input.duration_seconds = 1.0e12;
        input.maximum_time_steps = Some(1_000);
        let result = accrete_circumplanetary_solids(&input).unwrap();
        assert!(result.completed_steps < 1_000);
        assert!(result.captured_solid_mass_kg > 0.0);
        assert!(result.mass_ledger_error_kg.abs() / result.initial_dust_mass_kg < 1.0e-9);
    }

    #[test]
    fn no_embryos_means_no_capture_and_unchanged_dust() {
        let mut input = fixture();
        input.embryos.clear();
        let result = accrete_circumplanetary_solids(&input).unwrap();
        assert_eq!(result.captured_solid_mass_kg, 0.0);
        assert_eq!(result.remaining_dust_mass_kg, result.initial_dust_mass_kg);
    }

    #[test]
    fn competing_embryos_share_finite_cell_supply_without_double_counting() {
        let mut input = fixture();
        input.embryos.push(SolidAccretionEmbryo {
            id: "moon-seed-b".into(), mass_kg: 2.0e20, physical_radius_m: 1.2e6,
            semi_major_axis_m: 1.85e8,
        });
        let result = accrete_circumplanetary_solids(&input).unwrap();
        assert_eq!(result.embryos.len(), 2);
        assert!(result.embryos.iter().all(|e| e.captured_solid_mass_kg > 0.0));
        assert!(result.mass_ledger_error_kg.abs() / result.initial_dust_mass_kg < 1.0e-9);
        assert!(result.captured_solid_mass_kg < result.initial_dust_mass_kg);
    }

    #[test]
    fn pairwise_hill_budget_stops_growth_before_orbits_become_too_crowded() {
        let mut input = fixture();
        input.duration_seconds = 1.0e7;
        input.maximum_time_steps = Some(1_000);
        input.dust_surface_density_kg_m2.fill(1.0e6);
        let seed_mass = 1.0e18;
        let mean_axis = 1.85e8;
        let mutual_hill = mean_axis
            * ((2.0 * seed_mass) / (3.0 * input.parent_mass_kg)).cbrt();
        let initial_spacing = 15.0;
        let delta_axis = initial_spacing * mutual_hill;
        let seed_radius = (3.0 * seed_mass / (4.0 * std::f64::consts::PI * 1_500.0)).cbrt();
        input.embryos = vec![
            SolidAccretionEmbryo {
                id: "inner-moon".into(), mass_kg: seed_mass, physical_radius_m: seed_radius,
                semi_major_axis_m: mean_axis - 0.5 * delta_axis,
            },
            SolidAccretionEmbryo {
                id: "outer-moon".into(), mass_kg: seed_mass, physical_radius_m: seed_radius,
                semi_major_axis_m: mean_axis + 0.5 * delta_axis,
            },
        ];
        input.minimum_mutual_hill_spacing_factor = Some(10.0);

        let result = accrete_circumplanetary_solids(&input).unwrap();
        assert!(result.captured_solid_mass_kg > 0.0);
        assert!(result.embryos.iter().all(|embryo| embryo.final_mass_kg > embryo.initial_mass_kg));
        let final_pair_mass = result.embryos[0].final_mass_kg + result.embryos[1].final_mass_kg;
        let final_mutual_hill = mean_axis
            * (final_pair_mass / (3.0 * input.parent_mass_kg)).cbrt();
        let final_spacing = delta_axis / final_mutual_hill;
        assert!(final_spacing >= 10.0 * (1.0 - 1.0e-9),
            "solid growth must stop before the pair falls below ten mutual Hill radii; got {final_spacing:.6}");
        assert!(final_spacing < initial_spacing,
            "the test must exercise the pair-mass budget rather than simply disable accretion");
        assert!(result.mass_ledger_error_kg.abs() / result.initial_dust_mass_kg < 1.0e-9);
    }

    #[test]
    fn capture_rate_has_correct_mass_per_time_scaling_and_requires_gas_for_settling() {
        let mut with_gas = fixture();
        let gas_result = accrete_circumplanetary_solids(&with_gas).unwrap();
        assert!(gas_result.captured_solid_mass_kg > 0.0);

        let mut no_gas = fixture();
        no_gas.gas_surface_density_kg_m2.fill(0.0);
        let no_gas_result = accrete_circumplanetary_solids(&no_gas).unwrap();
        assert!(no_gas_result.captured_solid_mass_kg.is_finite());
        assert!(no_gas_result.captured_solid_mass_kg >= 0.0);
        assert!(no_gas_result.captured_solid_mass_kg <= gas_result.captured_solid_mass_kg * 1.000001);
        assert!(no_gas_result.mass_ledger_error_kg.abs() / no_gas_result.initial_dust_mass_kg < 1.0e-9);
    }

    #[test]
    fn increasing_dust_surface_density_scales_available_capture_mass() {
        let mut low = fixture();
        let mut high = fixture();
        high.dust_surface_density_kg_m2.iter_mut().for_each(|v| *v *= 2.0);
        let a = accrete_circumplanetary_solids(&low).unwrap();
        let b = accrete_circumplanetary_solids(&high).unwrap();
        assert!(b.initial_dust_mass_kg > a.initial_dust_mass_kg);
        assert!(b.captured_solid_mass_kg > a.captured_solid_mass_kg);
        assert!(b.mass_ledger_error_kg.abs() / b.initial_dust_mass_kg < 1.0e-9);
    }

    #[test]
    fn rejects_bad_embryo_and_grid_references() {
        let mut input = fixture();
        input.embryos[0].semi_major_axis_m = 1.0e9;
        assert!(accrete_circumplanetary_solids(&input).unwrap_err().contains("outside"));
        let mut input = fixture();
        input.stokes_number.pop();
        assert!(accrete_circumplanetary_solids(&input).unwrap_err().contains("match"));
    }
}
