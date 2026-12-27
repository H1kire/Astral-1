//! Kelvin–Helmholtz-limited gas-envelope growth requests for planetary embryos.
//!
//! This pre-runaway closure estimates how much gas an embryo can bind during
//! the available disk phase. The radial disk solver remains responsible for
//! enforcing the actual local gas inventory and mass ledger.

use std::collections::HashSet;

use serde::Serialize;
use crate::planetary_atmosphere::{estimate_critical_core_mass_kg, pre_runaway_envelope_to_core_ratio};

const EARTH_MASS_KG: f64 = 5.9722e24;
const SECONDS_PER_YEAR: f64 = 365.25 * 24.0 * 60.0 * 60.0;

#[derive(Clone, Debug)]
pub struct GasAccretionEmbryoInput {
    pub id: String,
    pub orbital_radius_m: f64,
    pub core_mass_kg: f64,
}

#[derive(Clone, Debug)]
pub struct GasAccretionInput {
    pub embryos: Vec<GasAccretionEmbryoInput>,
    pub duration_seconds: f64,
    pub kelvin_helmholtz_normalization_seconds: f64,
    pub reference_core_mass_kg: f64,
    pub maximum_envelope_to_core_ratio: f64,
}

#[derive(Clone, Debug)]
pub struct GasAccretionRequest {
    pub id: String,
    pub orbital_radius_m: f64,
    pub core_mass_kg: f64,
    pub kelvin_helmholtz_timescale_seconds: f64,
    pub requested_gas_mass_kg: f64,
}

