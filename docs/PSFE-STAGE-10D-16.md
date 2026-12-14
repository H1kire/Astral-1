# PSFE Stage 10D-16 — isolate envelope runaway and migration effects

## Scope

Stage 10D-15 introduced an envelope self-gravity factor but the first calibration showed no score improvement. The shared-flow best was 26.05/100; the local-annulus cases scored 24.73 and 26.16/100. Some bodies migrated to the 0.1 AU disk boundary, while massive envelopes formed at interior orbits.

## Changes

- Exposed the envelope self-gravity exponent as a model parameter. Exponent 0 recovers the core-only Kelvin–Helmholtz law; exponents 1 and 2 provide weaker and stronger envelope feedback.
- Exposed a controlled switch for gas-era orbital migration without changing the production default.
- Added a fixed-disk calibration matrix comparing all three runaway exponents with migration enabled, plus an exponent-1 migration-disabled control.
- Calibration records captured gas, score, planet count, inward migration factor and resonance releases.
- Extracted resonance-lock validation into a pure function and added a regression test proving that crossed or missing pairs are released.

## Acceptance criteria

- All four cases use identical initial disk mass, seed and shared-flow fraction.
- No calibration case may violate gas or solid mass ledgers.
- Results are diagnostic; no exponent or migration setting is selected solely because it raises the benchmark score.
- The next model decision follows the measured sensitivity of final architecture to the envelope law and orbital migration.
