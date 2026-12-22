# PSFE Stage 10D-19 — isolate long-running calibration cases

## Findings

The 10D-17 sensitivity sweep produced four completed scenarios and one known unstable case at zero pressure-trap strength. The 10D-18 strict workflow correctly failed on the bounded encounter solver error, but Vitest also emitted a worker onTaskUpdate timeout because each matrix was one long synchronous test.

## Changes

- Split the five shared-throughput disk-mass/flow-fraction scenarios into independent Vitest tests.
- Split the five migration-trap sensitivity scenarios into independent tests.
- Preserve the zero-trap encounter-substep overflow as an explicit, structured unstable outcome. Unexpected errors still fail.
- Run calibration with a single forked Vitest worker.
- Keep the workflow's Bash pipefail so a test failure cannot be reported as a successful calibration.

## Acceptance

The calibration workflow must finish with no Vitest worker RPC errors. Every completed case must preserve the gas mass ledger and shared-flow cap. The zero-trap case remains marked unstable until its close-encounter integration is physically resolved; it is not silently treated as a passing case.
