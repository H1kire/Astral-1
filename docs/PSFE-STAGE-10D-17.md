# PSFE Stage 10D-17 — restore the validated envelope baseline and isolate migration traps

## Calibration decision

The 10D-16 sensitivity matrix measured scores of 28.87, 27.40 and 25.22/100 for runaway exponents 0, 1 and 2 with identical disk mass and full shared-flow budget. The previous core-only law (exponent 0) remains the best validated result. The default is therefore restored to exponent 0; nonzero exponents remain available for research sweeps but are not silently applied to production runs.

The exponent-1 migration-disabled control scored 30.32/100, compared with 27.40/100 with migration enabled. However, the no-migration case formed two envelopes above 110 Earth masses. This is a diagnostic separation of mechanisms, not evidence that disabling migration is a physically valid final setting.

## Changes

- Restore exponent 0 as the default Kelvin–Helmholtz envelope feedback.
- Add a bounded migrationTrapStrengthScale control, with 1.0 preserving the existing preset and 0.0 disabling the synthetic pressure-bump trap term.
- Move the migration sensitivity matrix into its own calibration test file/worker.
- Expand the calibration workflow to include the new matrix.
- Make the calibration workflow fail when Vitest fails, even when output is piped through tee.

## Next decision

Use the trap-strength sweep to quantify whether the preset pressure-bump torque is responsible for inward migration. Do not choose a trap scale from score alone; inspect migration factors, final orbital radii, planet masses and mass ledgers together.

The first strict calibration run (after enabling pipefail) correctly surfaced an instability at zero trap strength: the encounter integrator exhausted its configured substep budget. The sensitivity matrix now records this specific outcome as an unstable case instead of masking it or aborting the remaining trap-strength scenarios. Unexpected errors still fail the workflow. Calibration files run with one worker to avoid Vitest worker RPC timeouts during long deterministic formation runs.

## Stage 10D-19 — calibration task isolation

The first strict 10D-17 run correctly surfaced two independent issues: the zero-trap migration case reaches the encounter integrator's bounded-substep limit, and the long synchronous matrix tests can starve Vitest's worker update channel. Stage 10D-19 splits each full formation scenario into its own Vitest test task, preserves the explicit expected-instability record for zero trap strength, and runs the calibration pool in a single forked worker. The known unstable scenario remains visible in the report and is not counted as a successful physical formation.

## Stage 10D-20 — remove Solar-System-aligned migration traps

The preset previously contained nine pressure bumps centred at approximately 0.39, 0.72, 1.00, 1.52, 2.5, 5.2, 9.5, 19.2 and 30.1 AU. These values closely reproduce the reference planets' semimajor axes and therefore leaked the target architecture into the initial conditions. The production Solar preset now has no pre-seeded pressure bumps. Custom disk scenarios may still provide pressure bumps as explicit input, but the Solar calibration cannot use them to pre-place the planets. The encounter substep budget was raised to 100,000 to allow the untrapped migration case to complete its short direct N-body stage.
