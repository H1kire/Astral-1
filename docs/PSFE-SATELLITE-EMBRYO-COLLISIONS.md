# PSFE satellite-embryo collision lifecycle

## Execution path

The collision lifecycle is available through the satellite-system pipeline when explicit osculating satellite elements and orbital phases are supplied together with satelliteCollisionResolution. The solver does not invent orbital phases or force collisions into systems whose dynamics do not produce them.

1. Mutual Newtonian N-body integration advances the satellite system.
2. Swept finite-radius contact detection returns the first event and event-time velocities.
3. The impact closure computes reduced-mass impact energy and a strength-plus-gravity disruption threshold:
   \[
   Q_R=\frac{\mu v^2}{2M},\qquad
   Q^*_{RD}=\frac{S}{\rho}+\frac{1}{2}G\rho R_c^2.
   \]
4. Low-energy impacts produce a merger; disruptive impacts produce a largest remnant and pair-symmetric power-law-like debris super-particles; grazing sub-catastrophic impacts use a hit-and-run restitutional closure and retain both remnants.
5. The N-body system continues from the resolved remnant/fragment state.

## Conservation ledgers

Each impact reports mass closure, linear-momentum error, angular-momentum closure (post-impact orbital reservoir plus remnant spin), impact kinetic energy, fragment/remaining orbital energy and dissipated heat. The event loop returns an error rather than silently discarding debris when its numerical body or event budget is exhausted.

## Limits and interpretation

- Fragment bins are numerical super-particles, not a physical moon-count ceiling. Their pair symmetry preserves zero net debris momentum; their mass weights approximate a declining fragment spectrum.
- The satellite N-body and collision-continuation paths accept more than 128 simultaneous bodies; there is no fixed satellite/body-count ceiling. Integration-step and collision-event budgets remain explicit numerical safety budgets. Exhaustion returns an error instead of truncating the satellite population or silently discarding debris.
- Parent impacts are returned as unresolved events for the separate planetary-impact pathway.
- The impact closure is reduced-order. It is not SPH, shock-resolved hydrodynamics or a material-specific equation-of-state calculation; shape deformation, melting/vaporization, fragment self-gravity, gas drag, reaccretion hydrodynamics and a calibrated collisional-cascade size distribution remain outside the model.
- A zero-collision result is valid and is not treated as a failure.
