# PSFE — Stage 8D: ring spreading and moon accretion

Stage 8D evolves a particulate ring confined inside the fluid Roche limit. Viscous spreading transports a fraction of its mass beyond the Roche boundary, where that material can accrete into a representative moon.

## Ring diagnostics

- Parent bulk density and fluid Roche limit.
- Parent Hill radius and first-order stable satellite boundary.
- Mean ring surface density.
- Monodisperse vertical optical-depth estimate.
- Particle scale height from velocity dispersion and local Keplerian frequency.
- Effective kinematic viscosity `ν = α c² / n`.
- A viscous spreading timescale based on the distance from the ring's outer edge to the Roche limit.

The transferred fraction is `1 − exp(−t / t_spread)`. Transferred mass is split into a moon using a supplied accretion efficiency and a residual debris reservoir. The remaining ring, moon and residual debris close the mass ledger.

## Approximation boundaries

This is a one-zone spreading approximation, not a resolved ring hydrodynamics model. It omits self-gravity wakes, detailed collisional transport, particle-size distributions, shepherding, moonlet cascades and resonant ring-satellite coupling. The optical depth assumes monodisperse spherical particles. Roche and Hill boundaries are first-order circular-orbit limits.

## Validation

Tests cover Roche/Hill limits, optical depth, scale height, viscous transport, moon formation, mass conservation and invalid inputs.
