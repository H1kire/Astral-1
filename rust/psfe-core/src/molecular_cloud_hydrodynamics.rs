//! Coarse 3-D self-gravitating isothermal SPH for interacting molecular-cloud complexes.
//!
//! All cloud components are evolved in one Lagrangian gas-particle calculation, so
//! pressure forces, shocks and gravity can mix material across the initial cloud
//! boundaries. This is a global-complex model; it does not yet resolve sink-particle
//! formation, magnetic fields, chemistry or radiative feedback.
use serde::{Deserialize, Serialize};
use crate::molecular_cloud_complex::MolecularCloudComplex;

const G: f64 = 6.67430e-11;
const K_B: f64 = 1.380649e-23;
const M_H: f64 = 1.6735575e-27;
const MSUN: f64 = 1.98847e30;
const PC: f64 = 3.085677581491367e16;
const KM: f64 = 1000.0;
const PI: f64 = std::f64::consts::PI;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MolecularCloudHydrodynamicsInput {
    pub seed: String,
    pub particles_per_cloud: usize,
    pub duration_seconds: f64,
    pub maximum_steps: usize,
    /// Target K/|U| for each cloud's unresolved internal turbulence.
    pub target_internal_virial_ratio: f64,
    pub mean_molecular_weight: f64,
    pub smoothing_length_factor: f64,
    pub artificial_viscosity_alpha: f64,
    pub artificial_viscosity_beta: f64,
    pub gravitational_softening_factor: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MolecularCloudHydrodynamicsParticleSnapshot {
    pub index: usize,
    pub source_cloud: usize,
    pub mass_kg: f64,
    pub position_m: [f64; 3],
    pub velocity_m_s: [f64; 3],
    pub density_kg_m3: f64,
    pub smoothing_length_m: f64,
    pub isothermal_sound_speed_m_s: f64,
    pub local_jeans_length_m: f64,
    pub local_jeans_mass_kg: f64,
    pub sph_kernel_mass_kg: f64,
    /// Jeans mass divided by the conservative 64-particle resolution mass.
    pub jeans_resolution_ratio: f64,
    pub locally_jeans_unstable: bool,
    pub jeans_fragmentation_resolved: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct MolecularCloudHydrodynamicsSnapshot {
    pub seed: String,
    pub cloud_count: usize,
    pub particles_per_cloud: usize,
    pub particle_count: usize,
    pub elapsed_time_seconds: f64,
    pub integration_steps: usize,
    pub initial_gas_mass_kg: f64,
    pub final_gas_mass_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub initial_kinetic_energy_j: f64,
    pub final_kinetic_energy_j: f64,
    pub initial_gravitational_energy_j: f64,
    pub final_gravitational_energy_j: f64,
    pub artificial_viscosity_dissipation_j: f64,
    pub initial_virial_ratio: f64,
    pub final_virial_ratio: f64,
    pub minimum_density_kg_m3: f64,
    pub maximum_density_kg_m3: f64,
    pub maximum_pressure_pa: f64,
    pub maximum_speed_m_s: f64,
    pub locally_jeans_unstable_particle_count: usize,
    pub jeans_underresolved_particle_count: usize,
    pub minimum_jeans_resolution_ratio: f64,
    /// Final Lagrangian SPH field, exported for the next sink/core-formation stage.
    pub particle_state: Vec<MolecularCloudHydrodynamicsParticleSnapshot>,
    /// Mean fraction of each particle's SPH density contributed by other source clouds.
    pub mean_cross_cloud_neighbour_density_fraction: f64,
    /// Fraction of particle mass now closer to another source cloud's centre of mass.
    pub cross_cloud_material_reassignment_fraction: f64,
    pub caveats: Vec<String>,
}

#[derive(Clone)]
struct GasParticle {
    mass_kg: f64,
    position_m: [f64; 3],
    velocity_m_s: [f64; 3],
    smoothing_length_m: f64,
    sound_speed_m_s: f64,
    source_cloud: usize,
    density_kg_m3: f64,
}

#[derive(Clone)]
struct DeterministicRng(u64);
impl DeterministicRng {
    fn from_seed(seed: &str) -> Self {
        let hash = seed.bytes().fold(14_695_981_039_346_656_037_u64,
            |h, b| (h ^ b as u64).wrapping_mul(1_099_511_628_211));
        Self(if hash == 0 { 0x9e3779b97f4a7c15 } else { hash })
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13; x ^= x >> 7; x ^= x << 17;
        self.0 = x; x
    }
    fn uniform(&mut self) -> f64 {
        ((self.next() >> 11) as f64 / ((1_u64 << 53) as f64)).clamp(1.0e-12, 1.0 - 1.0e-12)
    }
    fn normal(&mut self) -> f64 {
        let r = (-2.0 * self.uniform().ln()).sqrt();
        r * (2.0 * PI * self.uniform()).cos()
    }
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 { a[0]*b[0] + a[1]*b[1] + a[2]*b[2] }
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] { [a[0]-b[0], a[1]-b[1], a[2]-b[2]] }
fn norm(a: [f64; 3]) -> f64 { dot(a, a).sqrt() }
fn add_scaled(a: &mut [f64; 3], b: [f64; 3], scale: f64) {
    for k in 0..3 { a[k] += b[k] * scale; }
}

fn cubic_spline_kernel(distance: f64, h: f64) -> f64 {
    let q = distance / h;
    if q >= 2.0 { return 0.0; }
    let shape = if q < 1.0 {
        1.0 - 1.5*q*q + 0.75*q*q*q
    } else {
        0.25 * (2.0-q).powi(3)
    };
    shape / (PI * h.powi(3))
}

fn cubic_spline_gradient(distance: f64, h: f64) -> f64 {
    if distance <= 0.0 { return 0.0; }
    let q = distance / h;
    if q >= 2.0 { return 0.0; }
    let derivative = if q < 1.0 {
        -3.0*q + 2.25*q*q
    } else {
        -0.75 * (2.0-q).powi(2)
    };
    derivative / (PI * h.powi(4))
}

fn initialize_particles(
    complex: &MolecularCloudComplex,
    input: &MolecularCloudHydrodynamicsInput,
) -> Result<Vec<GasParticle>, String> {
    let mut rng = DeterministicRng::from_seed(&input.seed);
    let mut particles = Vec::with_capacity(complex.initial_clouds.len() * input.particles_per_cloud);
    for (cloud_index, cloud) in complex.initial_clouds.iter().enumerate() {
        let cloud_mass = cloud.mass_solar * MSUN;
        let radius = cloud.radius_pc * PC;
        let particle_mass = cloud_mass / input.particles_per_cloud as f64;
        let spacing = radius * (4.0 * PI / (3.0 * input.particles_per_cloud as f64)).cbrt();
        let smoothing = input.smoothing_length_factor * spacing;
        let sound_speed = (K_B * cloud.temperature_k
            / (input.mean_molecular_weight * M_H)).sqrt();
        let centre = cloud.position_pc.map(|x| x * PC);
        let centre_velocity = cloud.velocity_km_s.map(|x| x * KM);
        let target_v_rms = (6.0/5.0 * input.target_internal_virial_ratio
            * G * cloud_mass / radius).sqrt();
        let mut offsets = Vec::with_capacity(input.particles_per_cloud);
        let mut velocities = Vec::with_capacity(input.particles_per_cloud);
        for _ in 0..input.particles_per_cloud {
            let radial = rng.uniform().cbrt() * radius;
            let z = 2.0*rng.uniform()-1.0;
            let phi = 2.0*PI*rng.uniform();
            let xy = (1.0-z*z).sqrt();
            offsets.push([radial*xy*phi.cos(), radial*xy*phi.sin(), radial*z]);
            velocities.push([rng.normal(), rng.normal(), rng.normal()]);
        }
        let mut mean = [0.0; 3];
        for velocity in &velocities { for k in 0..3 { mean[k] += velocity[k] / velocities.len() as f64; } }
        for velocity in &mut velocities { for k in 0..3 { velocity[k] -= mean[k]; } }
        let raw_rms = (velocities.iter().map(|v| dot(*v,*v)).sum::<f64>()
            / velocities.len() as f64).sqrt();
        if raw_rms <= 0.0 { return Err("Turbulent velocity initialization collapsed to zero.".into()); }
        let scale = target_v_rms / raw_rms;
        for index in 0..input.particles_per_cloud {
            let mut position = centre;
            add_scaled(&mut position, offsets[index], 1.0);
            let mut velocity = centre_velocity;
            add_scaled(&mut velocity, velocities[index], scale);
            particles.push(GasParticle {
                mass_kg: particle_mass, position_m: position, velocity_m_s: velocity,
                smoothing_length_m: smoothing, sound_speed_m_s: sound_speed,
                source_cloud: cloud_index, density_kg_m3: 0.0,
            });
        }
    }
    Ok(particles)
}

fn update_densities(particles: &mut [GasParticle]) -> f64 {
    let mut cross_fraction_sum = 0.0;
    for i in 0..particles.len() {
        let mut density = particles[i].mass_kg
            * cubic_spline_kernel(0.0, particles[i].smoothing_length_m);
        let mut cross_density = 0.0;
        for j in 0..particles.len() {
            if i == j { continue; }
            let distance = norm(sub(particles[i].position_m, particles[j].position_m));
            let contribution = particles[j].mass_kg
                * cubic_spline_kernel(distance, particles[i].smoothing_length_m);
            density += contribution;
            if particles[i].source_cloud != particles[j].source_cloud {
                cross_density += contribution;
            }
        }
        particles[i].density_kg_m3 = density.max(1.0e-30);
        cross_fraction_sum += (cross_density / density.max(1.0e-30)).clamp(0.0, 1.0);
    }
    cross_fraction_sum / particles.len().max(1) as f64
}

fn compute_accelerations(
    particles: &[GasParticle],
    alpha_viscosity: f64,
    beta_viscosity: f64,
    softening_factor: f64,
) -> (Vec<[f64; 3]>, f64) {
    let mut acceleration = vec![[0.0; 3]; particles.len()];
    let mut shock_power = 0.0;
    for i in 0..particles.len() {
        for j in (i+1)..particles.len() {
            let displacement = sub(particles[i].position_m, particles[j].position_m);
            let distance_sq = dot(displacement, displacement);
            let distance = distance_sq.sqrt();
            let softening = softening_factor
                * 0.5 * (particles[i].smoothing_length_m + particles[j].smoothing_length_m);
            let gravity_inv = (distance_sq + softening*softening).powf(-1.5);
            add_scaled(&mut acceleration[i], displacement,
                -G * particles[j].mass_kg * gravity_inv);
            add_scaled(&mut acceleration[j], displacement,
                G * particles[i].mass_kg * gravity_inv);

            let h = 0.5 * (particles[i].smoothing_length_m + particles[j].smoothing_length_m);
            if distance <= 0.0 || distance >= 2.0*h { continue; }
            let rho_i = particles[i].density_kg_m3;
            let rho_j = particles[j].density_kg_m3;
            let cs_i = particles[i].sound_speed_m_s;
            let cs_j = particles[j].sound_speed_m_s;
            let pressure_i = cs_i*cs_i*rho_i;
            let pressure_j = cs_j*cs_j*rho_j;
            let sound_bar = 0.5*(cs_i+cs_j);
            let density_bar = 0.5*(rho_i+rho_j);
            let relative_velocity = sub(particles[i].velocity_m_s, particles[j].velocity_m_s);
            let approach = dot(relative_velocity, displacement);
            let mu = if approach < 0.0 {
                h * approach / (distance_sq + 0.01*h*h)
            } else { 0.0 };
            let viscosity = if approach < 0.0 {
                (-alpha_viscosity*sound_bar*mu + beta_viscosity*mu*mu) / density_bar
            } else { 0.0 };
            let coefficient = pressure_i/(rho_i*rho_i)
                + pressure_j/(rho_j*rho_j) + viscosity;
            let gradient = cubic_spline_gradient(distance, h);
            let gradient_vector = displacement.map(|x| x * gradient / distance);
            add_scaled(&mut acceleration[i], gradient_vector,
                -particles[j].mass_kg*coefficient);
            add_scaled(&mut acceleration[j], gradient_vector,
                particles[i].mass_kg*coefficient);
            if viscosity > 0.0 {
                let velocity_gradient = dot(relative_velocity, gradient_vector);
                if velocity_gradient > 0.0 {
                    shock_power += particles[i].mass_kg * particles[j].mass_kg
                        * viscosity * velocity_gradient;
                }
            }
        }
    }
    (acceleration, shock_power.max(0.0))
}

fn energies(particles: &[GasParticle], softening_factor: f64) -> (f64, f64) {
    let kinetic = particles.iter().map(|p| 0.5*p.mass_kg*dot(p.velocity_m_s,p.velocity_m_s)).sum();
    let mut potential = 0.0;
    for i in 0..particles.len() {
        for j in (i+1)..particles.len() {
            let h = 0.5*(particles[i].smoothing_length_m+particles[j].smoothing_length_m);
            let eps = softening_factor*h;
            let r = norm(sub(particles[i].position_m,particles[j].position_m));
            potential -= G*particles[i].mass_kg*particles[j].mass_kg/(r*r+eps*eps).sqrt();
        }
    }
    (kinetic, potential)
}

fn material_reassignment_fraction(particles: &[GasParticle]) -> f64 {
    let cloud_count = particles.iter().map(|p| p.source_cloud).max().unwrap_or(0)+1;
    let mut centres = vec![[0.0;3]; cloud_count];
    let mut masses = vec![0.0; cloud_count];
    for p in particles {
        masses[p.source_cloud] += p.mass_kg;
        add_scaled(&mut centres[p.source_cloud],p.position_m,p.mass_kg);
    }
    for i in 0..cloud_count {
        if masses[i] > 0.0 { for k in 0..3 { centres[i][k] /= masses[i]; } }
    }
    let mut reassigned_mass = 0.0;
    let total_mass = particles.iter().map(|p|p.mass_kg).sum::<f64>();
    for p in particles {
        let nearest = centres.iter().enumerate()
            .min_by(|(_,a),(_,b)| norm(sub(p.position_m,**a)).total_cmp(&norm(sub(p.position_m,**b))))
            .map(|(index,_)|index).unwrap_or(p.source_cloud);
        if nearest != p.source_cloud { reassigned_mass += p.mass_kg; }
    }
    if total_mass > 0.0 { reassigned_mass/total_mass } else { 0.0 }
}

/// Evolve every cloud's gas particles together in one 3-D self-gravitating SPH domain.
pub fn evolve_molecular_cloud_complex_hydrodynamics(
    complex: &MolecularCloudComplex,
    input: &MolecularCloudHydrodynamicsInput,
) -> Result<MolecularCloudHydrodynamicsSnapshot, String> {
    if input.seed.trim().is_empty() { return Err("Hydrodynamics seed must not be empty.".into()); }
    if complex.initial_clouds.len() < 2 { return Err("At least two cloud components are required.".into()); }
    if !(8..=128).contains(&input.particles_per_cloud) {
        return Err("particlesPerCloud must be in [8,128] for the coarse global-complex solver.".into());
    }
    let particle_count = complex.initial_clouds.len()*input.particles_per_cloud;
    if particle_count > 2048 { return Err("Total SPH particle count must not exceed 2048 in this solver tier.".into()); }
    if !input.duration_seconds.is_finite() || input.duration_seconds <= 0.0 {
        return Err("durationSeconds must be finite and positive.".into());
    }
    if !(16..=512).contains(&input.maximum_steps) { return Err("maximumSteps must be in [16,512].".into()); }
    if !input.target_internal_virial_ratio.is_finite() || !(0.05..=2.0).contains(&input.target_internal_virial_ratio) {
        return Err("targetInternalVirialRatio must be in [0.05,2].".into());
    }
    if !input.mean_molecular_weight.is_finite() || !(1.0..=4.0).contains(&input.mean_molecular_weight) {
        return Err("meanMolecularWeight must be in [1,4].".into());
    }
    if !input.smoothing_length_factor.is_finite() || !(0.5..=3.0).contains(&input.smoothing_length_factor)
        || !input.artificial_viscosity_alpha.is_finite() || !(0.0..=2.0).contains(&input.artificial_viscosity_alpha)
        || !input.artificial_viscosity_beta.is_finite() || !(0.0..=4.0).contains(&input.artificial_viscosity_beta)
        || !input.gravitational_softening_factor.is_finite() || !(0.001..=0.5).contains(&input.gravitational_softening_factor) {
        return Err("SPH smoothing, viscosity or gravity-softening parameters are outside supported bounds.".into());
    }

    let mut particles = initialize_particles(complex,input)?;
    let initial_mass = particles.iter().map(|p|p.mass_kg).sum::<f64>();
    let initial_cross_fraction = update_densities(&mut particles);
    let (initial_acceleration, _) = compute_accelerations(&particles,input.artificial_viscosity_alpha,
        input.artificial_viscosity_beta,input.gravitational_softening_factor);
    let (initial_kinetic, initial_potential) = energies(&particles,input.gravitational_softening_factor);
    let initial_virial = if initial_potential.abs()>0.0 {initial_kinetic/initial_potential.abs()} else {0.0};
    let mut acceleration = initial_acceleration;
    let base_dt = input.duration_seconds/input.maximum_steps as f64;
    let mut elapsed = 0.0;
    let mut steps = 0usize;
    let mut viscosity_energy = 0.0;
    let mut mean_cross_fraction = initial_cross_fraction;

    while elapsed < input.duration_seconds && steps < input.maximum_steps {
        let max_speed = particles.iter().map(|p|norm(p.velocity_m_s)).fold(0.0_f64,f64::max);
        let max_sound = particles.iter().map(|p|p.sound_speed_m_s).fold(0.0_f64,f64::max);
        let max_acceleration = acceleration.iter().map(|a|norm(*a)).fold(0.0_f64,f64::max);
        let min_h = particles.iter().map(|p|p.smoothing_length_m).fold(f64::INFINITY,f64::min);
        let dt_cfl = 0.25*min_h/(max_speed+max_sound).max(1.0e-12);
        let dt_gravity = if max_acceleration>0.0 {0.25*(min_h/max_acceleration).sqrt()} else {base_dt};
        let dt = base_dt.min(dt_cfl).min(dt_gravity).min(input.duration_seconds-elapsed);
        if !dt.is_finite() || dt <= input.duration_seconds*1.0e-14 {
            return Err("SPH adaptive timestep collapsed below the numerical floor.".into());
        }
        for i in 0..particles.len() {
            add_scaled(&mut particles[i].velocity_m_s,acceleration[i],0.5*dt);
            let drift_velocity = particles[i].velocity_m_s;
            add_scaled(&mut particles[i].position_m,drift_velocity,dt);
        }
        mean_cross_fraction = update_densities(&mut particles);
        let (next_acceleration, shock_power) = compute_accelerations(&particles,input.artificial_viscosity_alpha,
            input.artificial_viscosity_beta,input.gravitational_softening_factor);
        for i in 0..particles.len() {
            add_scaled(&mut particles[i].velocity_m_s,next_acceleration[i],0.5*dt);
        }
        viscosity_energy += shock_power*dt;
        acceleration = next_acceleration;
        elapsed += dt;
        steps += 1;
    }
    if elapsed < input.duration_seconds*(1.0-1.0e-10) {
        return Err(format!("SPH reached maximumSteps ({}) after only {:.3}% of requested duration; increase resolution budget or reduce duration.",
            input.maximum_steps,100.0*elapsed/input.duration_seconds));
    }
    let (final_kinetic,final_potential)=energies(&particles,input.gravitational_softening_factor);
    let final_mass=particles.iter().map(|p|p.mass_kg).sum::<f64>();
    let densities=particles.iter().map(|p|p.density_kg_m3).collect::<Vec<_>>();
    let maximum_pressure=particles.iter().map(|p|p.sound_speed_m_s.powi(2)*p.density_kg_m3)
        .fold(0.0_f64,f64::max);
    let maximum_speed=particles.iter().map(|p|norm(p.velocity_m_s)).fold(0.0_f64,f64::max);
    let final_virial=if final_potential.abs()>0.0{final_kinetic/final_potential.abs()}else{0.0};
    let particle_state = particles.iter().enumerate().map(|(index, particle)| {
        let rho = particle.density_kg_m3.max(1.0e-30);
        let sound_speed = particle.sound_speed_m_s;
        let jeans_length = sound_speed * (PI / (G * rho)).sqrt();
        let jeans_mass = (PI.powf(2.5) / 6.0) * sound_speed.powi(3)
            / (G.powf(1.5) * rho.sqrt());
        let kernel_radius = 2.0 * particle.smoothing_length_m;
        let kernel_mass = rho * (4.0 / 3.0) * PI * kernel_radius.powi(3);
        let resolution_mass = 64.0 * particle.mass_kg;
        let resolution_ratio = jeans_mass / resolution_mass.max(1.0e-30);
        MolecularCloudHydrodynamicsParticleSnapshot {
            index, source_cloud: particle.source_cloud, mass_kg: particle.mass_kg,
            position_m: particle.position_m, velocity_m_s: particle.velocity_m_s,
            density_kg_m3: rho, smoothing_length_m: particle.smoothing_length_m,
            isothermal_sound_speed_m_s: sound_speed,
            local_jeans_length_m: jeans_length, local_jeans_mass_kg: jeans_mass,
            sph_kernel_mass_kg: kernel_mass, jeans_resolution_ratio: resolution_ratio,
            locally_jeans_unstable: kernel_mass > jeans_mass,
            jeans_fragmentation_resolved: resolution_ratio >= 1.0,
        }
    }).collect::<Vec<_>>();
    let locally_jeans_unstable_particle_count = particle_state.iter()
        .filter(|particle| particle.locally_jeans_unstable).count();
    let jeans_underresolved_particle_count = particle_state.iter()
        .filter(|particle| !particle.jeans_fragmentation_resolved).count();
    let minimum_jeans_resolution_ratio = particle_state.iter()
        .map(|particle| particle.jeans_resolution_ratio)
        .fold(f64::INFINITY, f64::min);
    let _ = initial_cross_fraction;
    Ok(MolecularCloudHydrodynamicsSnapshot {
        seed:input.seed.clone(),cloud_count:complex.initial_clouds.len(),
        particles_per_cloud:input.particles_per_cloud,particle_count,
        elapsed_time_seconds:elapsed,integration_steps:steps,
        initial_gas_mass_kg:initial_mass,final_gas_mass_kg:final_mass,
        mass_conservation_error_kg:initial_mass-final_mass,
        initial_kinetic_energy_j:initial_kinetic,final_kinetic_energy_j:final_kinetic,
        initial_gravitational_energy_j:initial_potential,final_gravitational_energy_j:final_potential,
        artificial_viscosity_dissipation_j:viscosity_energy,
        initial_virial_ratio:initial_virial,final_virial_ratio:final_virial,
        minimum_density_kg_m3:densities.iter().copied().fold(f64::INFINITY,f64::min),
        maximum_density_kg_m3:densities.iter().copied().fold(0.0_f64,f64::max),
        maximum_pressure_pa:maximum_pressure,maximum_speed_m_s:maximum_speed,
        locally_jeans_unstable_particle_count,jeans_underresolved_particle_count,
        minimum_jeans_resolution_ratio,particle_state,
        mean_cross_cloud_neighbour_density_fraction:mean_cross_fraction,
        cross_cloud_material_reassignment_fraction:material_reassignment_fraction(&particles),
        caveats:vec![
            "This is a coarse, isothermal 3-D SPH model of the whole cloud complex; particle masses are too large to resolve individual prestellar cores.".into(),
            "Self-gravity, pressure forces and Monaghan artificial viscosity are included; cooling is represented by the isothermal closure.".into(),
            "Magnetic fields, chemistry, radiative transfer, stellar feedback, sink particles and adaptive particle splitting are not yet included.".into(),
            "The exported particle field includes local Jeans length/mass and a conservative 64-particle resolution diagnostic. Under-resolved Jeans-unstable regions are diagnostics only and must not be converted directly into stars or sink particles.".into(),
            "Cross-cloud mixing metrics are Lagrangian-origin diagnostics, not a separate sub-grid turbulent-diffusion model.".into(),
            "The current solver is an initial hydrodynamic tier and does not yet replace the higher-resolution PSFE fragmentation/stellar-population generator.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::molecular_cloud_complex::{generate_molecular_cloud_complex,MolecularCloudComplexConfig};

    #[test]
    fn interacting_clouds_complete_isothermal_sph_with_mass_conservation() {
        let complex=generate_molecular_cloud_complex(&MolecularCloudComplexConfig{
            seed:"sph-unit-test".into(),cloud_count:2,cloud_mass_solar:10_000.0,
            cloud_radius_pc:10.0,cloud_temperature_k:12.0,complex_radius_pc:10.0,
            target_virial_ratio:0.5,integration_duration_myr:0.01,integration_steps:100,
        }).unwrap();
        let result=evolve_molecular_cloud_complex_hydrodynamics(&complex,&MolecularCloudHydrodynamicsInput{
            seed:"sph-unit-test".into(),particles_per_cloud:8,duration_seconds:1.0e9,
            maximum_steps:32,target_internal_virial_ratio:0.5,mean_molecular_weight:2.33,
            smoothing_length_factor:1.2,artificial_viscosity_alpha:1.0,
            artificial_viscosity_beta:2.0,gravitational_softening_factor:0.05,
        }).unwrap();
        assert_eq!(result.particle_count,16);
        assert_eq!(result.integration_steps,32);
        assert!(result.minimum_density_kg_m3.is_finite()&&result.minimum_density_kg_m3>0.0);
        assert!(result.maximum_pressure_pa.is_finite()&&result.maximum_pressure_pa>0.0);
        assert!(result.artificial_viscosity_dissipation_j.is_finite()&&result.artificial_viscosity_dissipation_j>=0.0);
        assert_eq!(result.particle_state.len(), result.particle_count);
        assert!(result.particle_state.iter().all(|particle|
            particle.local_jeans_length_m.is_finite() && particle.local_jeans_length_m > 0.0
            && particle.local_jeans_mass_kg.is_finite() && particle.local_jeans_mass_kg > 0.0
            && particle.jeans_resolution_ratio.is_finite() && particle.jeans_resolution_ratio > 0.0));
        assert!(result.minimum_jeans_resolution_ratio.is_finite());
        assert!(result.mass_conservation_error_kg.abs()/result.initial_gas_mass_kg<1.0e-12);
    }
}
