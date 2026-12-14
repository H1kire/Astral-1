# PSFE Stage 10D-15 — envelope self-gravity and runaway gas accretion

## Finding

With the measured radial gas-flow budget enabled, the 0.0200 solar-mass reference disk could deliver 244.68 Earth masses of shared throughput, but the embryos captured only 165.04 Earth masses. The remaining gap was not caused by a closed gas ledger or an empty disk alone: the Kelvin–Helmholtz demand law did not shorten its contraction time as the envelope itself became self-gravitating.

## Changes

- Added a shared Kelvin–Helmholtz timescale function used by the live gas-coupling loop.
- The contraction timescale now includes the core-growth factor and an envelope self-gravity factor, (f_{runaway}=(1+M_{env}/M_{core})^{-2}).
- A 10,000-year minimum prevents the empirical interpolation from producing arbitrarily short timescales.
- The coupling archive exposes the final Kelvin–Helmholtz timescale and runaway factor for each body.
- Added regression tests for zero, equal-core and nine-core envelope limits, monotonic acceleration and the minimum-time floor.

## Validation target

The new law should spend more of the measured shared disk throughput on cores that have already entered envelope-dominated growth, while preserving the global flow cap, local annulus inventory, and disk mass ledger. Solar calibration results for this commit determine whether the gas giants gain mass without overgrowing the ice giants or breaking the orbital architecture.

## Calibration findings from the first 10D-15 run

The first 10D-15 calibration exposed a real edge case in the coupled migration: a previously captured resonance pair can lose radial ordering between coupling intervals. The next interval then attempted to restore an obsolete lock and raised a RangeError. The shared-throughput matrix completed, with its best score at 26.05/100 (0.0200 solar masses, flow fraction 0.25); the full-flow case scored 25.86/100 and overfed two envelopes to about 94 Earth masses each. This is a regression from Stage 10D-14's 28.79/100 best case, so no claim of a score improvement is made. The local-annulus calibration exposed the stale-lock error. Stage 10D-15.1 releases a resonance lock when its bodies have reversed radial order, rather than applying an unphysical constraint to a crossed pair.

## Stage 10D-16 calibration design

The runaway envelope exponent is now an explicit model parameter, and the formation engine can disable gas-era orbital migration for controlled comparisons. A four-case calibration matrix compares exponents 0, 1 and 2 with migration enabled, plus an exponent-1 migration-disabled control. Each case uses the same 0.0200-solar-mass disk and full measured shared-flow budget. The output includes planet count, benchmark score, captured gas, maximum inward migration factor and resonance releases. This isolates whether the score loss is primarily caused by the envelope-growth closure or by coupled migration rather than changing several physical assumptions at once.

The stale-resonance release operation is now a pure, regression-tested function: a lock survives only while both bodies exist and retain the required radial order.
