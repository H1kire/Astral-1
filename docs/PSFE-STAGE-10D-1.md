# PSFE — Stage 10D-1: conservative pebble accretion and isolation

## Purpose

Connect the remaining live dust/pebble reservoir to embryo growth. This is intended to improve the distribution of solid-core masses before nebular gas capture, rather than moving pressure bumps solely to fit the Solar System.

## Solid-mass accounting

Stage 3 converts eligible dust into planetesimals using a one-million-year conversion timescale in the Solar calibration scenario, leaving a live pebble reservoir for subsequent embryo growth. Stage 10D-1 transfers the converted mass out of the live disk dust array into the planetesimal reservoir. The disk ledger distinguishes:
- dust accreted by the star;
- dust removed by photoevaporation;
- dust transferred into planetesimals;
- dust accreted by planetary embryos;
- dust remaining in the live disk.

The same solid mass can no longer remain simultaneously in the disk dust inventory and in the planetesimal/embryo reservoirs.

## Pebble accretion prescription

For each embryo and bounded interval:
- use the Stage 3 representative Stokes number at the embryo's annulus;
- calculate the gas scale height and settled pebble scale height;
- calculate the 2D Hill capture rate, then apply the 3D vertical-dilution factor when the Hill sphere is smaller than the pebble layer;
- distribute the requested pebble mass over a Gaussian-weighted feeding zone;
- let embryos sharing annuli compete for the finite dust inventory;
- stop pebble growth at a Bitsch-style pebble-isolation mass.

The isolation-mass fit uses the local aspect ratio, alpha viscosity and the smooth unperturbed disk pressure gradient. Synthetic pressure-trap slopes are deliberately excluded from the isolation-mass fit: they shape pebble concentration, but are not treated as the background pressure gradient used to calibrate the empirical fit. Alpha and the pressure-gradient correction are bounded to keep the fit within a controlled numerical domain.

## Coupling order

1. Evolve the disk through the initial solid-growth interval.
2. Convert a bounded fraction of dust into planetesimals and remove it from the live dust grid.
3. Seed embryos and grow them through planetesimal accretion.
4. Advance the disk once per coupling interval. In that same interval, let all embryos compete for live pebbles, update their core masses, then evaluate and apply their gas-envelope demands.
5. Pass the simultaneously grown solid cores and gas envelopes to atmospheric/interior processing, migration and N-body dynamics.

Stage 10D-2 replaces the sequential operator split with a shared disk clock. Pebble sinks and gas sinks use the same interval snapshot; pebble growth updates the core before that interval's gas demand is calculated.

## Approximation boundaries

- The model uses one representative Stokes number per annulus, not a full particle-size distribution.
- Pebble accretion uses an analytic 3D Hill-regime prescription, not resolved particle trajectories.
- The Stage 3 representative Stokes profile is now applied to the live disk transport during the remaining gas-disk lifetime, so radial pebble drift and diffusion continue while embryos accrete.
- The isolation-mass expression is a calibrated fit, not a universal hard boundary for every disk.
- Pebble and gas sinks are applied sequentially inside each bounded interval, not as a simultaneous multi-fluid hydrodynamic solve.
- Embryo migration during the pebble pass is not integrated.

## References

- Ndugu, Bitsch & Jurua (2021), *Probing the impact of varied migration and gas accretion rates for the formation of giant planets in the pebble accretion scenario*, MNRAS 501, 2017–2028. https://doi.org/10.1093/mnras/staa3629
- Bitsch et al. (2018), pebble-isolation-mass prescription used in the cited formation literature.
- Lambrechts & Johansen (2012), Hill-regime pebble accretion prescription.

## Verification

Tests cover non-zero accretion, finite annulus inventory, multi-embryo competition, pebble-isolation stopping and dust-ledger conservation. The global Solar calibration reports pebble mass captured by every embryo before gas capture.


## Stage 10D-2 update

The production formation engine now runs pebble capture and envelope growth in the same disk-coupling loop. The disk advances once per interval; pebble requests are allocated from the live dust grid, core masses and isolation limits are updated, and only then are gas-envelope requests allocated from the live gas grid. The standalone pebble pass remains as a focused kernel test, not the production chronology.
