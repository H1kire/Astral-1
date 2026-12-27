# PSFE Stage 10D-12 — couple orbital migration to the live disk clock

## Finding

Before this stage, the formation orchestrator evolved pebbles and H/He envelopes during the disk lifetime, but invoked orbital migration only after explicitly dispersing the gas. That final migration call used a zero gas fraction, so the Solar formation run did not actually migrate planets under nebular torques.

## Changes

- Added an operator-split orbital migration update to each disk/planet coupling interval.
- Each embryo samples the live gas surface density in its current annulus; the local gas fraction scales Type-I/Type-II migration torques.
- Migration uses the current core plus captured-envelope mass and the current semimajor axis.
- Updated orbital radii are fed into the next interval's pebble feeding-zone, gas-supply and migration calculations.
- The Solar formation preset enables migration and maps the configured pressure maxima to migration traps.
- The final archive retains per-body starting/final orbits, signed migration distance, local gas fraction and a time history.

## Numerical scope

This is deterministic operator splitting, not a simultaneous hydrodynamic solver. Migration is advanced in four substeps per coupling interval. Resonant locking, migration-induced gap feedback, eccentricity excitation and the torque response to the evolving non-axisymmetric disk remain outside this stage. The separate post-dispersal pass has zero gas torque and therefore does not add artificial migration.

## Validation

Regression tests verify inward migration in a live gas disk, updated orbital radii across coupling intervals, disabled-mode stationarity, and unchanged gas/dust mass conservation. Solar calibration and benchmark results are recorded by the CI run for this commit.

## Calibration correction

The first coupled run exposed inward drift that overwhelmed the configured pressure maxima. The live-disk trap mapping now uses a restoring strength floor of 4 (bounded at 8), so the prescribed pressure maxima can counter the inward Type-I torque instead of merely perturbing it. The shared-throughput regression explicitly uses a 1% flow fraction so it tests the global budget invariant independently of the changed orbital trajectories.

The calibration trace identified a specific remaining migration failure: a gap-opening giant could cross a pressure maximum because the Type-II trap response was attenuated to 25% of the Type-I restoring response. The Type-II trap response is now 75%, and a dedicated regression verifies that a massive gap-opening body can be halted by a nearby pressure maximum. This is a targeted correction to the migration regime transition, not a manual orbit assignment.
