# PSFE Stage 10D-10 — consistent envelope ceiling

The disk-coupled Kelvin–Helmholtz accretion stage and post-disk atmospheric evolution share one envelope-to-core ceiling (20:1). Previously the Solar formation orchestrator explicitly allowed 100:1 during disk capture, while post-processing declared a 20:1 ceiling. Since post-processing retained the pre-accreted H/He inventory rather than removing excess gas, those stages could disagree about the accepted envelope mass.

The orchestrator now uses the same declared limit as the atmosphere stage. Regression coverage checks the configured ratio while the core grows through pebble accretion. This consistency fix does not claim the physical calibration is complete.
