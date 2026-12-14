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


## Stage 10D-10 — consistent envelope ceiling

The disk-coupled Kelvin–Helmholtz accretion stage and post-disk atmospheric evolution now share one envelope-to-core ceiling (20:1). Previously the Solar formation orchestrator explicitly allowed 100:1 during disk capture, while post-processing declared a 20:1 ceiling. Since post-processing retained the pre-accreted H/He inventory rather than removing excess gas, those stages could disagree about the accepted envelope mass. The orchestrator now uses the same declared limit as the atmosphere stage. The PSFE model version advances to 10D-10.

Validation adds a regression assertion that concurrent pebble/core growth does not allow the captured envelope to exceed the configured core-mass ratio. This consistency fix does not claim the physical calibration is complete.


## Stage 10D-11 — enforce the physical disk lifetime

The calibration trace showed that the configured 2 Myr disk lifetime ended with 92.86% of the initial gas still in the disk. The previous orchestration treated the end of gas coupling as dispersal without actually clearing the finite-volume gas reservoir, then applied a synthetic 2% gas torque during a later migration pass. This made the lifetime and migration phases inconsistent with the modeled gas inventory.

The disk now has an explicit, mass-conserving terminal gas-clearance operation. Residual gas is transferred to the photoevaporated sink at the end of the configured disk lifetime; solids remain. Post-dispersal migration accepts a zero gas fraction and therefore produces no gas-driven drift or artificial resonance capture after the nebula is gone. A later coupled migration treatment can evolve migration concurrently with the live gas disk rather than applying torque after dispersal.

The first CI/calibration pass exposed one serialization edge case in the new gas-free state: Toomre Q correctly tends to infinity when gas surface density reaches zero, but the deterministic formation archive rejects non-finite numbers. The gas-free limit is now represented by the largest finite IEEE-754 value, preserving its physical meaning for comparisons while keeping archive serialization deterministic.
