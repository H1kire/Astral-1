# PSFE — Stage 10C-3: global integration of time-resolved gas capture

## Purpose

Connect the Stage 10C-2 disk/planet gas-coupling kernel to the complete headless formation pipeline. Gas is captured from the same live disk state that evolves after the solid embryos are formed; the resulting envelope masses become part of the planets before migration and N-body encounters.

## Pipeline order

1. Evolve the disk through the initial solid-growth interval.
2. Form planetesimals, seed embryos and accrete solid material.
3. Advance the remaining gas-disk lifetime in bounded coupling intervals.
4. At each interval, evolve viscous transport/photoevaporation and allocate finite local gas sinks to all embryos.
5. Pass the captured H/He envelope masses into atmospheric escape, interior, thermal and classification post-processing.
6. Use the resulting total planetary masses for migration and encounter dynamics.

## Accounting

The coupled disk ledger records gas remaining in the disk, stellar accretion, photoevaporation and gas transferred to planetary envelopes. Post-processing does not allocate a second copy of nebular gas when pre-accreted envelopes are supplied. Atmospheric escape can subsequently remove part of those envelopes and records that loss separately. The post-processing gas-capture total includes the envelope mass supplied by the coupling kernel, rather than only gas newly captured during the later atmospheric integration.

## Calibration outputs

The end-to-end test logs, for every formed body:

- solid-core mass;
- captured H/He mass from the live disk;
- envelope mass after atmospheric escape;
- final total mass and orbital radius;
- gap-supply reduction factor;
- Solar System benchmark score and pass state.

The benchmark remains an engineering tolerance score, not a percentage of scientific truth. A successful software test does not imply successful Solar System formation.

## Approximation boundaries

- Disk transport and envelope capture remain operator-split, not a simultaneous hydrodynamic solution.
- Local viscous supply and the Kanagawa-style gap factor do not resolve global gap-flow redistribution or overlapping multi-planet gaps.
- Kelvin–Helmholtz growth remains a parameterized envelope-demand law; the atmospheric module then evolves escape from the captured envelope.
- The direct N-body stage still covers only its configured short integration interval.
- Satellite/ring/small-body Stage 8 modules remain outside the global orchestrator.

## Verification

The global formation test reports the updated benchmark and per-planet gas budget. Tests also verify that the pre-accreted envelope path does not request a second gas reservoir during atmospheric post-processing.


## Stage 10C-4 update

The gas-capture kernel now selects the minimum of Kelvin–Helmholtz demand, the Machida et al. 3D/2D accretion branches evaluated with the Kanagawa gap-bottom surface density, and an 80% viscous disk-flow ceiling. The gap-depth factor is no longer applied a second time to the global disk-flow cap. The Solar calibration envelope/core numerical ceiling is 100, while the finite disk reservoir and physical rate limits remain active. See [Stage 10C-4](PSFE-STAGE-10C-4.md).
