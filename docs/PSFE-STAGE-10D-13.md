# PSFE Stage 10D-13 — collective migration and persistent resonances

## Motivation

Stage 10D-12 coupled migration to the live gas disk, but advanced each embryo independently. That prevented convergent migration from capturing neighboring planets into resonances during the disk lifetime. The one-body calls also used one scalar gas fraction per body rather than a single collective migration step with a live radial gas profile.

## Changes

- Migration now advances all embryos together once per disk/planet coupling interval.
- The migration kernel accepts a radial gas-fraction callback, so every body samples the live gas inventory at its current radius on each migration substep.
- First-order resonance locks are explicit migration state and are carried between consecutive coupling intervals.
- Captures retain their absolute disk-clock timestamp; active locks and captures are written into the formation archive and calibration trace.
- The formation engine now passes each embryo's eccentricity and inclination into the collective migration step.
- Orbital angular-momentum changes are accumulated from the collective system step rather than summing independent one-body calls.

## Numerical scope

This remains a secular, operator-split migration model. Resonant-angle phase integration, eccentricity excitation/damping, disk back-reaction from gaps and hydrodynamic torque exchange are not solved. Resonance projection conserves the pair's orbital angular momentum to numerical tolerance within each migration interval.

## Validation

Regression coverage checks radius-dependent gas depletion, persistent resonance locks across calls, absolute capture times, and collective migration history. Full CI, Pages deployment and the Solar calibration matrix are run for this commit.

## Calibration result

The collective live-disk migration matrix completed successfully. The shared-throughput case at 0.0200 solar masses forms eight bodies and scores 26.2865/100 (the 0.0225 solar-mass case scores 25.8569). This is below the 28.3337 score from the previous per-body migration step because collective migration changes the final orbital distribution; the 9 AU embryo remains near 8.92 AU instead of crossing the disk to an unrelated inner trap. The local-annulus 0.0200 solar-mass case scores 27.8445, but captures 257.35 Earth masses of gas against a 156.72 Earth-mass reference throughput; local-annulus mode is not subject to the shared global-flow limiter, so this is not interpreted as a global mass-conservation failure.

The completed calibration trace records three persistent 2:1 resonance locks: embryos 097/106, 037/050 and 073/084. Their capture timestamps use the absolute disk clock and each lock persists through the remaining coupling intervals.

Stage 10D-14 also preserves the three persistent 2:1 resonant pairs in the Solar calibration history: embryos 097/106, 073/084 and 037/050.
