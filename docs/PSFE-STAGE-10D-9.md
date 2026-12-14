# PSFE Stage 10D-9 — benchmark sequence alignment

## Scope

The Solar System benchmark now aligns procedural bodies against the eight-planet reference catalogue with a sequence-alignment dynamic program. Both missing reference planets and unexpected formed bodies are represented as explicit gaps with a documented penalty in squared tolerance units.

## Correctness change

Previously, procedural systems with eight or fewer bodies were matched by array index. If an inner planet failed to form, every outer planet shifted one reference slot inward. This could report incorrect per-planet mass, radius and orbital errors while hiding the actual missing-body identity.

The new alignment handles all body counts uniformly:
- missing reference planets remain missing in the report;
- unexpected formed bodies remain unexpected;
- valid outer planets retain their proper reference identities when an inner planet is absent;
- exact eight-planet systems and extra-inner-body cases retain deterministic matching.

## Validation

The benchmark tests cover exact reference systems, missing Mars, extra inner embryos, seven-body systems missing the outermost planet, and seven-body systems missing Mercury. The benchmark score remains a tolerance score, not a scientific probability or an independent ephemeris validation.

## Next calibration work

After this benchmark correction is deployed, continue physical calibration of embryo formation, pebble isolation, gas-envelope growth and migration. Do not tune physical parameters against a misaligned benchmark.
