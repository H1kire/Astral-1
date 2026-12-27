# PSFE Stage 10D.37 — calibration throughput

## Change

The calibration command now allows Vitest to schedule up to two test-file workers per calibration group while retaining the three sequential groups and the full test matrix.

- Worker pool remains `threads`.
- `--maxWorkers=2` allows independent expensive test files to overlap on the standard two-core GitHub-hosted runner.
- `--minWorkers=1` keeps startup and low-parallelism overhead bounded.
- All calibration test files, seeds, assertions, and scenario inputs are unchanged.
- The three groups remain sequential to limit peak memory use and avoid reintroducing the previous long-run task-update timeout.

## Performance expectation

The previous run completed in approximately 32.6 minutes. Its three Vitest groups reported 592.63 s, 780.49 s, and 583.86 s respectively. Two workers should reduce wall-clock time when independent test files can run concurrently, but the actual gain must be measured on CI; CPU contention and individual long-running tests may limit the improvement.

## Validation

CI and the PSFE workflow must complete successfully after this change. Compare the next run's wall-clock duration and per-group Vitest durations with the previous baseline. No test has been removed or weakened for this optimization.
