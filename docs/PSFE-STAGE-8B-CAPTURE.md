# PSFE — Stage 8B: dissipative gravitational capture

This module tests whether a passing body can become a stable satellite after an explicit energy-loss event. It does not assume that gravitational attraction alone creates a permanent capture.

## Capture calculation

The incoming hyperbolic specific orbital energy is:

`epsilon_i = v_infinity² / 2`

The supplied dissipated energy changes it to:

`epsilon_f = epsilon_i - E_dissipated / m`

Capture requires `epsilon_f < 0`. The incoming specific angular momentum is calculated from the pericenter and the hyperbolic pericenter speed, then held fixed during the energy-loss event. The resulting Keplerian semimajor axis and eccentricity determine pericenter and apocenter.

A candidate is accepted only if its orbit:
- avoids the parent body,
- remains outside the fluid Roche limit,
- remains inside the 0.4-Hill prograde stability boundary.

Energy loss beyond the fixed-angular-momentum circularization limit is rejected as an inconsistent input.

## Approximation boundaries

The dissipative mechanism (gas drag, tides or a third-body interaction) is supplied as an explicit energy budget and not modeled. This is a two-body impulsive energy-loss approximation, not a temporary three-body capture solver. The model omits subsequent tidal, resonant and stellar perturbations.

## Validation

Tests cover sufficient/insufficient energy loss, Roche and Hill rejection, parent impact, impossible energy budgets and deterministic bound-orbit outputs.
