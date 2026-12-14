# PSFE — Stage 10D-7: viscous alpha calibration

## Motivation

The Solar calibration currently uses alpha viscosity 1e-4, a disk lifetime of 2 million years and a 0.02-solar-mass disk. The shared-flow limiter correctly prevents planetary sinks from multiplying the same inward gas stream, but the resulting integrated gas supply may be too small to build the Solar System's giant-planet envelopes.

A low alpha can imply a long viscous transport timescale. The engine therefore measures alpha as a physical disk parameter rather than compensating by arbitrarily increasing envelope ceilings.

## Controlled sweep

Three end-to-end runs use the same:

- 0.02-solar-mass initial disk.
- Stellar preset, metallicity, disk radii and characteristic radius.
- Pressure-bump structure and amplitudes.
- Formation scenario, endpoint age, and deterministic seed.
- Pebble Stokes cap 0.01 and shared gas-flow fraction 1.0.

Only alpha viscosity changes: 1e-4, 3e-4 and 1e-3.

## Recorded diagnostics

For every run CI records:

- Planet count and benchmark tolerance score.
- Total captured envelope gas and integrated shared-flow budget.
- Residual disk gas at the end of the coupled disk interval.
- Per-planet total mass, semimajor axis, solid core mass and captured envelope mass.

The shared gas-flow conservation assertion remains active.

## Interpretation

A higher alpha is not automatically better. It changes disk diffusion, stellar accretion, photoevaporation competition, dust drift and the gas supply available to embryos. The selected calibration must be judged by the complete system architecture and mass distribution, not by giant-planet mass alone.

The benchmark score remains an engineering tolerance score, not a scientific truth percentage. This sweep is exploratory and does not yet constitute independent validation against observed protoplanetary-disk populations.

## Verification

The three-case sweep is a separate bounded CI test. Model version is psfe-10d.7.
