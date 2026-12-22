# PSFE Stage 10D.32 — Deterministic solar-analog seed ensemble

## Goal

Test whether the Solar System-like architecture is a possible outcome of the current disk physics across deterministic turbulent-pressure-bump realizations, rather than tuning one fortunate random seed or hardcoding the eight planets.

## Controlled ensemble

Eight deterministic seeds are tested with identical physical parameters:

- solar-mass G-class star;
- 0.02 solar-mass protoplanetary disk;
- minimum embryo seed mass 4e23 kg (the most promising value in 10D.31);
- 8 mutual-Hill-radius seed spacing;
- shared-throughput gas supply with 0.25 global flow budget;
- identical pebble-transport and runaway-accretion settings.

Only the deterministic seed changes. It changes the reproducible zonal-flow pressure-bump realization and orbital phases, allowing the ensemble to measure the model's sensitivity to disk structure without changing physical parameters.

## Measurements

Each realization records the seed radial distribution, seed masses, total and major planet counts, terrestrial/giant counts, exact Earth-like candidate count, per-body core and gas-envelope masses, gas-flow conservation, merger/collision/ejection diagnostics, final masses/orbits/eccentricities/inclinations/radii, and per-parameter Solar System benchmark errors.

The acceptance target is unchanged: exactly eight planets, exactly one Earth-like candidate, and parameter errors within the 5–10% calibration band for scale quantities. Eccentricity and inclination use explicit absolute tolerances.

## Interpretation

A realization with eight major planets but additional minor bodies is not an exact eight-planet match. A realization with one Earth-like candidate but poor masses or orbits is also not a calibrated Solar System. The ensemble is diagnostic and does not select, rewrite or promote a result into the default preset.

## Scope

PSFE formation/calibration tests and documentation only. No renderer, game scene, UI, Pages workflow, or main-branch changes.
