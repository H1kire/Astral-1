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
