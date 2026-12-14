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

## Stage 10D-17 decision

The controlled sweep found that the exponent-0 model (the previous core-only Kelvin–Helmholtz closure) scored 28.87/100 with gas-era migration enabled, while exponents 1 and 2 scored 27.40 and 25.22. Because the extra envelope multiplier reduced the benchmark and caused much stronger inward migration, the production default is restored to exponent 0 until a better opacity/structure-based envelope model is implemented. The exponent remains configurable for reproducible sensitivity work.

The migration-disabled exponent-1 control scored 30.32/100 versus 27.40 with migration enabled, but it also overgrew two envelopes to 121 and 114 Earth masses. This is not a production recommendation; it shows that migration and envelope growth interact strongly and need separate calibration. Stage 10D-17 adds a dedicated migration-trap sensitivity matrix at the unchanged exponent-0 baseline, and separates it from the main calibration worker to avoid long-worker update timeouts.
