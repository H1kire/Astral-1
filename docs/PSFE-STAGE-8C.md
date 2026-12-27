# PSFE — Stage 8C: tidal satellite evolution

Stage 8C evolves a circular satellite orbit together with the parent planet's spin. It models the equilibrium tide raised on the parent using a constant-`Q` torque.

## Torque and angular-momentum exchange

The torque magnitude is parameterized as:

`|T| = (3/2) (k₂/Q) G m² R⁵ / a⁶`

Its sign follows the difference between parent spin `Ω` and satellite mean motion `n`:

- If `Ω > n`, the parent transfers spin angular momentum to the orbit and the moon moves outward.
- If `Ω < n`, the orbit transfers angular momentum to the parent and the moon moves inward.
- At synchronous rotation, the torque vanishes.

Each step applies equal and opposite angular-momentum changes to the orbit and parent spin. The integration stops at synchronization, the fluid Roche limit or the 0.4-Hill stability boundary. Mechanical energy is dissipated while the combined spin-plus-orbit angular momentum is conserved.

## Approximation boundaries

Only tides raised on the parent are included. The satellite orbit is assumed circular and coplanar. Satellite tides, eccentricity damping, obliquity, multi-moon resonances, stellar tides and external torques are omitted. Parent moment of inertia is a supplied structural factor. Constant-`Q` is a first-order model and is not a frequency-dependent rheology calculation.

## Validation

Tests cover outward and inward migration, angular-momentum conservation, mechanical-energy dissipation, synchronous termination, Roche/Hill boundaries and bounded integration.
