//! Conservative 2D transport of solids through a circumplanetary gas disk.
//! Dust drift uses local pressure support and Stokes-number drag; turbulent
//! diffusion transports the dust-to-gas ratio. SI units throughout.
use serde::{Deserialize, Serialize};
use crate::circumplanetary_hydrodynamics_2d::CircumplanetaryHydro2DResult;

const KB: f64 = 1.380649e-23;
const MP: f64 = 1.67262192369e-27;
const MAX_CELLS: usize = 65_536;
const MAX_STEPS: usize = 2_000_000;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryDust2DInput {
    pub id: String,
    pub gas: CircumplanetaryHydro2DResult,
    pub temperature_k: Vec<f64>,
    pub mean_molecular_weight: f64,
    /// Dust surface density, flattened as radial index * azimuthal cells + azimuth.
    pub initial_dust_surface_density_kg_m2: Vec<f64>,
    /// Local dimensionless stopping time, St = t_stop * orbital frequency.
    pub stokes_number: Vec<f64>,
    pub turbulent_schmidt_number: f64,
    pub duration_seconds: f64,
    pub maximum_time_steps: Option<usize>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CircumplanetaryDust2DResult {
    pub id: String,
    pub radial_cells: usize,
    pub azimuthal_cells: usize,
    pub initial_dust_mass_kg: f64,
    pub final_dust_mass_kg: f64,
    /// Cumulative dust mass transferred to satellite embryos by the lifecycle closure.
    pub accreted_by_satellites_kg: f64,
    pub mass_conservation_error_kg: f64,
    pub integrated_inward_drift_mass_kg: f64,
    pub maximum_radial_drift_speed_m_s: f64,
    pub maximum_diffusivity_m2_s: f64,
    pub completed_steps: usize,
    pub elapsed_time_seconds: f64,
    pub dust_surface_density_kg_m2: Vec<f64>,
    pub radial_drift_velocity_m_s: Vec<f64>,
    pub azimuthal_velocity_m_s: Vec<f64>,
    pub turbulent_diffusivity_m2_s: Vec<f64>,
    pub status: String,
    pub caveats: Vec<String>,
}

fn area(r0:f64,r1:f64,dphi:f64)->f64{0.5*(r1*r1-r0*r0)*dphi}
fn mass(edges:&[f64],np:usize,sigma:&[f64])->f64{
    let dp=2.0*std::f64::consts::PI/np as f64;
    (0..np*(edges.len()-1)).map(|k|{let r=k/np; sigma[k]*area(edges[r],edges[r+1],dp)}).sum()
}
fn finite_nonnegative(x:f64)->bool{x.is_finite()&&x>=0.0}


/// Conservative backward-Euler radial transport for an axisymmetric dust column.
/// The tridiagonal M-matrix combines upwind drift and diffusion of dust/gas ratio.
fn implicit_axisymmetric_radial_step(
    edges: &[f64],
    gas: &[f64],
    velocity: &[f64],
    diffusivity: &[f64],
    dust: &[f64],
    nr: usize,
    np: usize,
    dp: f64,
    gas_floor: f64,
    dt: f64,
) -> Result<(Vec<f64>, Vec<f64>), String> {
    let mut lower = vec![0.0; nr];
    let mut diagonal = vec![0.0; nr];
    let mut upper = vec![0.0; nr];
    let mut rhs = vec![0.0; nr];
    let mut left_coeff = vec![0.0; nr + 1];
    let mut right_coeff = vec![0.0; nr + 1];
    let radii: Vec<f64> = (0..nr)
        .map(|r| 0.5 * (edges[r] + edges[r + 1]))
        .collect();
    let areas: Vec<f64> = (0..nr)
        .map(|r| area(edges[r], edges[r + 1], dp))
        .collect();

    for e in 1..nr {
        let kl = (e - 1) * np;
        let kr = e * np;
        let dr = radii[e] - radii[e - 1];
        let face = edges[e] * dp;
        let vf = 0.5 * (velocity[kl] + velocity[kr]);
        let mut cl = if vf >= 0.0 { vf } else { 0.0 };
        let mut cr = if vf < 0.0 { vf } else { 0.0 };
        let gl = gas[kl];
        let gr = gas[kr];
        if gl > gas_floor && gr > gas_floor {
            let conductance = 0.5 * (diffusivity[kl] * gl + diffusivity[kr] * gr) / dr;
            cl += conductance / (dr * gl);
            cr -= conductance / (dr * gr);
        }
        left_coeff[e] = cl * face;
        right_coeff[e] = cr * face;
    }

    for r in 0..nr {
        diagonal[r] = areas[r];
        rhs[r] = dust[r * np] * areas[r];
        let left = r;
        let right = r + 1;
        diagonal[r] += dt * (left_coeff[right] - right_coeff[left]);
        if r > 0 {
            lower[r] = -dt * left_coeff[left];
        }
        if r + 1 < nr {
            upper[r] = dt * right_coeff[right];
        }
    }

    let solve = |rhs: &[f64]| -> Result<Vec<f64>, String> {
        let mut c = vec![0.0; nr];
        let mut d = vec![0.0; nr];
        let mut pivot = diagonal[0];
        if !pivot.is_finite() || pivot <= 0.0 {
            return Err("Axisymmetric dust solve has an invalid first pivot.".into());
        }
        if nr > 1 { c[0] = upper[0] / pivot; }
        d[0] = rhs[0] / pivot;
        for i in 1..nr {
            pivot = diagonal[i] - lower[i] * c[i - 1];
            if !pivot.is_finite() || pivot <= 0.0 {
                return Err("Axisymmetric dust solve lost diagonal dominance.".into());
            }
            if i + 1 < nr { c[i] = upper[i] / pivot; }
            d[i] = (rhs[i] - lower[i] * d[i - 1]) / pivot;
        }
        let mut solution = vec![0.0; nr];
        solution[nr - 1] = d[nr - 1];
        for i in (0..nr - 1).rev() {
            solution[i] = d[i] - c[i] * solution[i + 1];
        }
        let scale = solution.iter().fold(1.0_f64, |m, x| m.max(x.abs()));
        for value in &mut solution {
            if !value.is_finite() || *value < -scale * 1.0e-12 {
                return Err("Axisymmetric dust solve produced a non-physical density.".into());
            }
            *value = value.max(0.0);
        }
        Ok(solution)
    };

    let column = solve(&rhs)?;
    let mut next = vec![0.0; nr * np];
    for r in 0..nr {
        for p in 0..np {
            next[r * np + p] = column[r];
        }
    }
    let mut flux = vec![0.0; (nr + 1) * np];
    for e in 1..nr {
        for p in 0..np {
            let kl = (e - 1) * np + p;
            let kr = e * np + p;
            flux[e * np + p] =
                left_coeff[e] * column[e - 1] + right_coeff[e] * column[e];
        }
    }
    Ok((next, flux))
}
\n/// Evolve dust/pebbles on the gas solver's exact polar mesh.
pub fn evolve_circumplanetary_dust_2d(input:&CircumplanetaryDust2DInput)->Result<CircumplanetaryDust2DResult,String>{
    if input.id.trim().is_empty(){return Err("Dust transport id must not be empty.".into());}
    if !input.mean_molecular_weight.is_finite()||input.mean_molecular_weight<=0.0{return Err("meanMolecularWeight must be positive.".into());}
    if !input.turbulent_schmidt_number.is_finite()||input.turbulent_schmidt_number<=0.0{return Err("turbulentSchmidtNumber must be positive.".into());}
    if !input.duration_seconds.is_finite()||input.duration_seconds<=0.0{return Err("durationSeconds must be positive.".into());}
    let gas=&input.gas; let nr=gas.radial_cells; let np=gas.azimuthal_cells; let n=nr.saturating_mul(np);
    if nr<2||np<4||n>MAX_CELLS||gas.radial_edges_m.len()!=nr+1||gas.gas_surface_density_kg_m2.len()!=n||gas.viscosity_m2_s.len()!=n||gas.azimuthal_angular_velocity_rad_s.len()!=n{return Err("Gas state has inconsistent or unsupported 2D grid dimensions.".into());}
    if input.temperature_k.len()!=n||input.initial_dust_surface_density_kg_m2.len()!=n||input.stokes_number.len()!=n{return Err("Temperature, dust density and Stokes arrays must match the gas grid.".into());}
    for (i,&x) in input.temperature_k.iter().enumerate(){if !x.is_finite()||x<=0.0{return Err(format!("temperatureK[{i}] must be positive."));}}
    for (i,&x) in input.initial_dust_surface_density_kg_m2.iter().enumerate(){if !finite_nonnegative(x){return Err(format!("dustSurfaceDensity[{i}] must be finite and non-negative."));}}
    for (i,&x) in input.stokes_number.iter().enumerate(){if !finite_nonnegative(x)||x>1.0e4{return Err(format!("stokesNumber[{i}] must be within [0,1e4]."));}}
    for i in 0..=nr{if !gas.radial_edges_m[i].is_finite()||gas.radial_edges_m[i]<=0.0||(i>0&&gas.radial_edges_m[i]<=gas.radial_edges_m[i-1]){return Err("Gas radial edges must be positive and strictly increasing.".into());}}
    for i in 0..n{if !finite_nonnegative(gas.gas_surface_density_kg_m2[i])||!finite_nonnegative(gas.viscosity_m2_s[i])||!gas.azimuthal_angular_velocity_rad_s[i].is_finite()||gas.azimuthal_angular_velocity_rad_s[i]<=0.0{return Err(format!("Invalid gas state at cell {i}."));}}
    let max_steps=input.maximum_time_steps.unwrap_or(500_000);if max_steps==0||max_steps>MAX_STEPS{return Err(format!("maximumTimeSteps must be 1..={MAX_STEPS}."));}
    let dp=2.0*std::f64::consts::PI/np as f64;
    let radii:Vec<f64>=(0..nr).map(|r|0.5*(gas.radial_edges_m[r]+gas.radial_edges_m[r+1])).collect();
    let mut dust=input.initial_dust_surface_density_kg_m2.clone();
    let initial=mass(&gas.radial_edges_m,np,&dust);
    if initial<=0.0{return Err("Initial dust mass must be positive.".into());}
    let mut vr=vec![0.0;n];let mut vp=vec![0.0;n];let mut diff=vec![0.0;n];
    let maximum_gas_column = gas.gas_surface_density_kg_m2.iter().copied().fold(0.0_f64, f64::max);
    // Below this relative floor the continuum gas-drag closure is no longer reliable.
    let gas_density_floor = maximum_gas_column.max(1.0e-30) * 1.0e-12;
    for r in 0..nr{for p in 0..np{let k=r*np+p;let sig=gas.gas_surface_density_kg_m2[k];if sig<=gas_density_floor{continue;}
        let cs2=KB*input.temperature_k[k]/(input.mean_molecular_weight*MP);let sound_speed=cs2.sqrt();let vk=radii[r]*gas.azimuthal_angular_velocity_rad_s[k];
        let st=input.stokes_number[k];let st2=st*st;let denom=1.0+st2;
        let left=if r==0{k}else{(r-1)*np+p};let right=if r+1==nr{k}else{(r+1)*np+p};
        let ql=gas.gas_surface_density_kg_m2[left]*gas.viscosity_m2_s[left]*radii[r.saturating_sub(1)].sqrt();
        let qr=gas.gas_surface_density_kg_m2[right]*gas.viscosity_m2_s[right]*radii[(r+1).min(nr-1)].sqrt();
        let dr=if r==0{radii[1]-radii[0]}else if r+1==nr{radii[nr-1]-radii[nr-2]}else{radii[r+1]-radii[r-1]};
        // При почти исчерпанном газе восстановленная скорость формально растёт
        // как 1/Sigma_g. Ограничиваем её субзвуковым пределом; нечисловое
        // значение означает отсутствие надёжной газовой скорости в этой ячейке.
        let raw_gas_vr=if r==0||r+1==nr{0.0}else{-3.0*(qr-ql)/(dr*sig*radii[r].sqrt())};
        let gas_vr=if raw_gas_vr.is_finite(){raw_gas_vr.clamp(-sound_speed,sound_speed)}else{0.0};
        let pl=gas.gas_surface_density_kg_m2[left]*KB*input.temperature_k[left]/(input.mean_molecular_weight*MP);
        let pr=gas.gas_surface_density_kg_m2[right]*KB*input.temperature_k[right]/(input.mean_molecular_weight*MP);
        let log_span = if r==0||r+1==nr { 0.0 } else { radii[r+1].ln()-radii[r-1].ln() };
        let dlnp=if r==0||r+1==nr||pl<=0.0||pr<=0.0||!pl.is_finite()||!pr.is_finite()||!log_span.is_finite()||log_span<=0.0 {0.0}else{(pr.ln()-pl.ln())/log_span};
        let eta_raw=-0.5*(cs2/(vk*vk))*dlnp;
        let eta=if eta_raw.is_finite(){eta_raw.clamp(-0.5,0.5)}else{0.0};
        let drift=-2.0*eta*vk*st/denom;
        let radial_velocity=gas_vr/denom+drift;
        let azimuthal_velocity=vk-eta*vk/denom-0.5*st*gas_vr/denom;
        vr[k]=if radial_velocity.is_finite(){radial_velocity}else{0.0};
        vp[k]=if azimuthal_velocity.is_finite(){azimuthal_velocity}else{vk};
        let diffusivity=gas.viscosity_m2_s[k]/(input.turbulent_schmidt_number*denom);
        diff[k]=if diffusivity.is_finite()&&diffusivity>=0.0{diffusivity}else{0.0};
    }}
    let axisymmetric=(0..nr).all(|r|{
        let base=r*np;
        (1..np).all(|p|{
            let k=base+p;
            let close=|a:f64,b:f64|(a-b).abs()<=1.0e-12*a.abs().max(b.abs()).max(1.0);
            close(gas.gas_surface_density_kg_m2[k],gas.gas_surface_density_kg_m2[base])
                && close(gas.viscosity_m2_s[k],gas.viscosity_m2_s[base])
                && close(gas.azimuthal_angular_velocity_rad_s[k],gas.azimuthal_angular_velocity_rad_s[base])
                && close(input.temperature_k[k],input.temperature_k[base])
                && close(dust[k],dust[base])
                && close(input.stokes_number[k],input.stokes_number[base])
        })
    });
    let mut elapsed=0.0;let mut steps=0usize;let mut maxvr:f64=0.0;let mut maxd:f64=0.0;let mut inward=0.0;
    let mut fr=vec![0.0;(nr+1)*np];let mut fp=vec![0.0;n];
    while elapsed<input.duration_seconds{if steps>=max_steps{return Err(format!("Dust transport exceeded maximumTimeSteps={max_steps}."));}
        let mut dt=input.duration_seconds-elapsed;
        if !axisymmetric {
            for r in 0..nr {
                let dr = gas.radial_edges_m[r + 1] - gas.radial_edges_m[r];
                for p in 0..np {
                    let k = r * np + p;
                    let radial = vr[k].abs();
                    let az = vp[k].abs();
                    if radial > 0.0 { dt = dt.min(0.35 * dr / radial); }
                    if az > 0.0 { dt = dt.min(0.35 * radii[r] * dp / az); }
                    let d = diff[k];
                    if d > 0.0 {
                        dt = dt.min(0.18 / (d * (1.0 / (dr * dr) + 1.0 / (radii[r] * dp).powi(2))));
                    }
                }
            }
        }
        if !dt.is_finite()||dt<=0.0{return Err("Invalid dust-transport timestep.".into());}
        fr.fill(0.0);fp.fill(0.0);
        if !axisymmetric {
            // Non-axisymmetric transport remains explicit and conservative.
            for e in 1..nr {
                let re = gas.radial_edges_m[e];
                for p in 0..np {
                    let kl = (e - 1) * np + p;
                    let kr = e * np + p;
                    let dr = radii[e] - radii[e - 1];
                    let vf = 0.5 * (vr[kl] + vr[kr]);
                    let adv = if vf >= 0.0 { vf * dust[kl] } else { vf * dust[kr] };
                    let gl = gas.gas_surface_density_kg_m2[kl];
                    let gr = gas.gas_surface_density_kg_m2[kr];
                    let ratio_l = if gl > gas_density_floor { dust[kl] / gl } else { 0.0 };
                    let ratio_r = if gr > gas_density_floor { dust[kr] / gr } else { 0.0 };
                    let df = if gl > gas_density_floor && gr > gas_density_floor {
                        -0.5 * (diff[kl] * gl + diff[kr] * gr) * (ratio_r - ratio_l) / dr
                    } else { 0.0 };
                    fr[e * np + p] = (adv + df) * re * dp;
                }
            }
            for r in 0..nr {
                let dr = gas.radial_edges_m[r + 1] - gas.radial_edges_m[r];
                for p in 0..np {
                    let k = r * np + p;
                    let next = r * np + (p + 1) % np;
                    let vf = vp[k];
                    let adv = if vf >= 0.0 { vf * dust[k] } else { vf * dust[next] };
                    let g0 = gas.gas_surface_density_kg_m2[k];
                    let g1 = gas.gas_surface_density_kg_m2[next];
                    let ratio0 = if g0 > gas_density_floor { dust[k] / g0 } else { 0.0 };
                    let ratio1 = if g1 > gas_density_floor { dust[next] / g1 } else { 0.0 };
                    let df = if g0 > gas_density_floor && g1 > gas_density_floor {
                        -0.5 * (diff[k] * g0 + diff[next] * g1) * (ratio1 - ratio0) / (radii[r] * dp)
                    } else { 0.0 };
                    fp[k] = (adv + df) * dr;
                }
            }
        }
        if let Some(index) = fr.iter().position(|value| !value.is_finite()) {
            return Err(format!("Non-finite radial dust flux at face {index}; gasSigma={}, dustSigma={}, vr={}.",
                gas.gas_surface_density_kg_m2[index.min(n-1)],
                dust[index.min(n-1)], vr[index.min(n-1)]));
        }
        if let Some(index) = fp.iter().position(|value| !value.is_finite()) {
            return Err(format!("Non-finite azimuthal dust flux at cell {index}; gasSigma={}, dustSigma={}, vp={}, diffusivity={}.",
                gas.gas_surface_density_kg_m2[index], dust[index], vp[index], diff[index]));
        }
        // Дополнительный positivity-CFL рассчитывается непосредственно по
        // чистому изменению массы каждой ячейки после сборки всех граней.
        // Потоки не пересчитываются при уменьшении dt: они зависят только от
        // текущего состояния, поэтому схема остаётся консервативной.
        if !axisymmetric {
            for r in 0..nr {
                let cell_area = area(gas.radial_edges_m[r], gas.radial_edges_m[r + 1], dp);
                for p in 0..np {
                    let k = r * np + p;
                    let change = fr[r * np + p] - fr[(r + 1) * np + p]
                        + fp[r * np + (p + np - 1) % np] - fp[k];
                    if change < 0.0 {
                        let available = dust[k] * cell_area;
                        if available > 0.0 { dt = dt.min(0.9 * available / -change); }
                    }
                }
            }
        }
        if !dt.is_finite() || dt <= 0.0 {
            return Err("Positivity-limited dust timestep collapsed to zero.".into());
        }
        let mut next = if axisymmetric {
            let (implicit_state, implicit_flux) = implicit_axisymmetric_radial_step(
                &gas.radial_edges_m, &gas.gas_surface_density_kg_m2, &vr, &diff,
                &dust, nr, np, dp, gas_density_floor, dt,
            )?;
            fr = implicit_flux;
            implicit_state
        } else {
            let mut state = dust.clone();
            for r in 0..nr {
                let a = area(gas.radial_edges_m[r], gas.radial_edges_m[r + 1], dp);
                for p in 0..np {
                    let k = r * np + p;
                    let change = fr[r * np + p] - fr[(r + 1) * np + p]
                        + fp[r * np + (p + np - 1) % np] - fp[k];
                    let m = dust[k] * a + dt * change;
                    if !m.is_finite() || m < -initial * 1.0e-12 {
                        return Err(format!("Dust finite-volume update became negative at ({r},{p}): mass={m:.6e} kg, dt={dt:.6e} s, netRate={change:.6e} kg/s, available={:.6e} kg.", dust[k] * a));
                    }
                    state[k] = m.max(0.0) / a;
                }
            }
            state
        };
        inward+=dt*(0..np).map(|p|(-fr[np+p]).max(0.0)).sum::<f64>();dust=next;elapsed+=dt;steps+=1;
    }
    let final_mass=mass(&gas.radial_edges_m,np,&dust);let residual=initial-final_mass;
    if residual.abs()/initial>1.0e-8{return Err(format!("Dust mass ledger residual {:.6e}.",residual/initial));}
    for k in 0..n{maxvr=maxvr.max(vr[k].abs());maxd=maxd.max(diff[k]);}
    Ok(CircumplanetaryDust2DResult{id:input.id.clone(),radial_cells:nr,azimuthal_cells:np,initial_dust_mass_kg:initial,final_dust_mass_kg:final_mass,accreted_by_satellites_kg:0.0,mass_conservation_error_kg:residual,integrated_inward_drift_mass_kg:inward,maximum_radial_drift_speed_m_s:maxvr,maximum_diffusivity_m2_s:maxd,completed_steps:steps,elapsed_time_seconds:elapsed,dust_surface_density_kg_m2:dust,radial_drift_velocity_m_s:vr,azimuthal_velocity_m_s:vp,turbulent_diffusivity_m2_s:diff,status:"evolved".into(),caveats:vec!["Gas radial velocity is reconstructed from the thin-disk viscous mass-flux relation; the gas solver does not yet export a full 2D velocity field.".into(),"Pressure support uses vertically integrated P=Sigma_g*c_s^2 and a local radial logarithmic gradient; shocks, dust feedback on gas, coagulation, fragmentation, vertical settling and particle self-gravity are not included.".into(),"Radial boundaries are closed; no dust loss or supply is assumed. Integrated inward drift is a diagnostic of inward-moving flux, not a sink or accreted mass.".into(),"Dust transport is followed by the satellite lifecycle's conservative solid-capture sink; the result reports any mass transferred from this dust reservoir to embryos.".into()]})
}

#[cfg(test)]
mod tests{
 use super::*;
 fn fixture()->CircumplanetaryDust2DInput{
  let nr=8;let np=8;let edges:Vec<f64>=(0..=nr).map(|i|1.5e8+i as f64*1.0e7).collect();let n=nr*np;
  let gas=CircumplanetaryHydro2DResult{id:"gas".into(),radial_cells:nr,azimuthal_cells:np,initial_gas_mass_kg:1.0,final_gas_mass_kg:1.0,accreted_by_planet_kg:0.0,photoevaporated_mass_kg:0.0,mass_conservation_error_kg:0.0,accretion_history:vec![],completed_steps:1,elapsed_time_seconds:1.0,radial_edges_m:edges,gas_surface_density_kg_m2:vec![1000.0;n],viscosity_m2_s:vec![1.0e5;n],azimuthal_angular_velocity_rad_s:vec![((6.67430e-11*1.898e27)/(1.55e8_f64.powi(3))).sqrt();n],maximum_timestep_seconds:1.0,status:"evolved".into(),caveats:vec![]};
  CircumplanetaryDust2DInput{id:"dust-test".into(),gas,temperature_k:vec![150.0;n],mean_molecular_weight:2.34,initial_dust_surface_density_kg_m2:vec![10.0;n],stokes_number:vec![0.1;n],turbulent_schmidt_number:1.0,duration_seconds:100.0,maximum_time_steps:Some(10000)}
 }
 #[test]fn dust_transport_closes_mass_ledger_and_returns_velocity_fields(){let x=fixture();let y=evolve_circumplanetary_dust_2d(&x).unwrap();assert!(y.final_dust_mass_kg>0.0);assert!(y.mass_conservation_error_kg.abs()/y.initial_dust_mass_kg<1e-8);assert_eq!(y.dust_surface_density_kg_m2.len(),64);assert!(y.radial_drift_velocity_m_s.iter().all(|v|v.is_finite()));}
 #[test]fn axisymmetric_dust_transport_uses_radial_timestep_not_orbital_period(){
  let mut x=fixture();x.duration_seconds=1.0e7;x.maximum_time_steps=Some(1000);
  let y=evolve_circumplanetary_dust_2d(&x).unwrap();
  assert!(y.completed_steps<1000);
  assert!(y.mass_conservation_error_kg.abs()/y.initial_dust_mass_kg<1e-8);
 }
 #[test]fn depleted_inner_gas_cell_cannot_make_explicit_dust_update_negative(){
  let mut x=fixture();
  let nr=x.gas.radial_cells;let np=x.gas.azimuthal_cells;
  for p in 0..np{x.gas.gas_surface_density_kg_m2[p]=1.0e-12;}
  x.duration_seconds=1.0e6;
  x.maximum_time_steps=Some(200_000);
  let y=evolve_circumplanetary_dust_2d(&x).unwrap();
  assert!(y.dust_surface_density_kg_m2.iter().all(|v|v.is_finite()&&*v>=0.0));
  assert!(y.mass_conservation_error_kg.abs()/y.initial_dust_mass_kg<1.0e-8);
  assert!(y.completed_steps>0&&y.completed_steps<=200_000);
  let _=(nr,np);
 }
 #[test]fn extremely_depleted_gas_uses_drag_free_cells_without_nonfinite_fluxes(){
  let mut x=fixture();
  let np=x.gas.azimuthal_cells;
  for p in 0..np{x.gas.gas_surface_density_kg_m2[p]=1.0e-200;}
  let y=evolve_circumplanetary_dust_2d(&x).unwrap();
  assert!(y.radial_drift_velocity_m_s.iter().all(|v|v.is_finite()));
  assert!(y.azimuthal_velocity_m_s.iter().all(|v|v.is_finite()));
  assert!(y.turbulent_diffusivity_m2_s.iter().all(|v|v.is_finite()&&*v>=0.0));
  assert!(y.dust_surface_density_kg_m2.iter().all(|v|v.is_finite()&&*v>=0.0));
 }
 #[test]fn near_vacuum_gas_velocity_reconstruction_stays_finite_and_subsonic(){
  let mut x=fixture();
  let np=x.gas.azimuthal_cells;
  for p in 0..np{x.gas.gas_surface_density_kg_m2[p]=1.0e-200;}
  let y=evolve_circumplanetary_dust_2d(&x).unwrap();
  assert!(y.radial_drift_velocity_m_s.iter().all(|v|v.is_finite()));
  assert!(y.azimuthal_velocity_m_s.iter().all(|v|v.is_finite()));
  assert!(y.dust_surface_density_kg_m2.iter().all(|v|v.is_finite()&&*v>=0.0));
  assert!(y.mass_conservation_error_kg.abs()/y.initial_dust_mass_kg<1.0e-8);
 }

 #[test]
 fn axisymmetric_implicit_radial_transport_handles_long_drift_and_diffusion_intervals() {
  let mut x = fixture();
  x.duration_seconds = 1.0e12;
  x.maximum_time_steps = Some(1000);
  let y = evolve_circumplanetary_dust_2d(&x).unwrap();
  assert!(y.completed_steps < 1000);
  assert!(y.dust_surface_density_kg_m2.iter().all(|v| v.is_finite() && *v >= 0.0));
  assert!(y.mass_conservation_error_kg.abs() / y.initial_dust_mass_kg < 1.0e-8);
  assert!(y.final_dust_mass_kg > 0.0);
 }
 #[test]fn gasless_dust_remains_mass_conservative_without_drag_or_diffusion(){
  let mut x=fixture();
  x.gas.gas_surface_density_kg_m2.fill(0.0);
  x.gas.viscosity_m2_s.fill(0.0);
  let y=evolve_circumplanetary_dust_2d(&x).unwrap();
  assert_eq!(y.initial_dust_mass_kg,y.final_dust_mass_kg);
  assert_eq!(y.mass_conservation_error_kg,0.0);
  assert!(y.radial_drift_velocity_m_s.iter().all(|v|*v==0.0));
  assert!(y.turbulent_diffusivity_m2_s.iter().all(|v|*v==0.0));
  assert!(y.dust_surface_density_kg_m2.iter().all(|v|*v==10.0));
 }
 #[test]fn rejects_stokes_or_grid_shape_mismatch(){let mut x=fixture();x.stokes_number.pop();assert!(evolve_circumplanetary_dust_2d(&x).unwrap_err().contains("must match"));let mut x=fixture();x.stokes_number[0]=-1.0;assert!(evolve_circumplanetary_dust_2d(&x).unwrap_err().contains("stokesNumber"));}
}
