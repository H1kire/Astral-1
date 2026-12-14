# PSFE Stage 10D-20.4.1 — reliable long-running calibration reporting

## Finding

The 10D-22 calibration completed all 12 tests, but Vitest reported two unhandled `onTaskUpdate` worker RPC timeouts. The full-formation scenarios are synchronous CPU-bound operations; after a scenario finishes, the worker must yield so queued task-update RPC messages can be serviced.

## Changes

- Split multi-run synchronous calibration loops into one Vitest test per physical scenario. A single shared-flow test had executed five complete formation runs, and a local-annulus test had executed two; both blocked the worker RPC channel for longer than its fixed timeout. Each now completes one formation run per test task. The event-loop yield remains as a small additional safeguard.
- Kept the same physical scenarios, seeds, parameters, assertions and measurement output.
- No physics parameters or benchmark calculations changed.

## Validation

The calibration workflow must complete with no failed tests and no unhandled worker errors. The four mutual-Hill spacing measurements from 10D-22 remain the reference data for the next physical-model iteration.
