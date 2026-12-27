# PSFE — Stage 6A: gas-driven migration and resonance capture

Stage 6A evolves planetary semimajor axes under gas-disk torques and provides a bounded secular approximation for first-order mean-motion resonance capture. It remains deterministic, SI-based, renderer-independent and separate from the live Astral-1 N-body simulation.

## Type-I migration

For bodies that do not open a deep gap, the implementation uses a Tanaka-style migration timescale:

`tau_I = (M_star/M_p) (M_star/(Sigma_g a^2)) (H/a)^2 / (C Omega)`

where `C = max(0.5, 2.7 + 1.1 p)` and `p = -d ln(Sigma_g)/d ln(r)` is estimated from the Stage 1 gas profile. The orbit decays exponentially over each bounded timestep.

## Type-II migration and gap opening

The Crida gap parameter is evaluated from the disk aspect ratio, planet-to-star mass ratio and viscosity parameter:

`P = 0.75 H/R_H + 50 alpha (H/a)^2 / q`

A gap is considered open when `P < 1` (configurable). Type-II migration follows the local viscous timescale `a^2/nu`, multiplied by a planet-inertia slowdown when the planet mass exceeds the local disk mass scale `4 pi Sigma a^2`.

## Disk depletion

The migration model can apply an exponential gas-depletion factor with a configurable timescale. Migration slows as the gas surface density falls. This is a controlled coupling to the Stage 1 disk profile, not a direct time-varying coupling to the Stage 2 finite-volume snapshot yet.

## Resonance capture

The model checks adjacent, convergently migrating bodies for 2:1, 3:2, 4:3 and 5:4 period-ratio commensurabilities. Capture uses a configurable fractional window. After capture, the pair is projected onto the nominal semimajor-axis ratio while preserving the pair's approximate circular-orbit angular momentum at that projection step. The pair remains locked during subsequent secular migration updates.

This is not a phase-resolved resonant dynamics solver: it does not integrate resonant angles, libration amplitudes, eccentricity excitation or resonance escape. Those require orbital phase-space integration.

## Diagnostics and boundaries

The output contains each body's Type-I/Type-II regime, migration timescale/rate, gap parameter, a deterministic time history, resonance-capture events and a list of orbit-crossing / close-encounter candidates. The diagnostics deliberately do not invent scattering, collision or ejection outcomes.

**Still required to complete Stage 6:** phase-resolved gravitational scattering, direct orbit-crossing encounter integration, collision/merger outcomes during encounters and physically bounded ejection handling. These will be implemented as the next Stage 6 submodule before Stage 6 is declared complete.

## Validation

Tests cover inward Type-I migration, Type-II gap opening, gas depletion slowdown, first-order resonance capture, angular-momentum preservation during resonance projection, encounter diagnostics, determinism and input bounds. Run `npm run check` for type-checking, Vitest and production build.