#[derive(Clone, Debug)]
pub struct GasAccretionPlan {
    pub requests: Vec<GasAccretionRequest>,
    pub caveats: Vec<String>,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccretedGasEmbryo {
    pub id: String,
    pub core_mass_kg: f64,
    pub initial_core_mass_kg: f64,
    pub final_core_mass_kg: f64,
    pub initial_envelope_mass_kg: f64,
    pub final_envelope_mass_kg: f64,
    pub mean_local_gas_inventory_kg: Option<f64>,
    pub mean_disk_temperature_k: Option<f64>,
    pub minimum_disk_temperature_k: Option<f64>,
    pub maximum_disk_temperature_k: Option<f64>,
    pub mean_shared_cell_gas_demand_kg: Option<f64>,
    pub mean_local_gas_supply_fraction: Option<f64>,
    pub kelvin_helmholtz_timescale_seconds: f64,
    pub requested_gas_mass_kg: f64,
    pub accreted_gas_mass_kg: f64,
    pub final_mass_kg: f64,
    pub envelope_to_core_ratio: f64,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GasAccretionSnapshot {
    pub requested_gas_mass_kg: f64,
    pub accreted_gas_mass_kg: f64,
    pub remaining_disk_gas_mass_kg: f64,
    pub embryos: Vec<AccretedGasEmbryo>,
    pub caveats: Vec<String>,
}

/// Estimate pre-runaway envelope growth using t_KH = t0 (Mcore/Mref)^-3.
/// Requests are subsequently capped against the actual gas in each disk cell.
pub fn plan_gas_accretion(input: &GasAccretionInput) -> Result<GasAccretionPlan, String> {
    if input.embryos.len() > 128 {
        return Err("Gas accretion supports at most 128 embryos.".into());
    }
    for (name, value) in [
        ("gas accretion duration", input.duration_seconds),
        ("Kelvin-Helmholtz normalization", input.kelvin_helmholtz_normalization_seconds),
        ("reference core mass", input.reference_core_mass_kg),
        ("maximum envelope-to-core ratio", input.maximum_envelope_to_core_ratio),
    ] {
        if !value.is_finite() || value <= 0.0 {
            return Err(format!("{name} must be finite and positive."));
        }
    }
    let mut ids = HashSet::new();
    let mut requests = Vec::with_capacity(input.embryos.len());
    for embryo in &input.embryos {
        if embryo.id.trim().is_empty() || !ids.insert(embryo.id.clone()) {
            return Err("Gas-accretion embryo IDs must be non-empty and unique.".into());
        }
        if !embryo.orbital_radius_m.is_finite() || embryo.orbital_radius_m <= 0.0 {
            return Err("Gas-accretion orbital radii must be finite and positive.".into());
        }
        if !embryo.core_mass_kg.is_finite() || embryo.core_mass_kg <= 0.0 {
            return Err("Gas-accretion core masses must be finite and positive.".into());
        }

        let mass_ratio = embryo.core_mass_kg / input.reference_core_mass_kg;
        let kelvin_helmholtz_timescale_seconds =
            input.kelvin_helmholtz_normalization_seconds / mass_ratio.powi(3);
        if !kelvin_helmholtz_timescale_seconds.is_finite()
            || kelvin_helmholtz_timescale_seconds <= 0.0
        {
            return Err("Kelvin-Helmholtz timescale is outside the supported numeric range.".into());
        }

        let growth_fraction =
            -(-input.duration_seconds / kelvin_helmholtz_timescale_seconds).exp_m1();
        let critical_core_mass = estimate_critical_core_mass_kg(150.0, 2.0);
        let effective_envelope_ratio = pre_runaway_envelope_to_core_ratio(
            embryo.core_mass_kg, critical_core_mass, input.maximum_envelope_to_core_ratio,
        );
        let requested_gas_mass_kg = (embryo.core_mass_kg * growth_fraction)
            .min(embryo.core_mass_kg * effective_envelope_ratio);
        if !requested_gas_mass_kg.is_finite() || requested_gas_mass_kg < 0.0 {
            return Err("Estimated gas-accretion request is invalid.".into());
        }

        requests.push(GasAccretionRequest {
            id: embryo.id.clone(),
            orbital_radius_m: embryo.orbital_radius_m,
            core_mass_kg: embryo.core_mass_kg,
            kelvin_helmholtz_timescale_seconds,
            requested_gas_mass_kg,
        });
    }

    Ok(GasAccretionPlan {
        requests,
        caveats: vec![
            "Envelope growth uses a Kelvin-Helmholtz power-law timescale with t_KH proportional to core mass^-3; its normalization is a calibration parameter, not a radiation-hydrodynamic solution.".into(),
            "Below the approximate critical core mass, the pre-runaway seed envelope budget is reduced quadratically with core mass; the configured ratio remains the crossover threshold for sufficiently massive cores. The later atmospheric-evolution stage may cross that threshold only when residual disk gas remains.".into(),
            "The radial disk solver caps each request against gas available in the embryo's local annulus; gas transport during this stage and non-local capture are not modeled.".into(),
        ],
    })
}

pub fn default_kelvin_helmholtz_normalization_seconds() -> f64 {
    1.0e9 * SECONDS_PER_YEAR
}

pub fn default_reference_core_mass_kg() -> f64 {
    EARTH_MASS_KG
}

pub fn default_maximum_envelope_to_core_ratio() -> f64 {
    0.1
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> GasAccretionInput {
        GasAccretionInput {
            embryos: vec![
                GasAccretionEmbryoInput {
                    id: "small-core".into(),
                    orbital_radius_m: 1.0e11,
                    core_mass_kg: EARTH_MASS_KG,
                },
                GasAccretionEmbryoInput {
                    id: "large-core".into(),
                    orbital_radius_m: 2.0e11,
                    core_mass_kg: 10.0 * EARTH_MASS_KG,
                },
            ],
            duration_seconds: 1.0e6 * SECONDS_PER_YEAR,
            kelvin_helmholtz_normalization_seconds: default_kelvin_helmholtz_normalization_seconds(),
            reference_core_mass_kg: default_reference_core_mass_kg(),
            maximum_envelope_to_core_ratio: default_maximum_envelope_to_core_ratio(),
        }
    }

    #[test]
    fn larger_cores_have_shorter_kelvin_helmholtz_timescales_and_grow_faster() {
        let plan = plan_gas_accretion(&input()).unwrap();
        assert!(plan.requests[1].kelvin_helmholtz_timescale_seconds
            < plan.requests[0].kelvin_helmholtz_timescale_seconds);
        assert!(plan.requests[1].requested_gas_mass_kg
            > plan.requests[0].requested_gas_mass_kg);
    }

    #[test]
    fn envelope_request_is_bounded_by_configured_core_mass_fraction() {
        let mut value = input();
        value.duration_seconds = 1.0e12 * SECONDS_PER_YEAR;
        let plan = plan_gas_accretion(&value).unwrap();
        for request in plan.requests {
            assert!(request.requested_gas_mass_kg
                <= request.core_mass_kg * value.maximum_envelope_to_core_ratio);
        }
    }

    #[test]
    fn empty_embryo_population_produces_no_gas_requests() {
        let mut value = input();
        value.embryos.clear();
        assert!(plan_gas_accretion(&value).unwrap().requests.is_empty());
    }

    #[test]
    fn invalid_and_duplicate_embryos_are_rejected() {
        let mut value = input();
        value.embryos[1].id = value.embryos[0].id.clone();
        assert!(plan_gas_accretion(&value).is_err());
        let mut value = input();
        value.embryos[0].core_mass_kg = 0.0;
        assert!(plan_gas_accretion(&value).is_err());
    }
}
