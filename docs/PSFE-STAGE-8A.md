# PSFE — Stage 8A: satellite formation from circumplanetary disks

Stage 8A creates deterministic satellite seeds from a supplied circumplanetary solid disk. It is renderer-independent, uses SI units and does not alter Astral-1's existing display-only moon catalogue or live N-body model.

## Model

- Computes the parent planet's bulk density from mass and physical radius.
- Computes the parent Hill radius from the planet's stellar orbit and stellar mass.
- Uses 0.4 Hill radii as a first-order outer stability boundary for prograde satellites.
- Computes the fluid Roche limit using the parent and satellite bulk densities.
- Integrates solid mass in each annulus. Material inside the Roche limit is retained in a ring/debris reservoir; material outside the stable satellite region remains in the residual disk.
- Detects local maxima in stable-region annular solid mass and forms candidate moons from a configurable fraction of each candidate annulus.
- Ranks candidates deterministically and enforces mutual-Hill spacing and a maximum satellite count.
- Converts satellite mass to physical radius using the supplied bulk density and calculates the parent-relative Keplerian orbital period.
- Optionally applies a simple exponential inward-migration parameterization. A candidate crossing inside the Roche limit is returned to the ring reservoir.

## Mass ledger

`M_disk,initial = M_ring + M_satellites + M_disk,residual`

The input profile is treated as a piecewise-constant surface density in each annulus, so annular mass is `π Σ (r_outer² − r_inner²)`. The radial profile may extend beyond the stable satellite region; that mass remains in the residual reservoir rather than being silently discarded.

## Approximation boundaries

This is a deterministic oligarchic seed model, not a full circumplanetary hydrodynamics calculation. It does not resolve gas flow, vertical structure, dust coagulation, moonlet collisions, detailed torque formulae, parent eccentricity/oblateness or stellar perturbations. Candidate moons begin circular and coplanar. The Roche limit and 0.4-Hill boundary are first-order criteria; later stages will add impact origin, capture energetics, tidal evolution, rings and small-body reservoirs.

## Validation

Tests cover Hill/Roche limits, stable moon orbits, mass conservation, deterministic output, mutual-Hill spacing, inward migration into the Roche reservoir, radial-grid validation and bounded satellite counts. Run `npm run check` for strict TypeScript checking, all Vitest suites and production build.
