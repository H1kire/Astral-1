# PSFE Stage 10D.28 — Embryo population sensitivity

## Purpose

The previous calibration matrix showed that selecting every streaming-unstable annulus can produce 11–29 final planets in the Solar reference scenario. Mutual-Hill spacing alone changes population size but does not guarantee a Solar-like architecture.

This block exposes the embryo candidate policy as a physical model option and benchmarks local radial maxima against the existing all-unstable-cell baseline.

## Model change

- `FormationEngineOptions.embryoCandidateMode` accepts `local-maxima` or `all-unstable-cells`.
- The default remains `all-unstable-cells` to preserve existing calibration behavior until measurements justify a change.
- Local-maxima mode uses the existing radial peak-contrast criterion in the seeding module.
- Both modes retain reservoir mass extraction, mutual-Hill spacing, seed-mass floors, and deterministic ordering.
- No planet count, orbital radius, or Earth-like body is injected.

## Benchmark matrix

The calibration workflow runs local-maxima mode at 4, 8, and 12 mutual Hill radii. Each case records seed count, final planet count, seeded solid mass, Solar benchmark score, and final mass/orbit pairs.

The baseline all-unstable-cell sweep remains in the existing 10D.22 tests. Compare both sets before selecting a default.

## Acceptance

The tests require valid non-empty formation outputs and deterministic bookkeeping, not a predetermined planet count or an artificially high score. A Solar-like architecture remains a target to measure, not a forced output.

## Scope

PSFE formation code, tests, and documentation only. No renderer, game scene, Pages workflow, or main branch changes.
