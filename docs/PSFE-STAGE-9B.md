# PSFE — Stage 9B: transfer into Astral-1 N-body

Stage 9B provides a pure adapter that returns the same structural contract as the live engine's `NBodyState`:

- `ids`
- `masses`
- `positions`
- `velocities`

No import from `src/physics.ts` is required, so the formation engine remains independent of the application and renderer.

## Transfer rules

- The star and bound planets use the final barycentric Cartesian states produced by Stage 6.
- Optional satellites are supplied as parent-relative Kepler elements and converted into Cartesian states.
- Satellite pericentres must clear the parent surface; apocentres must remain inside the first-order 0.4 Hill-radius stability boundary.
- Missing satellite mean anomalies are deterministically derived from stable IDs.
- After all satellites are added, the complete system is recentered to zero barycentric position and velocity.
- Ejected and still-unbound bodies remain in the Stage 9A outcome ledger but are not inserted into the bound-system seed.

The output can be passed directly to `advanceNBodyState(initial, elapsedSeconds, maxStepSeconds)` after the caller chooses a simulation interval.

## Explicit exclusions

Statistical asteroid/comet reservoirs, unresolved ring mass and residual debris are preserved as formation metadata, not converted into arbitrary individual point masses. The adapter does not mutate the live simulation or alter the existing N-body integrator.

## Verification

Tests cover structural compatibility, barycentre centring, satellite insertion, deterministic phases, parent validation, duplicate IDs and Hill-boundary rejection.
