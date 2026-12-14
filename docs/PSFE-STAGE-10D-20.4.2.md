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


## 10D-22 calibration results

The strict run on commit `d9b1eb7` completed with 3 test files, 14 tests and zero unhandled errors. The multi-embryo same-seed spacing sweep produced:

| Mutual-Hill spacing | Seeds / final bodies | Benchmark |
|---:|---:|---:|
| 4 | 27 / 27 | 24.19 |
| 8 | 23 / 23 | 23.33 |
| 12 | 13 / 13 | 22.69 |
| 16 | 11 / 11 | 20.38 |

The smooth-disk, no-hand-placed-traps case at the default 8-Hill spacing produced 20 bodies. The five shared-flow cases captured 23.07–34.64 Earth masses with scores 20.74–22.24; increasing the shared-flow budget from 0.25 to 1.0 did not increase captured gas in the 0.02-solar-mass cases, indicating that the budget is not the active bottleneck there. Local-annulus cases captured 97.19 and 116.12 Earth masses but retained 21–22 bodies and scored 20.06–20.71.

These results indicate that the dominant issue is the embryo population/feeding model, not a shortage of global gas-throughput budget. Stage 10D-23 therefore measures a physically meaningful seed-mass floor while keeping skipped planetesimal mass in the residual solid reservoir.
