//! Multi-cloud molecular complex initial conditions with softened centre-of-mass gravity.
//! Internal cloud hydrodynamics and cloud-to-cloud mass exchange are not yet modelled.
use serde::{Deserialize, Serialize};
use std::f64::consts::PI;

const G: f64 = 6.67430e-11;
const MSUN: f64 = 1.98847e30;
const PC: f64 = 3.085677581491367e16;
const YEAR: f64 = 365.25 * 86400.0;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MolecularCloudComplexConfig {
    pub seed: String,
    pub cloud_count: usize,
    pub cloud_mass_solar: f64,
    pub cloud_radius_pc: f64,
    pub cloud_temperature_k: f64,
    pub complex_radius_pc: f64,
    pub target_virial_ratio: f64,
    pub integration_duration_myr: f64,
    pub integration_steps: usize,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MolecularCloudComponent {
    pub cloud_id: String,
    pub mass_solar: f64,
    pub radius_pc: f64,
    pub temperature_k: f64,
    pub position_pc: [f64; 3],
    pub velocity_km_s: [f64; 3],
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MolecularCloudComplexAudit {
    pub cloud_count: usize,
    pub total_mass_solar: f64,
    pub sum_component_volume_pc3: f64,
    pub equal_volume_sphere_radius_pc: f64,
    pub spatial_envelope_radius_pc: f64,
    pub initial_virial_ratio: f64,
    pub initial_total_energy_j: f64,
    pub final_total_energy_j: f64,
    pub relative_energy_error: f64,
    pub mass_conservation_error_solar: f64,
    pub minimum_initial_separation_pc: f64,
    pub overlapping_cloud_pair_count: usize,
    pub pairwise_overlap_volume_sum_pc3: f64,
    pub integration_duration_myr: f64,
    pub integration_steps: usize,
    pub gravitational_softening_pc: f64,
    pub dynamics_model: String,
    pub caveats: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MolecularCloudComplex {
    pub seed: String,
    pub initial_clouds: Vec<MolecularCloudComponent>,
    pub final_clouds: Vec<MolecularCloudComponent>,
    pub audit: MolecularCloudComplexAudit,
}

fn norm2(v: [f64; 3]) -> f64 { v[0]*v[0] + v[1]*v[1] + v[2]*v[2] }
fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] { [a[0]-b[0], a[1]-b[1], a[2]-b[2]] }

fn overlap_volume(r: f64, d: f64) -> f64 {
    if d >= 2.0*r { return 0.0; }
    if d <= 0.0 { return (4.0/3.0)*PI*r.powi(3); }
    PI * (2.0*r-d).powi(2) * (d*d + 4.0*d*r) / (12.0*d)
}

fn energy(masses: &[f64], p: &[[f64;3]], v: &[[f64;3]], eps: f64) -> (f64,f64) {
    let kinetic = masses.iter().zip(v).map(|(m,x)| 0.5*m*norm2(*x)).sum();
    let mut potential = 0.0;
    for i in 0..masses.len() { for j in i+1..masses.len() {
        potential -= G*masses[i]*masses[j] / (norm2(sub(p[j],p[i]))+eps*eps).sqrt();
    }}
    (kinetic,potential)
}

fn accel(masses: &[f64], p: &[[f64;3]], eps: f64) -> Vec<[f64;3]> {
    let mut a = vec![[0.0;3]; masses.len()];
    for i in 0..masses.len() { for j in i+1..masses.len() {
        let d = sub(p[j],p[i]);
        let inv = (norm2(d)+eps*eps).powf(-1.5);
        for k in 0..3 {
            a[i][k] += G*masses[j]*d[k]*inv;
            a[j][k] -= G*masses[i]*d[k]*inv;
        }
    }}
    a
}

pub fn generate_molecular_cloud_complex(c: &MolecularCloudComplexConfig) -> Result<MolecularCloudComplex,String> {
    if c.seed.trim().is_empty() || !(2..=16).contains(&c.cloud_count) { return Err("Seed must be non-empty and cloudCount in [2,16].".into()); }
    for (n,x) in [("cloudMassSolar",c.cloud_mass_solar),("cloudRadiusPc",c.cloud_radius_pc),("cloudTemperatureK",c.cloud_temperature_k),("complexRadiusPc",c.complex_radius_pc),("integrationDurationMyr",c.integration_duration_myr)] {
        if !x.is_finite() || x<=0.0 { return Err(format!("{n} must be finite and positive.")); }
    }
    if !(5.0..=100.0).contains(&c.cloud_temperature_k) || c.complex_radius_pc<c.cloud_radius_pc
        || !c.target_virial_ratio.is_finite() || !(0.05..=2.0).contains(&c.target_virial_ratio)
        || !(100..=100_000).contains(&c.integration_steps) { return Err("Cloud-complex parameters are outside supported bounds.".into()); }

    let hash = c.seed.bytes().fold(14_695_981_039_346_656_037_u64, |h,b| (h ^ b as u64).wrapping_mul(1_099_511_628_211));
    let phase = hash as f64 / u64::MAX as f64 * 2.0*PI;
    let golden = PI*(3.0-5.0_f64.sqrt());
    let mut p = Vec::with_capacity(c.cloud_count);
    let mut v = Vec::with_capacity(c.cloud_count);
    for i in 0..c.cloud_count {
        let z = 1.0 - 2.0*(i as f64+0.5)/c.cloud_count as f64;
        let xy = (1.0-z*z).sqrt();
        let phi = phase+i as f64*golden;
        p.push([c.complex_radius_pc*xy*phi.cos()*PC,c.complex_radius_pc*xy*phi.sin()*PC,c.complex_radius_pc*z*PC]);
        v.push([-phi.sin(),phi.cos(),0.25*(2.0*phi).sin()]);
    }
    let mut pc=[0.0;3]; let mut vc=[0.0;3];
    for x in &p { for k in 0..3 { pc[k]+=x[k]/c.cloud_count as f64; }}
    for x in &v { for k in 0..3 { vc[k]+=x[k]/c.cloud_count as f64; }}
    for x in &mut p { for k in 0..3 { x[k]-=pc[k]; }}
    for x in &mut v { for k in 0..3 { x[k]-=vc[k]; }}

    let m = c.cloud_mass_solar*MSUN;
    let masses=vec![m;c.cloud_count];
    let eps=c.cloud_radius_pc*PC;
    let (_,u0)=energy(&masses,&p,&vec![[0.0;3];c.cloud_count],eps);
    let kraw=v.iter().map(|x|0.5*m*norm2(*x)).sum::<f64>();
    let scale=(c.target_virial_ratio*u0.abs()/kraw).sqrt();
    for x in &mut v { for k in 0..3 { x[k]*=scale; }}
    let initial_p=p.clone(); let initial_v=v.clone();
    let (k0,u0)=energy(&masses,&p,&v,eps);
    let q0=k0/u0.abs();

    let duration=c.integration_duration_myr*1.0e6*YEAR;
    let dt=duration/c.integration_steps as f64;
    let mut a=accel(&masses,&p,eps);
    for _ in 0..c.integration_steps {
        for i in 0..c.cloud_count { for k in 0..3 { v[i][k]+=0.5*dt*a[i][k]; p[i][k]+=dt*v[i][k]; }}
        a=accel(&masses,&p,eps);
        for i in 0..c.cloud_count { for k in 0..3 { v[i][k]+=0.5*dt*a[i][k]; }}
    }
    let (kf,uf)=energy(&masses,&p,&v,eps);
    let e0=k0+u0; let ef=kf+uf;
    let rel=(ef-e0).abs()/e0.abs().max(1.0);

    let mut initial=Vec::new(); let mut final_state=Vec::new();
    let mut min_sep=f64::INFINITY; let mut overlap_pairs=0; let mut overlap_sum=0.0;
    for i in 0..c.cloud_count {
        initial.push(MolecularCloudComponent { cloud_id:format!("molecular-cloud-{:02}",i+1),mass_solar:c.cloud_mass_solar,radius_pc:c.cloud_radius_pc,temperature_k:c.cloud_temperature_k,position_pc:initial_p[i].map(|x|x/PC),velocity_km_s:initial_v[i].map(|x|x/1000.0) });
        final_state.push(MolecularCloudComponent { cloud_id:format!("molecular-cloud-{:02}",i+1),mass_solar:c.cloud_mass_solar,radius_pc:c.cloud_radius_pc,temperature_k:c.cloud_temperature_k,position_pc:p[i].map(|x|x/PC),velocity_km_s:v[i].map(|x|x/1000.0) });
        for j in i+1..c.cloud_count {
            let d=norm2(sub(initial_p[i],initial_p[j])).sqrt()/PC;
            min_sep=min_sep.min(d);
            let overlap=overlap_volume(c.cloud_radius_pc,d);
            if overlap>0.0 { overlap_pairs+=1; overlap_sum+=overlap; }
        }
    }
    let total_mass=c.cloud_count as f64*c.cloud_mass_solar;
    let component_volume=c.cloud_count as f64*(4.0/3.0)*PI*c.cloud_radius_pc.powi(3);
    let audit=MolecularCloudComplexAudit {
        cloud_count:c.cloud_count,total_mass_solar:total_mass,sum_component_volume_pc3:component_volume,
        equal_volume_sphere_radius_pc:(3.0*component_volume/(4.0*PI)).cbrt(),
        spatial_envelope_radius_pc:c.complex_radius_pc+c.cloud_radius_pc,initial_virial_ratio:q0,
        initial_total_energy_j:e0,final_total_energy_j:ef,relative_energy_error:rel,
        mass_conservation_error_solar:0.0,minimum_initial_separation_pc:min_sep,
        overlapping_cloud_pair_count:overlap_pairs,pairwise_overlap_volume_sum_pc3:overlap_sum,
        integration_duration_myr:c.integration_duration_myr,integration_steps:c.integration_steps,
        gravitational_softening_pc:c.cloud_radius_pc,
        dynamics_model:"softened Newtonian gravity between cloud centres; kick-drift-kick leapfrog".into(),
        caveats:vec![
            "Clouds are constant-mass, constant-radius components during this first complex experiment.".into(),
            "Internal turbulence, gas pressure, shocks, magnetic fields, radiation feedback and hydrodynamic mass exchange are not solved.".into(),
            "Pairwise overlap volume is a diagnostic sum; triple overlaps are counted more than once.".into(),
            "Ordinary PSFE generation is run independently for each cloud; centre trajectories are not yet fed back into fragmentation or planetary systems.".into()
        ]
    };
    if !rel.is_finite() { return Err("Cloud-complex gravity integration produced invalid energy.".into()); }
    Ok(MolecularCloudComplex{seed:c.seed.clone(),initial_clouds:initial,final_clouds:final_state,audit})
}

#[cfg(test)]
mod tests {
    use super::*;
    fn config()->MolecularCloudComplexConfig { MolecularCloudComplexConfig{seed:"ten-cloud-test".into(),cloud_count:10,cloud_mass_solar:10_000.0,cloud_radius_pc:10.0,cloud_temperature_k:12.0,complex_radius_pc:20.0,target_virial_ratio:0.5,integration_duration_myr:5.0,integration_steps:5_000} }
    #[test] fn ten_clouds_make_a_mass_closed_complex() {
        let x=generate_molecular_cloud_complex(&config()).unwrap();
        assert_eq!(x.initial_clouds.len(),10);
        assert!((x.audit.total_mass_solar-100_000.0).abs()<1e-8);
        assert!((x.audit.equal_volume_sphere_radius_pc-21.5443469).abs()<1e-6);
        assert!((x.audit.initial_virial_ratio-0.5).abs()<1e-10);
        assert!(x.audit.overlapping_cloud_pair_count>0);
        assert!(x.audit.relative_energy_error<0.05);
    }
    #[test] fn invalid_complex_is_rejected() { let mut x=config();x.cloud_count=1;assert!(generate_molecular_cloud_complex(&x).is_err()); }
}
