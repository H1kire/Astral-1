# PSFE Stage 10D-11 — enforce the physical disk lifetime

## Calibration finding

The stage trace showed that the configured 2 Myr disk lifetime ended with 92.86% of the initial gas still in the disk. The previous orchestration treated the end of gas coupling as dispersal without actually clearing the finite-volume gas reservoir, then applied a synthetic 2% gas torque during a later migration pass.

## Changes

- Added an explicit terminal gas-clearance operation to the finite-volume disk evolution.
- Residual gas is transferred to the photoevaporated sink at the configured disk lifetime, preserving the gas mass ledger.
- Solids remain in the disk reservoir.
- Post-dispersal migration accepts a zero gas fraction and produces no gas-driven drift or artificial resonance capture after the nebula is gone.
- Gas-free Toomre Q uses the largest finite floating-point value so the formation archive remains deterministic and serializable.

A later coupled migration treatment can evolve migration concurrently with the live gas disk rather than applying a synthetic torque after dispersal.

## Calibration

With the terminal dispersal and zero post-dispersal gas torque, the 0.0200 solar-mass shared-throughput calibration forms eight bodies and scores 27.92/100, compared with 25.04/100 immediately before this stage. This is a measured improvement in the current benchmark, not a claim of Solar-System fidelity.
