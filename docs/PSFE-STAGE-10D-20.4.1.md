# PSFE Stage 10D-20.4.1 — reliable long-running calibration reporting

## Finding

The 10D-22 calibration completed all 12 tests, but Vitest reported two unhandled `onTaskUpdate` worker RPC timeouts. The full-formation scenarios are synchronous CPU-bound operations; after a scenario finishes, the worker must yield so queued task-update RPC messages can be serviced.

## Changes

- Added an explicit `setImmediate` yield in `afterEach` for the long-running PSFE calibration test files.
- Kept the same physical scenarios, seeds, parameters, assertions and measurement output.
- No physics parameters or benchmark calculations changed.

## Validation

The calibration workflow must complete with no failed tests and no unhandled worker errors. The four mutual-Hill spacing measurements from 10D-22 remain the reference data for the next physical-model iteration.
