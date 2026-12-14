# PSFE — Stage 10D-6: disk-mass and shared gas-flow calibration matrix

## Purpose

Stage 10D-5 removed duplicate counting of the inward viscous gas stream. This stage measures how the remaining gas budget interacts with the initial disk mass. The two parameters are coupled: changing disk mass changes both the solid reservoir and viscous supply, while changing the global flow fraction changes envelope growth and subsequent orbital migration.

## Matrix

The end-to-end Solar calibration now runs nine deterministic configurations:

- Initial disk masses: 0.0175, 0.0200 and 0.0225 solar masses.
- Shared gas-flow budget fractions: 0.25, 0.50 and 1.00.
- Pebble transport Stokes cap remains fixed at 0.01.
- Stellar preset, disk structure, pressure-bump radii/widths, scenario, endpoint and seed remain fixed across the matrix.

Each result records:

- Planet count and Solar System benchmark tolerance score.
- Total captured envelope gas and the shared flow budget.
- For each final planet: total mass, semimajor axis, solid core mass, captured envelope mass and final gap-supply reduction factor.

The test also asserts that total captured gas never exceeds its integrated shared-flow budget.

## Interpretation

This is a calibration sweep, not an independent proof that any one parameter set is astrophysically correct. The highest engineering score is a candidate for further physical validation, not a scientifically validated best-fit Solar System. Planetary masses and orbital architecture must be reviewed alongside the aggregate score.

## Verification

The complete matrix runs as part of the CI suite. The model version is psfe-10d.6; the archived seed and configuration preserve reproducibility.


## CI runtime adjustment

The calibration matrix retains three disk masses and three shared-flow fractions (nine end-to-end runs). Planet-level output is emitted as compact numeric tuples to keep CI worker communication bounded while preserving mass, orbit, core, envelope and gap diagnostics. The matrix test timeout is 180 seconds to accommodate all deterministic runs on hosted CI runners.
