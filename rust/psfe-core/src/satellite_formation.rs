//! Circumplanetary solid-disk reservoirs and deterministic satellite formation.
//! Ports the current TypeScript PSFE Stage 8A mass ledgers and oligarchic proxy.
use serde::{Deserialize, Serialize};

const G: f64 = 6.67430e-11;
// Suppress false local maxima caused only by cross-runtime floating-point noise.
const LOCAL_MASS_PEAK_RELATIVE_TOLERANCE: f64 = 1.0e-12;

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 { return Err(format!("{name} must be finite and positive.")); }
    Ok(())
}
fn non_negative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 { return Err(format!("{name} must be finite and non-negative.")); }
    Ok(())
}
fn fraction(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) { return Err(format!("{name} must be within [0,1].")); }
    Ok(())
}
fn annular_mass(sigma: f64, inner: f64, outer: f64) -> f64 {
    if outer <= inner { 0.0 } else { std::f64::consts::PI * sigma * (outer * outer - inner * inner) }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryAccretionInput {
    pub id: String,
    pub initial_disk_mass_kg: f64,
    pub incoming_circumstellar_mass_kg: f64,
    pub capture_fraction: f64,
    pub disk_retention_fraction: f64,
    pub direct_planet_accretion_fraction: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryAccretionResult {
    pub id: String,
    pub initial_disk_mass_kg: f64,
    pub incoming_mass_kg: f64,
    pub captured_mass_kg: f64,
    pub added_to_disk_mass_kg: f64,
    pub directly_accreted_by_planet_mass_kg: f64,
    pub escaped_mass_kg: f64,
    pub final_disk_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub caveats: Vec<String>,
}
pub fn accrete_circumplanetary_disk(i: &CircumplanetaryAccretionInput) -> Result<CircumplanetaryAccretionResult, String> {
    if i.id.trim().is_empty() { return Err("id must not be empty.".into()); }
    non_negative(i.initial_disk_mass_kg, "initialDiskMassKg")?;
    non_negative(i.incoming_circumstellar_mass_kg, "incomingCircumstellarMassKg")?;
    fraction(i.capture_fraction, "captureFraction")?;
    fraction(i.disk_retention_fraction, "diskRetentionFraction")?;
    fraction(i.direct_planet_accretion_fraction, "directPlanetAccretionFraction")?;
    let captured = i.incoming_circumstellar_mass_kg * i.capture_fraction;
    let retained = captured * i.disk_retention_fraction;
    let direct = captured * (1.0 - i.disk_retention_fraction) * i.direct_planet_accretion_fraction;
    let escaped = i.incoming_circumstellar_mass_kg - captured
        + captured * (1.0 - i.disk_retention_fraction) * (1.0 - i.direct_planet_accretion_fraction);
    let final_mass = i.initial_disk_mass_kg + retained;
    let error = i.initial_disk_mass_kg + i.incoming_circumstellar_mass_kg - (final_mass + direct + escaped);
    Ok(CircumplanetaryAccretionResult {
        id: i.id.clone(), initial_disk_mass_kg: i.initial_disk_mass_kg,
        incoming_mass_kg: i.incoming_circumstellar_mass_kg, captured_mass_kg: captured,
        added_to_disk_mass_kg: retained, directly_accreted_by_planet_mass_kg: direct,
        escaped_mass_kg: escaped, final_disk_mass_kg: final_mass, mass_conservation_error_kg: error,
        caveats: vec![
            "Capture and retention fractions are explicit closure parameters, not inferred from a hydrodynamic flow solution.".into(),
            "This module accounts mass only; angular momentum, thermal energy, magnetic stresses and gas-dust separation require coupled disk physics.".into(),
            "A zero capture fraction correctly leaves the circumplanetary disk unchanged.".into(),
        ],
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryDiskEvolutionInput {
    pub id: String,
    pub initial_disk_mass_kg: f64,
    pub duration_seconds: f64,
    pub planet_accretion_rate_kg_per_second: f64,
    pub photoevaporation_rate_kg_per_second: f64,
    pub tidal_stripping_rate_kg_per_second: f64,
    pub transfer_to_other_disk_rate_kg_per_second: f64,
    pub return_to_circumstellar_disk_fraction: f64,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryDiskEvolutionResult {
    pub id: String,
    pub initial_mass_kg: f64,
    pub duration_seconds: f64,
    pub requested_planet_accretion_kg: f64,
    pub requested_photoevaporation_kg: f64,
    pub requested_tidal_stripping_kg: f64,
    pub requested_transfer_kg: f64,
    pub actual_planet_accretion_kg: f64,
    pub actual_photoevaporation_kg: f64,
    pub actual_tidal_stripping_kg: f64,
    pub actual_transfer_kg: f64,
    pub returned_to_circumstellar_disk_kg: f64,
    pub lost_from_system_kg: f64,
    pub final_disk_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub state: String,
    pub caveats: Vec<String>,
}
pub fn evolve_circumplanetary_disk(i: &CircumplanetaryDiskEvolutionInput) -> Result<CircumplanetaryDiskEvolutionResult, String> {
    if i.id.trim().is_empty() { return Err("id must not be empty.".into()); }
    for (v, n) in [
        (i.initial_disk_mass_kg, "initialDiskMassKg"), (i.duration_seconds, "durationSeconds"),
        (i.planet_accretion_rate_kg_per_second, "planetAccretionRateKgPerSecond"),
        (i.photoevaporation_rate_kg_per_second, "photoevaporationRateKgPerSecond"),
        (i.tidal_stripping_rate_kg_per_second, "tidalStrippingRateKgPerSecond"),
        (i.transfer_to_other_disk_rate_kg_per_second, "transferToOtherDiskRateKgPerSecond"),
    ] { non_negative(v, n)?; }
    fraction(i.return_to_circumstellar_disk_fraction, "returnToCircumstellarDiskFraction")?;
    let requested = [
        i.planet_accretion_rate_kg_per_second * i.duration_seconds,
        i.photoevaporation_rate_kg_per_second * i.duration_seconds,
        i.tidal_stripping_rate_kg_per_second * i.duration_seconds,
        i.transfer_to_other_disk_rate_kg_per_second * i.duration_seconds,
    ];
    if requested.iter().any(|v| !v.is_finite()) { return Err("Requested disk removal must remain finite.".into()); }
    let total: f64 = requested.iter().sum();
    let scale = if total > i.initial_disk_mass_kg && total > 0.0 { i.initial_disk_mass_kg / total } else { 1.0 };
    let planet = requested[0] * scale;
    let photo = requested[1] * scale;
    let tidal = requested[2] * scale;
    let transfer = requested[3] * scale;
    let returned = tidal * i.return_to_circumstellar_disk_fraction;
    let lost = photo + (tidal - returned);
    let final_mass = (i.initial_disk_mass_kg - planet - photo - tidal - transfer).max(0.0);
    let error = i.initial_disk_mass_kg - (final_mass + planet + transfer + lost + returned);
    Ok(CircumplanetaryDiskEvolutionResult {
        id: i.id.clone(), initial_mass_kg: i.initial_disk_mass_kg, duration_seconds: i.duration_seconds,
        requested_planet_accretion_kg: requested[0], requested_photoevaporation_kg: requested[1],
        requested_tidal_stripping_kg: requested[2], requested_transfer_kg: requested[3],
        actual_planet_accretion_kg: planet, actual_photoevaporation_kg: photo,
        actual_tidal_stripping_kg: tidal, actual_transfer_kg: transfer,
        returned_to_circumstellar_disk_kg: returned, lost_from_system_kg: lost,
        final_disk_mass_kg: final_mass, mass_conservation_error_kg: error,
        state: if final_mass > 0.0 { "surviving" } else { "depleted" }.into(),
        caveats: vec![
            "This is a conservative, rate-integrated reservoir model; it does not solve 2D/3D gas hydrodynamics or tidal spiral waves.".into(),
            "Rates are supplied by upstream environment/encounter models and proportionally limited when the requested removal exceeds available disk mass.".into(),
            "Transferred mass is routed to the receiving disk by the caller; this result records the donor-side ledger only.".into(),
            "A disk may survive, be depleted, or transfer all available material. No minimum disk mass or moon count is imposed.".into(),
        ],
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteDiskInput {
    pub id: String,
    pub parent_mass_kg: f64,
    pub parent_radius_m: f64,
    pub parent_semi_major_axis_m: f64,
    pub stellar_mass_kg: f64,
    pub satellite_bulk_density_kg_m3: f64,
    pub radial_edges_m: Vec<f64>,
    pub solid_surface_density_kg_m2: Vec<f64>,
    pub disk_lifetime_seconds: f64,
    pub evolution_duration_seconds: f64,
    pub satellite_accretion_efficiency: Option<f64>,
    pub minimum_satellite_mass_kg: Option<f64>,
    pub mutual_hill_spacing_factor: Option<f64>,
    pub migration_timescale_seconds: Option<f64>,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct FormedSatellite {
    pub id: String,
    pub mass_kg: f64,
    pub physical_radius_m: f64,
    pub semi_major_axis_m: f64,
    pub orbital_period_seconds: f64,
    pub eccentricity: f64,
    pub inclination_rad: f64,
    pub source_annulus_index: usize,
    pub origin: String,
}
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SatelliteFormationSnapshot {
    pub id: String,
    pub parent_mass_kg: f64,
    pub parent_radius_m: f64,
    pub parent_bulk_density_kg_m3: f64,
    pub hill_radius_m: f64,
    pub stable_outer_radius_m: f64,
    pub fluid_roche_limit_m: f64,
    pub active_disk_lifetime_seconds: f64,
    pub initial_disk_solid_mass_kg: f64,
    pub stable_region_solid_mass_kg: f64,
    pub ring_reservoir_mass_kg: f64,
    pub formed_satellite_mass_kg: f64,
    pub remaining_disk_solid_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub radial_cell_count: usize,
    pub local_peak_count: usize,
    pub annular_solid_mass_kg: Vec<f64>,
    pub local_peak_annulus_indices: Vec<usize>,
    pub candidate_annulus_indices: Vec<usize>,
    pub candidate_annulus_count: usize,
    pub rejected_by_minimum_mass_count: usize,
    pub rejected_by_minimum_mass_kg: f64,
    pub mass_inside_roche_limit_kg: f64,
    pub annuli_excluded_by_roche_count: usize,
    pub mass_outside_hill_stability_kg: f64,
    pub annuli_excluded_by_hill_count: usize,
    pub rejected_by_hill_spacing_count: usize,
    pub rejected_by_hill_spacing_mass_kg: f64,
    pub migrated_into_ring_count: usize,
    pub satellites: Vec<FormedSatellite>,
    pub caveats: Vec<String>,
}
#[derive(Clone)]
struct Candidate {
    index: usize,
    mass_kg: f64,
    semi_major_axis_m: f64,
    feeding_zone_inner_m: f64,
    feeding_zone_outer_m: f64,
}

pub fn form_satellites_from_circumplanetary_disk(i: &SatelliteDiskInput) -> Result<SatelliteFormationSnapshot, String> {
    if i.id.trim().is_empty() { return Err("id must not be empty.".into()); }
    for (v, n) in [
        (i.parent_mass_kg, "parentMassKg"), (i.parent_radius_m, "parentRadiusM"),
        (i.parent_semi_major_axis_m, "parentSemiMajorAxisM"), (i.stellar_mass_kg, "stellarMassKg"),
        (i.satellite_bulk_density_kg_m3, "satelliteBulkDensityKgM3"),
        (i.disk_lifetime_seconds, "diskLifetimeSeconds"), (i.evolution_duration_seconds, "evolutionDurationSeconds"),
    ] { positive(v, n)?; }
    if i.disk_lifetime_seconds > i.evolution_duration_seconds {
        return Err("diskLifetimeSeconds must not exceed evolutionDurationSeconds.".into());
    }
    if i.radial_edges_m.len() < 2 || i.solid_surface_density_kg_m2.len() != i.radial_edges_m.len() - 1 {
        return Err("radialEdgesM must contain one more value than solidSurfaceDensityKgM2.".into());
    }
    for (index, radius) in i.radial_edges_m.iter().enumerate() {
        positive(*radius, &format!("radialEdgesM[{index}]"))?;
        if *radius < i.parent_radius_m { return Err("Circumplanetary disk edges cannot lie inside the parent radius.".into()); }
        if index > 0 && *radius <= i.radial_edges_m[index - 1] { return Err("radialEdgesM must be strictly increasing.".into()); }
    }
    for (index, density) in i.solid_surface_density_kg_m2.iter().enumerate() {
        non_negative(*density, &format!("solidSurfaceDensityKgM2[{index}]"))?;
    }
    let efficiency = i.satellite_accretion_efficiency.unwrap_or(0.35);
    let minimum_mass = i.minimum_satellite_mass_kg;
    let spacing = i.mutual_hill_spacing_factor.unwrap_or(10.0);
    fraction(efficiency, "satelliteAccretionEfficiency")?;
    if let Some(limit) = minimum_mass { positive(limit, "minimumSatelliteMassKg")?; }
    positive(spacing, "mutualHillSpacingFactor")?;
    if let Some(t) = i.migration_timescale_seconds { positive(t, "migrationTimescaleSeconds")?; }

    let parent_volume = (4.0 / 3.0) * std::f64::consts::PI * i.parent_radius_m.powi(3);
    let parent_density = i.parent_mass_kg / parent_volume;
    let hill = i.parent_semi_major_axis_m * (i.parent_mass_kg / (3.0 * i.stellar_mass_kg)).cbrt();
    let stable_outer = 0.4 * hill;
    let roche = 2.44 * i.parent_radius_m * (parent_density / i.satellite_bulk_density_kg_m3).cbrt();
    let active_lifetime = i.disk_lifetime_seconds.min(i.evolution_duration_seconds);

    let mut initial_mass = 0.0;
    let mut stable_mass = 0.0;
    let mut ring_mass = 0.0;
    let mut mass_inside_roche_limit = 0.0;
    let mut annuli_excluded_by_roche_count = 0usize;
    let mut mass_outside_hill_stability = 0.0;
    let mut annuli_excluded_by_hill_count = 0usize;
    let mut stable_cells = vec![0.0; i.solid_surface_density_kg_m2.len()];
    for index in 0..i.solid_surface_density_kg_m2.len() {
        let inner = i.radial_edges_m[index];
        let outer = i.radial_edges_m[index + 1];
        let sigma = i.solid_surface_density_kg_m2[index];
        initial_mass += annular_mass(sigma, inner, outer);
        let roche_excluded = annular_mass(sigma, inner, outer.min(roche));
        ring_mass += roche_excluded;
        mass_inside_roche_limit += roche_excluded;
        if roche_excluded > 0.0 { annuli_excluded_by_roche_count += 1; }
        let hill_excluded = annular_mass(sigma, inner.max(stable_outer), outer);
        mass_outside_hill_stability += hill_excluded;
        if hill_excluded > 0.0 { annuli_excluded_by_hill_count += 1; }
        let cell_stable = annular_mass(sigma, inner.max(roche), outer.min(stable_outer));
        stable_cells[index] = cell_stable;
        stable_mass += cell_stable;
    }

    let mut candidate_indices = Vec::new();
    let mut local_peak_indices = Vec::new();
    let mut rejected_by_minimum_mass_count = 0usize;
    let mut rejected_by_minimum_mass_kg = 0.0;
    let stable_inner = i.radial_edges_m[0].max(roche);
    let stable_outer_limit = stable_outer.min(*i.radial_edges_m.last().unwrap());

    // Local maxima remain diagnostics. Each annulus seeds a trial embryo, but
    // its mass is drawn from a self-consistent, mutual-Hill feeding zone rather
    // than being treated as an independent moon-sized reservoir.
    let mut ranked: Vec<Candidate> = Vec::new();
    for index in 0..stable_cells.len() {
        let cell_mass = stable_cells[index];
        let previous = if index > 0 { stable_cells[index - 1] } else { -1.0 };
        let next = stable_cells.get(index + 1).copied().unwrap_or(-1.0);
        let tolerance = cell_mass.abs().max(previous.abs()).max(next.abs()).max(1.0)
            * LOCAL_MASS_PEAK_RELATIVE_TOLERANCE;
        if cell_mass + tolerance >= previous && cell_mass > next + tolerance {
            local_peak_indices.push(index);
        }
        if cell_mass <= 0.0 {
            continue;
        }

        let cell_inner = i.radial_edges_m[index].max(stable_inner);
        let cell_outer = i.radial_edges_m[index + 1].min(stable_outer_limit);
        if cell_outer <= cell_inner {
            continue;
        }
        let centre = ((cell_inner * cell_inner + cell_outer * cell_outer) / 2.0).sqrt();
        let mut embryo_mass = cell_mass * efficiency;
        let mut zone_inner = cell_inner;
        let mut zone_outer = cell_outer;

        for _ in 0..24 {
            if embryo_mass <= 0.0 || !embryo_mass.is_finite() {
                break;
            }
            let mutual_hill = centre
                * ((2.0 * embryo_mass) / (3.0 * i.parent_mass_kg)).cbrt();
            let half_width = 0.5 * spacing * mutual_hill;
            zone_inner = (centre - half_width).max(stable_inner);
            zone_outer = (centre + half_width).min(stable_outer_limit);
            let mut feeding_mass = 0.0;
            for cell in 0..stable_cells.len() {
                let inner = i.radial_edges_m[cell].max(zone_inner).max(roche);
                let outer = i.radial_edges_m[cell + 1].min(zone_outer).min(stable_outer);
                if outer > inner {
                    feeding_mass += annular_mass(
                        i.solid_surface_density_kg_m2[cell], inner, outer,
                    );
                }
            }
            let updated_mass = feeding_mass * efficiency;
            if updated_mass <= 0.0 || !updated_mass.is_finite() {
                embryo_mass = 0.0;
                break;
            }
            let relative_change = (updated_mass - embryo_mass).abs()
                / updated_mass.max(embryo_mass).max(1.0);
            embryo_mass = updated_mass;
            if relative_change < 1.0e-7 {
                break;
            }
        }

        if embryo_mass <= 0.0 {
            continue;
        }
        let mutual_hill = centre
            * ((2.0 * embryo_mass) / (3.0 * i.parent_mass_kg)).cbrt();
        let half_width = 0.5 * spacing * mutual_hill;
        zone_inner = (centre - half_width).max(stable_inner);
        zone_outer = (centre + half_width).min(stable_outer_limit);
        if zone_outer <= zone_inner {
            continue;
        }
        let mut feeding_mass = 0.0;
        for cell in 0..stable_cells.len() {
            let inner = i.radial_edges_m[cell].max(zone_inner).max(roche);
            let outer = i.radial_edges_m[cell + 1].min(zone_outer).min(stable_outer);
            if outer > inner {
                feeding_mass += annular_mass(
                    i.solid_surface_density_kg_m2[cell], inner, outer,
                );
            }
        }
        embryo_mass = feeding_mass * efficiency;
        if minimum_mass.map(|limit| embryo_mass < limit).unwrap_or(false) {
            rejected_by_minimum_mass_count += 1;
            rejected_by_minimum_mass_kg += feeding_mass;
            continue;
        }
        candidate_indices.push(index);
        ranked.push(Candidate {
            index,
            mass_kg: embryo_mass,
            semi_major_axis_m: ((zone_inner * zone_inner + zone_outer * zone_outer) / 2.0).sqrt(),
            feeding_zone_inner_m: zone_inner,
            feeding_zone_outer_m: zone_outer,
        });
    }
    ranked.sort_by(|a, b| b.mass_kg.total_cmp(&a.mass_kg).then_with(|| a.index.cmp(&b.index)));

    let mut selected: Vec<Candidate> = Vec::new();
    let mut rejected = 0;
    let mut rejected_by_hill_spacing_mass_kg = 0.0;
    for candidate in ranked {
        let overlaps = selected.iter().any(|existing| {
            candidate.feeding_zone_inner_m < existing.feeding_zone_outer_m
                && candidate.feeding_zone_outer_m > existing.feeding_zone_inner_m
        });
        if overlaps {
            rejected += 1;
            rejected_by_hill_spacing_mass_kg += candidate.mass_kg;
        } else {
            selected.push(candidate);
        }
    }
    selected.sort_by(|a, b| a.semi_major_axis_m.total_cmp(&b.semi_major_axis_m).then_with(|| a.index.cmp(&b.index)));

    let mut satellites = Vec::new();
    let mut formed_mass = 0.0;
    let mut migrated_count = 0;
    for candidate in selected {
        let migrated_axis = match i.migration_timescale_seconds {
            Some(t) => candidate.semi_major_axis_m * (-active_lifetime / t).exp(),
            None => candidate.semi_major_axis_m,
        };
        if migrated_axis <= roche {
            ring_mass += candidate.mass_kg;
            migrated_count += 1;
            continue;
        }
        // Re-check every post-migration osculating pair. Feeding-zone intervals are
        // the primary competition rule, but a global orbital check prevents
        // non-adjacent massive bodies from hiding a mutual-Hill violation.
        let violates_pairwise_hill_spacing = satellites.iter().any(|previous: &FormedSatellite| {
            let mean_axis = 0.5 * (previous.semi_major_axis_m + migrated_axis);
            let mutual_hill = mean_axis
                * ((previous.mass_kg + candidate.mass_kg) / (3.0 * i.parent_mass_kg)).cbrt();
            migrated_axis - previous.semi_major_axis_m
                < spacing * mutual_hill * (1.0 - 1.0e-12)
        });
        if violates_pairwise_hill_spacing {
            rejected += 1;
            rejected_by_hill_spacing_mass_kg += candidate.mass_kg;
            continue;
        }
        let radius = (3.0 * candidate.mass_kg / (4.0 * std::f64::consts::PI * i.satellite_bulk_density_kg_m3)).cbrt();
        let period = 2.0 * std::f64::consts::PI * (migrated_axis.powi(3) / (G * i.parent_mass_kg)).sqrt();
        satellites.push(FormedSatellite {
            id: format!("{}-moon-{}", i.id, candidate.index + 1), mass_kg: candidate.mass_kg,
            physical_radius_m: radius, semi_major_axis_m: migrated_axis, orbital_period_seconds: period,
            eccentricity: 0.0, inclination_rad: 0.0, source_annulus_index: candidate.index,
            origin: "circumplanetary-disk".into(),
        });
        formed_mass += candidate.mass_kg;
    }
    let satellite_mass: f64 = satellites.iter().map(|moon| moon.mass_kg).sum();
    let remaining = initial_mass - ring_mass - satellite_mass;
    let error = initial_mass - ring_mass - satellite_mass - remaining;
    Ok(SatelliteFormationSnapshot {
        id: i.id.clone(), parent_mass_kg: i.parent_mass_kg, parent_radius_m: i.parent_radius_m,
        parent_bulk_density_kg_m3: parent_density, hill_radius_m: hill, stable_outer_radius_m: stable_outer,
        fluid_roche_limit_m: roche, active_disk_lifetime_seconds: active_lifetime,
        initial_disk_solid_mass_kg: initial_mass, stable_region_solid_mass_kg: stable_mass,
        ring_reservoir_mass_kg: ring_mass, formed_satellite_mass_kg: formed_mass,
        remaining_disk_solid_mass_kg: initial_mass - ring_mass - satellite_mass,
        mass_conservation_error_kg: error,
        radial_cell_count: i.solid_surface_density_kg_m2.len(),
        local_peak_count: local_peak_indices.len(),
        annular_solid_mass_kg: stable_cells.clone(),
        local_peak_annulus_indices: local_peak_indices,
        candidate_annulus_indices: candidate_indices.clone(),
        candidate_annulus_count: candidate_indices.len(),
        rejected_by_minimum_mass_count,
        rejected_by_minimum_mass_kg,
        mass_inside_roche_limit_kg: mass_inside_roche_limit,
        annuli_excluded_by_roche_count,
        mass_outside_hill_stability_kg: mass_outside_hill_stability,
        annuli_excluded_by_hill_count,
        rejected_by_hill_spacing_count: rejected,
        rejected_by_hill_spacing_mass_kg, migrated_into_ring_count: migrated_count, satellites,
        caveats: vec![
            "The circumplanetary disk is supplied as a one-dimensional solid surface-density profile; gas hydrodynamics, vertical structure and dust growth within the circumplanetary disk are not solved.".into(),
            "Annuli seed trial embryos, but each embryo accretes only from a self-consistent mutual-Hill feeding zone; overlapping feeding zones compete and cannot both survive. Candidate mass is not copied from a single grid cell, so radial mesh refinement does not directly create one moon per cell. This remains a deterministic oligarchic proxy, not a resolved moonlet collision cascade.".into(),
            "A final all-pairs mutual-Hill check is applied after migration; rejected embryos return to the residual disk ledger instead of being exported on unstable orbits.".into(),
            "The 0.4 Hill-radius stability boundary and fluid Roche limit are first-order circular-orbit criteria; parent eccentricity, inclination, oblateness and stellar perturbations are omitted.".into(),
            "Optional inward migration is an exponential parameterization and does not solve disk torques or resonant migration.".into(),
            "New satellites begin on circular, coplanar orbits. Their eccentricity, inclination, spin and mutual resonances are left to later formation stages.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sample() -> SatelliteDiskInput {
        let au = 1.495978707e11;
        SatelliteDiskInput {
            id: "jovian-system".into(), parent_mass_kg: 1.89813e27, parent_radius_m: 6.9911e7,
            parent_semi_major_axis_m: 5.2 * au, stellar_mass_kg: 1.98847e30, satellite_bulk_density_kg_m3: 3000.0,
            radial_edges_m: vec![1e8, 2e8, 4e8, 8e8, 1.6e9, 3.2e9],
            solid_surface_density_kg_m2: vec![1000.0, 5000.0, 1000.0, 10000.0, 1000.0],
            disk_lifetime_seconds: 1e6 * 365.25 * 24.0 * 3600.0,
            evolution_duration_seconds: 5e6 * 365.25 * 24.0 * 3600.0,
            satellite_accretion_efficiency: None, minimum_satellite_mass_kg: None,
            mutual_hill_spacing_factor: None, migration_timescale_seconds: None,
        }
    }
    #[test]
    fn satellite_formation_closes_mass_and_respects_roche_and_hill_limits() {
        let result = form_satellites_from_circumplanetary_disk(&sample()).unwrap();
        assert!(result.hill_radius_m > result.parent_radius_m);
        assert!((result.stable_outer_radius_m - 0.4 * result.hill_radius_m).abs() < result.hill_radius_m * 1e-12);
        assert!(result.fluid_roche_limit_m > result.parent_radius_m);
        for moon in &result.satellites {
            assert!(moon.semi_major_axis_m > result.fluid_roche_limit_m);
            assert!(moon.semi_major_axis_m <= result.stable_outer_radius_m);
            assert!(moon.physical_radius_m > 0.0 && moon.orbital_period_seconds > 0.0);
        }
        for pair in result.satellites.windows(2) {
            let first = &pair[0];
            let second = &pair[1];
            let mutual_hill = 0.5 * (first.semi_major_axis_m + second.semi_major_axis_m)
                * ((first.mass_kg + second.mass_kg) / (3.0 * sample().parent_mass_kg)).cbrt();
            assert!(second.semi_major_axis_m - first.semi_major_axis_m
                >= 10.0 * mutual_hill * (1.0 - 1.0e-12));
        }
        assert!(result.initial_disk_solid_mass_kg > 0.0);
        assert!((result.mass_conservation_error_kg / result.initial_disk_solid_mass_kg).abs() < 1e-12);
        assert!((result.ring_reservoir_mass_kg + result.formed_satellite_mass_kg + result.remaining_disk_solid_mass_kg
            - result.initial_disk_solid_mass_kg).abs() / result.initial_disk_solid_mass_kg < 1e-12);
    }
    #[test]
    fn satellite_formation_is_deterministic_without_a_moon_count_cap() {
        let mut input = sample();
        input.radial_edges_m = (0..25).map(|index| 1.5e8 * 1.075_f64.powi(index)).collect();
        input.solid_surface_density_kg_m2 = (0..24).map(|index| if index % 2 == 0 { 100.0 } else { 1000.0 }).collect();
        input.mutual_hill_spacing_factor = Some(2.0);
        let a = form_satellites_from_circumplanetary_disk(&input).unwrap();
        let b = form_satellites_from_circumplanetary_disk(&input).unwrap();
        assert_eq!(a.satellites.len(), b.satellites.len());
        assert_eq!(a.candidate_annulus_count, b.candidate_annulus_count);
        assert!(a.candidate_annulus_count > 4);
        assert!(a.satellites.len() > 4);
        for inner in 0..a.satellites.len() {
            for outer in inner + 1..a.satellites.len() {
                let first = &a.satellites[inner];
                let second = &a.satellites[outer];
                let mutual_hill = 0.5 * (first.semi_major_axis_m + second.semi_major_axis_m)
                    * ((first.mass_kg + second.mass_kg) / (3.0 * input.parent_mass_kg)).cbrt();
                assert!(second.semi_major_axis_m - first.semi_major_axis_m
                    > input.mutual_hill_spacing_factor.unwrap_or(10.0) * mutual_hill);
            }
        }
    }
    #[test]
    fn formation_resolves_more_than_127_moons_when_the_disk_supports_them() {
        let mut input = sample();
        let cells = 200usize;
        let inner = 2.0e8_f64;
        let outer = 3.2e9_f64;
        input.radial_edges_m = (0..=cells)
            .map(|index| inner * (outer / inner).powf(index as f64 / cells as f64))
            .collect();
        input.solid_surface_density_kg_m2 = vec![10.0; cells];
        input.minimum_satellite_mass_kg = None;
        input.mutual_hill_spacing_factor = Some(2.0);

        let result = form_satellites_from_circumplanetary_disk(&input).unwrap();
        assert!(result.candidate_annulus_count > 127);
        assert!(result.satellites.len() > 127,
            "formation must not impose a hidden 127/128-moon ceiling when the disk supports more bodies");
        assert!((result.mass_conservation_error_kg
            / result.initial_disk_solid_mass_kg.max(1.0)).abs() < 1.0e-12);
        for pair in result.satellites.windows(2) {
            let first = &pair[0];
            let second = &pair[1];
            let mutual_hill = 0.5 * (first.semi_major_axis_m + second.semi_major_axis_m)
                * ((first.mass_kg + second.mass_kg) / (3.0 * input.parent_mass_kg)).cbrt();
            assert!(second.semi_major_axis_m - first.semi_major_axis_m
                > 2.0 * mutual_hill * (1.0 - 1.0e-12));
        }
    }

    #[test]
    fn post_migration_satellites_obey_pairwise_mutual_hill_spacing() {
        let mut input = sample();
        input.mutual_hill_spacing_factor = Some(20.0);
        input.migration_timescale_seconds = Some(1.0e8 * 365.25 * 24.0 * 3600.0);
        let result = form_satellites_from_circumplanetary_disk(&input).unwrap();
        assert!(!result.satellites.is_empty());
        for inner in 0..result.satellites.len() {
            for outer in inner + 1..result.satellites.len() {
                let first = &result.satellites[inner];
                let second = &result.satellites[outer];
                let mutual_hill = 0.5 * (first.semi_major_axis_m + second.semi_major_axis_m)
                    * ((first.mass_kg + second.mass_kg) / (3.0 * input.parent_mass_kg)).cbrt();
                let spacing = (second.semi_major_axis_m - first.semi_major_axis_m) / mutual_hill;
                assert!(spacing >= 20.0 * (1.0 - 1.0e-12),
                    "post-migration pair {} / {} is only {:.3} mutual Hill radii apart",
                    first.id, second.id, spacing);
            }
        }
        assert!(result.rejected_by_hill_spacing_count > 0 || result.satellites.len() > 1);
        assert!((result.mass_conservation_error_kg / result.initial_disk_solid_mass_kg).abs() < 1.0e-12);
    }

    #[test]
    fn no_default_minimum_mass_discards_resolved_satellite_candidates() {
        let mut input = sample();
        input.solid_surface_density_kg_m2 = vec![1.0e-5, 1.0e-4, 1.0e-5, 1.0e-4, 1.0e-5];
        input.minimum_satellite_mass_kg = None;
        let unrestricted = form_satellites_from_circumplanetary_disk(&input).unwrap();
        assert!(unrestricted.candidate_annulus_count > 0);
        assert!(!unrestricted.satellites.is_empty());

        input.minimum_satellite_mass_kg = Some(1.0e16);
        let explicitly_limited = form_satellites_from_circumplanetary_disk(&input).unwrap();
        assert_eq!(explicitly_limited.satellites.len(), 0);
        assert!(explicitly_limited.rejected_by_minimum_mass_count > 0);
        assert!(explicitly_limited.rejected_by_minimum_mass_count > 0);
        assert!(explicitly_limited.remaining_disk_solid_mass_kg > 0.0);
    }

    #[test]
    fn terrestrial_mass_planets_can_form_satellites_when_a_physical_disk_is_supplied() {
        // Satellite formation has no parent-mass exclusion band: a 0.75–1.0
        // Earth-mass planet may form moons when its resolved circumplanetary
        // disk contains enough material outside the Roche limit and inside
        // the stable Hill region. This does not force a moon when no disk exists.
        for earth_masses in [0.75_f64, 0.8, 1.0] {
            let mut input = sample();
            input.id = format!("terrestrial-{earth_masses:.2}-earth-mass");
            input.parent_mass_kg = earth_masses * 5.9722e24;
            input.parent_radius_m = 6.371e6 * earth_masses.cbrt();
            input.parent_semi_major_axis_m = 1.495978707e11;
            input.radial_edges_m = vec![1.0e8, 1.5e8, 2.0e8, 2.5e8, 3.0e8, 3.5e8, 4.0e8, 4.5e8, 5.0e8];
            input.solid_surface_density_kg_m2 = vec![1.0e4; 8];
            input.minimum_satellite_mass_kg = None;
            input.mutual_hill_spacing_factor = Some(10.0);

            let result = form_satellites_from_circumplanetary_disk(&input).unwrap();
            assert!(
                !result.satellites.is_empty(),
                "a {earth_masses:.2} Earth-mass planet with an explicitly supplied, viable disk must not be excluded by parent mass"
            );
            assert!((result.mass_conservation_error_kg
                / result.initial_disk_solid_mass_kg.max(1.0)).abs() < 1.0e-12);
            for pair in result.satellites.windows(2) {
                let mean_axis = 0.5 * (pair[0].semi_major_axis_m + pair[1].semi_major_axis_m);
                let mutual_hill = mean_axis
                    * ((pair[0].mass_kg + pair[1].mass_kg) / (3.0 * input.parent_mass_kg)).cbrt();
                assert!(pair[1].semi_major_axis_m - pair[0].semi_major_axis_m
                    >= 10.0 * mutual_hill * (1.0 - 1.0e-12));
            }
        }
    }

    #[test]
    fn low_mass_terrestrial_planet_is_not_forced_to_form_ten_satellites() {
        let mut input = sample();
        input.id = "one-hundredth-earth-mass-planet".into();
        input.parent_mass_kg = 0.01 * 5.9722e24;
        input.parent_radius_m = 6.371e6 * 0.01_f64.cbrt();
        input.parent_semi_major_axis_m = 1.495978707e11;
        input.radial_edges_m = vec![5.0e6, 1.0e7, 2.0e7, 4.0e7, 8.0e7, 1.2e8];
        input.solid_surface_density_kg_m2 = vec![1.0; 5];
        input.minimum_satellite_mass_kg = None;
        input.mutual_hill_spacing_factor = Some(10.0);

        let result = form_satellites_from_circumplanetary_disk(&input).unwrap();
        assert!(result.satellites.len() < 10,
            "a 0.01 Earth-mass planet must not receive an artificial ten-moon minimum");
        assert!(result.candidate_annulus_count <= 5,
            "candidate formation must be supplied by the actual resolved disk annuli");
        assert!((result.mass_conservation_error_kg
            / result.initial_disk_solid_mass_kg.max(1.0)).abs() < 1.0e-12);
    }

    #[test]
    fn inward_migration_returns_moons_to_ring_reservoir() {
        let mut input = sample();
        input.migration_timescale_seconds = Some(1e4);
        let result = form_satellites_from_circumplanetary_disk(&input).unwrap();
        assert!(result.satellites.is_empty());
        assert!(result.migrated_into_ring_count > 0);
        assert!(result.ring_reservoir_mass_kg > 0.0);
        assert!(result.remaining_disk_solid_mass_kg >= 0.0);
    }
    #[test]
    fn circumplanetary_accretion_and_evolution_conserve_mass() {
        let accretion = accrete_circumplanetary_disk(&CircumplanetaryAccretionInput {
            id: "cpd".into(), initial_disk_mass_kg: 10.0, incoming_circumstellar_mass_kg: 20.0,
            capture_fraction: 0.5, disk_retention_fraction: 0.6, direct_planet_accretion_fraction: 0.25,
        }).unwrap();
        assert!((accretion.mass_conservation_error_kg).abs() < 1e-12);
        assert_eq!(accretion.final_disk_mass_kg, 16.0);
        let evolution = evolve_circumplanetary_disk(&CircumplanetaryDiskEvolutionInput {
            id: "cpd".into(), initial_disk_mass_kg: 100.0, duration_seconds: 10.0,
            planet_accretion_rate_kg_per_second: 4.0, photoevaporation_rate_kg_per_second: 3.0,
            tidal_stripping_rate_kg_per_second: 2.0, transfer_to_other_disk_rate_kg_per_second: 5.0,
            return_to_circumstellar_disk_fraction: 0.25,
        }).unwrap();
        assert!((evolution.mass_conservation_error_kg).abs() < 1e-12);
        assert_eq!(evolution.final_disk_mass_kg, 0.0);
        assert_eq!(evolution.state, "depleted");
        assert_eq!(evolution.actual_transfer_kg, 100.0 * 5.0 / 14.0);
    }
    #[test]
    fn rejects_invalid_satellite_disk_inputs() {
        let mut input = sample();
        input.radial_edges_m[2] = input.radial_edges_m[1];
        assert!(form_satellites_from_circumplanetary_disk(&input).is_err());
        let mut input = sample();
        input.solid_surface_density_kg_m2[1] = -1.0;
        assert!(form_satellites_from_circumplanetary_disk(&input).is_err());
        let mut input = sample();
        input.disk_lifetime_seconds = input.evolution_duration_seconds * 2.0;
        assert!(form_satellites_from_circumplanetary_disk(&input).is_err());
    }
    #[test]
    fn a_planetary_disk_with_no_available_solids_forms_zero_satellites() {
        let mut input = sample();
        input.solid_surface_density_kg_m2 = vec![0.0; input.solid_surface_density_kg_m2.len()];
        input.minimum_satellite_mass_kg = None;

        let result = form_satellites_from_circumplanetary_disk(&input).unwrap();
        assert_eq!(result.satellites.len(), 0);
        assert_eq!(result.candidate_annulus_count, 0);
        assert_eq!(result.formed_satellite_mass_kg, 0.0);
        assert_eq!(result.ring_reservoir_mass_kg, 0.0);
        assert_eq!(result.remaining_disk_solid_mass_kg, 0.0);
        assert_eq!(result.mass_conservation_error_kg, 0.0);
    }

    #[test]
    fn massive_giant_can_form_more_than_one_hundred_resolved_satellites_when_disk_supply_allows() {
        let mut input = sample();
        input.id = "seven-and-a-half-jupiter-giant".into();
        input.parent_mass_kg = 7.5 * 1.89813e27;
        input.parent_radius_m = 1.0e8;
        let cell_count = 256usize;
        let inner = 3.0e8_f64;
        let outer = 4.0e10_f64;
        input.radial_edges_m = (0..=cell_count)
            .map(|index| inner + (outer - inner) * index as f64 / cell_count as f64)
            .collect();
        input.solid_surface_density_kg_m2 = vec![1.0; cell_count];
        input.mutual_hill_spacing_factor = Some(20.0);
        input.minimum_satellite_mass_kg = Some((4.0 / 3.0) * std::f64::consts::PI * 3000.0 * 1.0e9);
        input.migration_timescale_seconds = None;

        let result = form_satellites_from_circumplanetary_disk(&input).unwrap();
        assert!(result.satellites.iter().all(|satellite| satellite.physical_radius_m >= 1_000.0));
        assert!(
            result.satellites.len() > 100,
            "a massive giant with a sufficiently supplied, resolved disk must not be count-limited; got {}",
            result.satellites.len()
        );
        assert!((result.mass_conservation_error_kg / result.initial_disk_solid_mass_kg).abs() < 1.0e-12);
        for inner in 0..result.satellites.len() {
            for outer in inner + 1..result.satellites.len() {
                let first = &result.satellites[inner];
                let second = &result.satellites[outer];
                let mean_axis = 0.5 * (first.semi_major_axis_m + second.semi_major_axis_m);
                let mutual_hill = mean_axis
                    * ((first.mass_kg + second.mass_kg) / (3.0 * input.parent_mass_kg)).cbrt();
                assert!(
                    second.semi_major_axis_m - first.semi_major_axis_m
                        >= 20.0 * mutual_hill * (1.0 - 1.0e-12)
                );
            }
        }
    }

    #[test]
    fn satellite_count_is_not_artificially_capped_by_a_fixed_limit() {
        let mut input = sample();
        let cell_count = 512usize;
        let inner = 2.0e8_f64;
        let outer = 1.0e10_f64;
        input.radial_edges_m = (0..=cell_count)
            .map(|index| inner + (outer - inner) * index as f64 / cell_count as f64)
            .collect();
        input.solid_surface_density_kg_m2 = vec![1.0; cell_count];
        input.mutual_hill_spacing_factor = Some(20.0);
        input.minimum_satellite_mass_kg = None;

        let result = form_satellites_from_circumplanetary_disk(&input).unwrap();
        assert!(
            result.satellites.len() > 22,
            "a sufficiently resolved, low-mass disk must be able to form more than 22 satellites; got {}",
            result.satellites.len()
        );
        for pair in result.satellites.windows(2) {
            let mean_axis = 0.5 * (pair[0].semi_major_axis_m + pair[1].semi_major_axis_m);
            let mutual_hill = mean_axis
                * ((pair[0].mass_kg + pair[1].mass_kg) / (3.0 * input.parent_mass_kg)).cbrt();
            let spacing = (pair[1].semi_major_axis_m - pair[0].semi_major_axis_m) / mutual_hill;
            assert!(spacing >= 20.0 - 1.0e-9, "pair spacing fell to {spacing}");
        }
    }

}
