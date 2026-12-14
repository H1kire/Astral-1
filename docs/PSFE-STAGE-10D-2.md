# PSFE — Stage 10D-2: concurrent pebble and gas growth

## Purpose

Remove the artificial time ordering in which embryos first accreted their entire remaining pebble budget and then received a second full disk lifetime for gas capture. Solid-core growth and nebular envelope growth now share one disk clock.

## Coupled interval

For each bounded disk-coupling interval:

1. Advance viscous gas transport, dust drift/diffusion, heating and photoevaporation exactly once.
2. Build pebble demands for every embryo from the same live dust snapshot.
3. Allocate all pebble demands simultaneously through the conservative annular dust sink; embryos in overlapping feeding zones share each cell's finite inventory.
4. Update each embryo's core mass and pebble-isolation diagnostics.
5. Recalculate the envelope ceiling, Kelvin–Helmholtz contraction timescale and gap parameter from the updated core-plus-envelope mass.
6. Build gas demands and allocate them simultaneously from the live gas disk.
7. Continue to the next interval.

The KH timescale scales with core mass to the inverse third power, with a bounded minimum. The envelope ceiling scales with the current core mass. This lets the model represent a core that becomes capable of rapid envelope growth only after it has grown sufficiently, while not granting a late-growing outer core the entire disk lifetime at its final mass.

## Mass accounting

The existing live dust ledger includes star accretion, photoevaporation, transfer into planetesimals and pebble capture by embryos. The live gas ledger includes star accretion, photoevaporation and envelope capture. Both are checked independently after the coupled run.

## Diagnostics

Per embryo the coupling result reports:
- initial and final core mass;
- captured pebble mass;
- pebble-isolation mass and representative Stokes number;
- final pebble accretion rate;
- captured envelope mass;
- final gap-depth factor and Machida/disk-supply rate limits.

The end-to-end Solar calibration records both pebble and gas growth by embryo, plus the final benchmark score.

## Approximation boundaries

- Pebble accretion and drift use the representative per-annulus Stokes profile from Stage 3, not a full evolving particle-size distribution.
- The pebble-isolation mass uses a bounded empirical fit with the smooth background disk pressure gradient.
- Pebble and gas sinks are evaluated sequentially within each timestep, though they share the same interval and disk clock.
- The disk is not solved with multi-fluid hydrodynamics; gap streams, pebble backreaction, circumplanetary disks and envelope recycling remain unresolved.
- Embryo migration is still applied after this coupled disk-growth interval, not continuously during pebble/gas capture.

## Verification

Tests verify that pebble and gas capture both occur within the same interval loop, core mass updates before gas demand, finite dust/gas inventories are respected, and both mass ledgers close. The Solar calibration reports the resulting planetary masses without injecting reference planets.
