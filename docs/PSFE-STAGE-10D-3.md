# PSFE — Stage 10D-3: grown-pebble radial drift

## Purpose

Stage 3 computes a representative Stokes number in every annulus. Previously, the remaining disk evolution continued using the original single Stokes number from the initial disk preset. That left the pebble reservoir drifting at the wrong rate during core growth.

## Implementation

- Disk evolution stores a validated per-annulus Stokes profile.
- Stage 3's grown Stokes profile is applied to the live disk before planetesimal conversion and the remaining disk-coupling interval.
- Dust radial velocity and turbulent diffusivity are recalculated from the local Stokes number at every disk substep.
- Dust transport continues through the same disk clock used by concurrent pebble and gas accretion.
- Snapshots expose the active Stokes profile and radial dust velocity for diagnostics.
- The finite live-dust mass ledger continues to include stellar accretion, photoevaporation, planetesimal transfer and planetary pebble capture.

## Why this matters

Pebbles are no longer a static local reservoir. Their radial drift and diffusion respond to the particle sizes produced by Stage 3, allowing solids to move between annuli while embryos compete for them. This should reduce artificial retention of large pebble inventories at distant radii and let inward-moving pebbles contribute to interior core growth.

## Approximation boundaries

- One representative Stokes number per annulus is still used; a full size distribution is not tracked.
- Dust backreaction on gas, streaming-instability feedback during the coupled interval and multi-fluid hydrodynamics remain unresolved.
- The drift profile is held at its Stage 3 representative value during the remaining disk lifetime; particle growth/fragmentation is not re-solved continuously.
- Planet migration is still applied after the disk-growth interval, not simultaneously with radial pebble transport.

## Verification

Tests compare different Stokes profiles under identical disk initial conditions, check that the live dust profile changes accordingly, and verify dust mass-ledger closure and input validation. The full Solar calibration measures the resulting core and envelope distribution.


## Bounded transport Stokes number

The production engine exposes maximumPebbleTransportStokesNumber (default 0.01). The Stage 3 growth output is retained for the planetesimal-formation calculation, while the live coupled pebble transport and capture use the same capped per-annulus profile. This keeps the explicit finite-volume solver bounded on desktop-class CPUs and prevents an unrepresentative high-Stokes tail from controlling the global timestep. The cap is configurable up to 1 and is recorded in the formation-engine configuration/options.
