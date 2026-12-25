# PSFE — Stage 9A: final system assembly

Stage 9A turns the terminal Stage 6 encounter snapshot and optional Stage 5/7 physical snapshots into an epoch-stamped final system record.

## Inputs and outputs

- Final stellar endpoint: mass, radius, luminosity, age and evolutionary state. Stage 9D can derive this endpoint from the star's initial mass and metallicity.
- Stage 6 final star barycentric position/velocity, bound bodies, unbound bodies, ejections, encounter events and mass/angular-momentum ledgers.
- Optional Stage 5 classification and Stage 7 interior, atmosphere and thermal snapshots keyed by stable final body ID.
- Optional Stage 8 statistical small-body reservoirs.

For every bound planet, osculating elements are recalculated from the instantaneous star-relative Cartesian state: semi-major axis, eccentricity, inclination, periapsis, apoapsis, period, specific orbital energy and specific angular momentum.

## Dynamical audit

- Adjacent radial orbital ranges are checked for overlap.
- Mutual-Hill separation is calculated; fewer than 3.5 mutual Hill radii is flagged.
- Unbound bodies and ejected bodies are retained in separate outcome ledgers.
- Initial mass is reconciled against final star + bound planets + remaining unbound bodies + ejected bodies.
- Physical snapshots that differ from the final dynamical mass by more than 5% are flagged rather than silently altered.

These are diagnostics, not automatic orbital repairs. Long-term stability is reserved for Stage 10.

## Approximation boundaries

Without Stage 9D, the stellar endpoint is supplied by the caller. With Stage 9D, isotropic giant-branch mass loss expands bound orbits adiabatically, while core-collapse mass loss is applied impulsively and can unbind planets. Orbital elements are instantaneous osculating two-body elements, not a secularly averaged solution. Statistical asteroid/comet reservoirs remain metadata and are not expanded into individual N-body particles.

## Verification

Tests cover endpoint assembly, barycentric stellar state, osculating elements, mass accounting, statistical-reservoir retention and invalid metadata.
