# PSFE Stage 10D-9 — benchmark sequence alignment

## Scope

The Solar System benchmark now aligns procedural bodies against the eight-planet reference catalogue with a sequence-alignment dynamic program. When fewer than eight bodies form, it skips only missing reference slots; when more than eight form, it skips only unexpected actual bodies. Every formed body remains measurable even when its physical parameters are far outside tolerance.

## Correctness change

Previously, procedural systems with eight or fewer bodies were matched by array index. If an inner planet failed to form, every outer planet shifted one reference slot inward. This could report incorrect per-planet mass, radius and orbital errors while hiding the actual missing-body identity.

The new alignment handles all body counts uniformly:
- missing reference planets remain missing in the report;
- unexpected formed bodies remain unexpected;
- valid outer planets retain their proper reference identities when an inner planet is absent;
- every formed body is still assigned a reference slot when fewer than eight bodies exist, so severe mass/orbit errors remain visible rather than being hidden as an unexpected body;
- exact eight-planet systems and extra-inner-body cases retain deterministic matching.

## Validation

The benchmark tests cover exact reference systems, missing Mars, extra inner embryos, seven-body systems missing the outermost planet, and seven-body systems missing Mercury. The benchmark score remains a tolerance score, not a scientific probability or an independent ephemeris validation.

## Next calibration work

After this benchmark correction is deployed, continue physical calibration of embryo formation, pebble isolation, gas-envelope growth and migration. Do not tune physical parameters against a misaligned benchmark.
