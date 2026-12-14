# PSFE Stage 10D-20.5 — streaming-instability seed-mass floor

## Motivation

The 10D-22 sweep showed that increasing mutual-Hill spacing from 4 to 16 reduced the final body count from 27 to 11, but did not produce the eight-planet target. The same run found 43 streaming-unstable cells; many selected seeds were only a few hundredths of an Earth mass. These small seeds survived the short direct N-body window because the current engine does not integrate billions of years of post-disk orbital evolution.

The shared-flow calibration also showed that raising the global gas-flow budget from 25% to 100% did not increase gas capture in the 0.02-solar-mass cases. Gas supply is not the active bottleneck in that range.

## Changes

- Exposed `minimumEmbryoSeedMassKg` as a validated formation-engine option.
- The default remains the previous 1e23 kg; no baseline physics parameter is silently retuned.
- The value is passed to the streaming-instability embryo seeder as its minimum seed mass. Cells below the threshold remain in the planetesimal reservoir and can still feed selected embryos.
- Updated model version to `psfe-10d.23`.
- Added a four-case same-seed sweep at 1e23, 3e23, 1e24 and 3e24 kg.
- Every case checks unique source cells, solid-mass conservation, gas-mass conservation and the shared-throughput cap.

## Acceptance

The calibration must show how the minimum seed mass changes seed count, final body count, captured gas, mass distribution and benchmark score. The floor is not selected solely to force eight bodies; the physically justified setting must preserve a plausible distribution and close all mass ledgers.
