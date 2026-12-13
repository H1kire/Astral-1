# PSFE — Stage 6B: direct gravitational encounters

Stage 6B takes orbital bodies after secular migration and integrates their mutual Newtonian gravity in three dimensions. Unlike the Stage 4 close-guiding-centre merger proxy, this module evolves actual Cartesian positions and velocities, so close encounters can change orbital energy, angular momentum distribution, eccentricity and inclination.

## Initial conditions

Each body supplies mass, semimajor axis, eccentricity and inclination. Mean anomaly, ascending node and argument of periapsis can be supplied. If mean anomaly is omitted, a deterministic phase is generated from the body's ID; this is reproducible but is not a physically sampled formation seed. Radius is supplied or estimated from a configured bulk density.

Initial Keplerian states are transformed to Cartesian coordinates and shifted to the system barycentre. The star is integrated as a massive body; it is not artificially fixed at the origin.

## Direct dynamics

- Pairwise Newtonian gravity for the star and all active planets/embryos.
- Kick-drift-kick leapfrog integration.
- Adaptive timestep constrained by the shortest pair dynamical time, a configurable safety factor and a hard substep ceiling.
- Close encounters are therefore dynamically integrated rather than replaced with a random velocity kick.
- Encounter events are recorded once per body pair.

## Collision and ejection outcomes

- Planet-planet contact merges bodies inelastically. Mass and linear momentum are conserved; radii combine by volume. Unresolved orbital angular momentum about the merged centre of mass is retained in a spin-angular-momentum ledger.
- Contact with the star transfers the impactor's mass and momentum to the star, with unresolved orbital angular momentum transferred into the star's spin ledger.
- A body is recorded as ejected only when its stellar-relative specific orbital energy is non-negative, it has crossed the configured ejection radius and it is moving outward.
- Ejected bodies remain in the output ledger, so their angular momentum is included in the final accounted system value.

Collisions are perfect mergers in this substage. Fragmentation, hit-and-run collisions, volatile loss and impact-generated debris are not modeled; those require a dedicated collision-physics model in a later refinement.

## Numerical limits

This is a direct N-body encounter solver, not a long-duration secular integrator. Its adaptive timestep and maximum-substep bound intentionally limit the interval that can be resolved in one call. Long formation epochs must be advanced in chunks, and the caller must handle intervals that exceed the configured bound. Point-mass gravity is used outside physical contact; no artificial gravitational softening is applied.

The model is deterministic for identical inputs, including omitted orbital phases. It is separate from Astral-1's live N-body simulation and does not modify that engine.

## Validation

Tests cover bound orbital integration, perfect-merger mass accounting, stellar impact accretion, deterministic repeatability, angular-momentum accounting, invalid input handling and the substep ceiling.
