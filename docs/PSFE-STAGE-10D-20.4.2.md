# PSFE Stage 10D-20.4.2 — split CPU-bound calibration cases

## Finding

The 10D-20.4.1 retry still reported two Vitest worker RPC timeouts, even though all 12 physical assertions passed. Inspection of the test structure found the exact cause: one shared-throughput test synchronously executed five complete formation runs, and one local-annulus test synchronously executed two. Each individual test therefore blocked the worker event loop beyond Vitest's worker-to-main RPC timeout. A post-test yield cannot fix a single test that blocks for too long.

## Changes

- Split the five shared-throughput disk-mass/flow-budget combinations into five independent test tasks.
- Split the two local-annulus disk-mass cases into two independent test tasks.
- Keep each case's original seed, physics options, mass-ledger checks and output measurements.
- Retain the event-loop yield between test tasks.
- No simulation code or physics parameters changed.

## Acceptance

Every physical case must pass independently. The calibration job must report zero unhandled worker errors; successful assertions alone are not sufficient.
