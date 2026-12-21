//! Convert migrated Keplerian orbital elements into barycentric Cartesian N-body states.
//!
//! This is the hand-off boundary between secular disk migration and direct
//! gravitational integration. Orbital phases are explicit inputs; no random
//! phase is silently assigned by this module.
use serde::{Deserialize, Serialize};

const G: f64 = 6.67430e-11;
const MAX_PLANETS: usize = 127;
const KEPLER_TOLERANCE: f64 = 1.0e-13;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct OrbitalElementsInput {
    pub id: String,
    pub mass_kg: f64,
    pub semi_major_axis_m: f64,
    pub eccentricity: f64,
    pub inclination_rad: f64,
    pub longitude_ascending_node_rad: f64,
    pub argument_periapsis_rad: f64,
    pub mean_anomaly_rad: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct NBodyInitialState {
    pub bodies: Vec<crate::n_body::NBody>,
    pub total_mass_kg: f64,
    pub barycentric_position_m: [f64; 3],
    pub barycentric_velocity_m_per_second: [f64; 3],
}

fn finite_angle(value: f64, name: &str) -> Result<(), String> {
    if value.is_finite() { Ok(()) } else { Err(format!("{name} must be finite.")) }
}

fn solve_eccentric_anomaly(mean_anomaly: f64, eccentricity: f64) -> Result<f64, String> {
    let mean = mean_anomaly.rem_euclid(2.0 * std::f64::consts::PI);
    let mut eccentric = if eccentricity < 0.8 { mean } else { std::f64::consts::PI };
    for _ in 0..64 {
        let residual = eccentric - eccentricity * eccentric.sin() - mean;
        let derivative = 1.0 - eccentricity * eccentric.cos();
        let correction = residual / derivative;
        eccentric -= correction;
        if correction.abs() <= KEPLER_TOLERANCE {
            return Ok(eccentric);
        }
    }
    Err("Kepler equation did not converge for the supplied eccentricity and phase.".into())
}

fn rotate_perifocal(vector: [f64; 3], node: f64, inclination: f64, periapsis: f64) -> [f64; 3] {
    // Match TypeScript encounter-dynamics.ts: Astral-1's reference plane is XZ
    // and its north-pole axis is +Y (not the conventional +Z orbital normal).
    let (sin_w, cos_w) = periapsis.sin_cos();
    let (sin_i, cos_i) = inclination.sin_cos();
    let (sin_o, cos_o) = node.sin_cos();
    let x = (cos_o * cos_w - sin_o * sin_w * cos_i) * vector[0]
        + (-cos_o * sin_w - sin_o * cos_w * cos_i) * vector[1];
    let y = sin_w * sin_i * vector[0] + cos_w * sin_i * vector[1];
    let z = (sin_o * cos_w + cos_o * sin_w * cos_i) * vector[0]
        + (-sin_o * sin_w + cos_o * cos_w * cos_i) * vector[1];
    [x, y, z]
}

/// Build a ready-to-run N-body request from explicit Keplerian elements.
/// Orbital phases remain caller-supplied; this helper does not infer or randomize them.
pub fn build_n_body_input(
    star_id: &str,
    stellar_mass_kg: f64,
    planets: &[OrbitalElementsInput],
    time_step_seconds: f64,
    steps: u64,
) -> Result<crate::n_body::NBodyInput, String> {
    if !time_step_seconds.is_finite() || time_step_seconds <= 0.0 || steps == 0 {
        return Err("N-body timestep must be finite and positive and steps must be non-zero.".into());
    }
    let initial = build_barycentric_initial_state(star_id, stellar_mass_kg, planets)?;
    Ok(crate::n_body::NBodyInput {
        bodies: initial.bodies,
        time_step_seconds,
        steps,
    })
}

/// Build star + planet point masses in the system barycentric frame.
pub fn build_barycentric_initial_state(
    star_id: &str,
    stellar_mass_kg: f64,
    planets: &[OrbitalElementsInput],
) -> Result<NBodyInitialState, String> {
    if star_id.trim().is_empty() || !stellar_mass_kg.is_finite() || stellar_mass_kg <= 0.0 {
        return Err("Star ID must be non-empty and stellar mass finite and positive.".into());
    }
    if planets.is_empty() || planets.len() > MAX_PLANETS {
        return Err("Orbital-state conversion requires 1..=127 planets.".into());
    }
    let mut ids = std::collections::HashSet::new();
    ids.insert(star_id);
    let mut bodies = Vec::with_capacity(planets.len() + 1);
    bodies.push(crate::n_body::NBody {
        id: star_id.to_string(),
        mass_kg: stellar_mass_kg,
        position_m: [0.0; 3],
        velocity_m_per_second: [0.0; 3],
    });

    for planet in planets {
        if planet.id.trim().is_empty() || !ids.insert(planet.id.as_str()) {
            return Err("Star and planet IDs must be non-empty and unique.".into());
        }
        if !planet.mass_kg.is_finite() || planet.mass_kg <= 0.0
            || !planet.semi_major_axis_m.is_finite() || planet.semi_major_axis_m <= 0.0
            || !planet.eccentricity.is_finite() || !(0.0..1.0).contains(&planet.eccentricity)
            || !planet.inclination_rad.is_finite()
            || !(0.0..=std::f64::consts::PI).contains(&planet.inclination_rad) {
            return Err("Planet mass, semimajor axis, eccentricity or inclination is outside the supported domain.".into());
        }
        finite_angle(planet.longitude_ascending_node_rad, "Longitude of ascending node")?;
        finite_angle(planet.argument_periapsis_rad, "Argument of periapsis")?;
        finite_angle(planet.mean_anomaly_rad, "Mean anomaly")?;

        let mu = G * (stellar_mass_kg + planet.mass_kg);
        let a = planet.semi_major_axis_m;
        let e = planet.eccentricity;
        let anomaly = solve_eccentric_anomaly(planet.mean_anomaly_rad, e)?;
        let (sin_e, cos_e) = anomaly.sin_cos();
        let radius = a * (1.0 - e * cos_e);
        let position_perifocal = [a * (cos_e - e), a * (1.0 - e * e).sqrt() * sin_e, 0.0];
        let velocity_perifocal = [
            -(mu * a).sqrt() * sin_e / radius,
            (mu * a).sqrt() * (1.0 - e * e).sqrt() * cos_e / radius,
            0.0,
        ];
        bodies.push(crate::n_body::NBody {
            id: planet.id.clone(),
            mass_kg: planet.mass_kg,
            position_m: rotate_perifocal(
                position_perifocal,
                planet.longitude_ascending_node_rad,
                planet.inclination_rad,
                planet.argument_periapsis_rad,
            ),
            velocity_m_per_second: rotate_perifocal(
                velocity_perifocal,
                planet.longitude_ascending_node_rad,
                planet.inclination_rad,
                planet.argument_periapsis_rad,
            ),
        });
    }

    let total_mass_kg: f64 = bodies.iter().map(|body| body.mass_kg).sum();
    if !total_mass_kg.is_finite() || total_mass_kg <= 0.0 {
        return Err("Total system mass is non-finite or invalid.".into());
    }
    let mut barycentric_position_m = [0.0; 3];
    let mut barycentric_velocity_m_per_second = [0.0; 3];
    for body in &bodies {
        for axis in 0..3 {
            barycentric_position_m[axis] += body.mass_kg * body.position_m[axis] / total_mass_kg;
            barycentric_velocity_m_per_second[axis] += body.mass_kg * body.velocity_m_per_second[axis] / total_mass_kg;
        }
    }
    for body in &mut bodies {
        for axis in 0..3 {
            body.position_m[axis] -= barycentric_position_m[axis];
            body.velocity_m_per_second[axis] -= barycentric_velocity_m_per_second[axis];
        }
    }
    if bodies.iter().any(|body| body.position_m.iter().chain(body.velocity_m_per_second.iter()).any(|v| !v.is_finite())) {
        return Err("Orbital-element conversion produced a non-finite Cartesian state.".into());
    }
    Ok(NBodyInitialState {
        bodies,
        total_mass_kg,
        barycentric_position_m,
        barycentric_velocity_m_per_second,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn planet() -> OrbitalElementsInput {
        OrbitalElementsInput {
            id: "planet".into(),
            mass_kg: 5.972e24,
            semi_major_axis_m: 1.495978707e11,
            eccentricity: 0.0,
            inclination_rad: 0.0,
            longitude_ascending_node_rad: 0.0,
            argument_periapsis_rad: 0.0,
            mean_anomaly_rad: 0.0,
        }
    }

    #[test]
    fn circular_orbit_has_expected_radius_and_vis_viva_speed() {
        let star_mass = 1.98847e30;
        let result = build_barycentric_initial_state("star", star_mass, &[planet()]).unwrap();
        let star = &result.bodies[0];
        let world = &result.bodies[1];
        let relative_position = [
            world.position_m[0] - star.position_m[0],
            world.position_m[1] - star.position_m[1],
            world.position_m[2] - star.position_m[2],
        ];
        let relative_velocity = [
            world.velocity_m_per_second[0] - star.velocity_m_per_second[0],
            world.velocity_m_per_second[1] - star.velocity_m_per_second[1],
            world.velocity_m_per_second[2] - star.velocity_m_per_second[2],
        ];
        let radius = relative_position.iter().map(|v| v * v).sum::<f64>().sqrt();
        let speed = relative_velocity.iter().map(|v| v * v).sum::<f64>().sqrt();
        let expected_speed = (G * (star_mass + world.mass_kg) / planet().semi_major_axis_m).sqrt();
        assert!((radius / planet().semi_major_axis_m - 1.0).abs() < 1e-12);
        assert!((speed / expected_speed - 1.0).abs() < 1e-12);
    }

    #[test]
    fn multi_planet_state_is_barycentric_and_preserves_orbital_distances() {
        let mut outer = planet();
        outer.id = "outer".into();
        outer.mass_kg = 8.0e24;
        outer.semi_major_axis_m *= 2.0;
        outer.mean_anomaly_rad = 1.2;
        outer.eccentricity = 0.12;
        outer.inclination_rad = 0.08;
        outer.longitude_ascending_node_rad = 0.4;
        outer.argument_periapsis_rad = 0.7;
        let result = build_barycentric_initial_state("star", 1.98847e30, &[planet(), outer]).unwrap();
        for axis in 0..3 {
            let position_momentum: f64 = result.bodies.iter().map(|body| body.mass_kg * body.position_m[axis]).sum();
            let linear_momentum: f64 = result.bodies.iter().map(|body| body.mass_kg * body.velocity_m_per_second[axis]).sum();
            assert!(position_momentum.abs() / result.total_mass_kg < 1e-3);
            assert!(linear_momentum.abs() / result.total_mass_kg < 1e-10);
        }
        assert!(result.bodies.iter().all(|body|
            body.position_m.iter().chain(body.velocity_m_per_second.iter()).all(|v| v.is_finite())
        ));
    }

    #[test]
    fn eccentric_orbit_matches_periapsis_and_apoapsis_vis_viva_states() {
        let star_mass = 1.98847e30;
        let mut eccentric = planet();
        eccentric.eccentricity = 0.35;
        eccentric.inclination_rad = 0.0;
        eccentric.longitude_ascending_node_rad = 0.0;
        eccentric.argument_periapsis_rad = 0.0;

        for (mean_anomaly, expected_radius) in [
            (0.0, eccentric.semi_major_axis_m * (1.0 - eccentric.eccentricity)),
            (std::f64::consts::PI, eccentric.semi_major_axis_m * (1.0 + eccentric.eccentricity)),
        ] {
            eccentric.mean_anomaly_rad = mean_anomaly;
            let result = build_barycentric_initial_state("star", star_mass, &[eccentric.clone()]).unwrap();
            let star = &result.bodies[0];
            let world = &result.bodies[1];
            let relative_position = [
                world.position_m[0] - star.position_m[0],
                world.position_m[1] - star.position_m[1],
                world.position_m[2] - star.position_m[2],
            ];
            let relative_velocity = [
                world.velocity_m_per_second[0] - star.velocity_m_per_second[0],
                world.velocity_m_per_second[1] - star.velocity_m_per_second[1],
                world.velocity_m_per_second[2] - star.velocity_m_per_second[2],
            ];
            let radius = relative_position.iter().map(|v| v * v).sum::<f64>().sqrt();
            let speed = relative_velocity.iter().map(|v| v * v).sum::<f64>().sqrt();
            let mu = G * (star_mass + eccentric.mass_kg);
            let expected_speed = (mu * (2.0 / expected_radius - 1.0 / eccentric.semi_major_axis_m)).sqrt();
            assert!((radius / expected_radius - 1.0).abs() < 1e-12);
            assert!((speed / expected_speed - 1.0).abs() < 1e-12);
        }
    }

    #[test]
    fn ready_n_body_request_preserves_explicit_integration_settings() {
        let input = build_n_body_input("star", 1.98847e30, &[planet()], 3600.0, 42).unwrap();
        assert_eq!(input.time_step_seconds, 3600.0);
        assert_eq!(input.steps, 42);
        assert_eq!(input.bodies.len(), 2);
        assert!(build_n_body_input("star", 1.98847e30, &[planet()], 0.0, 42).is_err());
        assert!(build_n_body_input("star", 1.98847e30, &[planet()], 3600.0, 0).is_err());
    }

    #[test]
    fn orbital_plane_matches_astral_xz_reference() {
        let mut world = planet();
        world.inclination_rad = 0.0;
        world.longitude_ascending_node_rad = 0.0;
        world.argument_periapsis_rad = 0.0;
        world.mean_anomaly_rad = 0.0;
        let state = build_barycentric_initial_state("star", 1.98847e30, &[world]).unwrap();
        let star = &state.bodies[0];
        let body = &state.bodies[1];
        let r = [
            body.position_m[0] - star.position_m[0],
            body.position_m[1] - star.position_m[1],
            body.position_m[2] - star.position_m[2],
        ];
        let v = [
            body.velocity_m_per_second[0] - star.velocity_m_per_second[0],
            body.velocity_m_per_second[1] - star.velocity_m_per_second[1],
            body.velocity_m_per_second[2] - star.velocity_m_per_second[2],
        ];
        let h = [
            r[1] * v[2] - r[2] * v[1],
            r[2] * v[0] - r[0] * v[2],
            r[0] * v[1] - r[1] * v[0],
        ];
        let h_norm = (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt();
        assert!(r[1].abs() < 1e-8);
        assert!(v[1].abs() < 1e-12);
        assert!(h[1] < 0.0);
        assert!(((-h[1] / h_norm).acos()).abs() < 1e-12);
    }

    #[test]
    fn rejects_duplicate_ids_and_unbound_eccentricity() {
        let mut duplicate = planet();
        duplicate.id = "star".into();
        assert!(build_barycentric_initial_state("star", 1.0e30, &[duplicate]).is_err());
        let mut invalid = planet();
        invalid.eccentricity = 1.0;
        assert!(build_barycentric_initial_state("star", 1.0e30, &[invalid]).is_err());
    }
}
