# PSFE Stage 10D-20.4 — mutual-Hill embryo spacing calibration

## Finding

The 10D-20.3 all-unstable-cell experiment created 24 embryos but retained 23 planets. The post-disk direct N-body window is intentionally bounded and cannot be expected to merge a densely packed seed population over the full oligarchic growth timescale. Seeding at four mutual Hill radii therefore overpopulates the final system.

## Changes

- Exposed `minimumSeedSpacingMutualHillRadii` as a validated formation-engine option.
- Set the physically conservative default to 8 mutual Hill radii (the seeding module's existing default), replacing the engine's explicit 4-Hill override.
- Updated the model version to 10D-22.
- Added four independent, same-seed full-formation calibration cases at 4, 8, 12 and 16 mutual Hill radii.
- Each case records unstable-cell count, seed count, final body count, solid/gas mass budgets, benchmark score and final planet masses/orbits.
- Kept the main CI/Pages checks fast by excluding the full formation sensitivity matrix from `npm run check`; the dedicated calibration workflow executes it serially.

## Acceptance

- Every selected seed must map to one unique source cell.
- Seeded solid mass cannot exceed the planetesimal reservoir.
- Final body count cannot exceed initial seed count.
- Gas mass conservation and shared-throughput limits must close.
- The calibration matrix reports the spacing/body-count relationship without forcing an eight-body result or selecting a spacing solely by benchmark score.

## Calibration runner follow-up

The first 10D-22 run completed all 12 tests, including all four spacing cases, but Vitest then reported two worker RPC `onTaskUpdate` timeouts. The affected test files contain long synchronous full-formation scenarios. Add an explicit event-loop yield after each test so the worker can flush task updates between scenarios. This changes no simulation inputs or physics results.
