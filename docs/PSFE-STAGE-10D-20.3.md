# PSFE Stage 10D-20.3 — multi-embryo streaming-instability seeding

## Finding

The thermodynamic-front plus turbulent-zonal-flow disk produced four final planets in the 0.0200 solar-mass calibration. The bottleneck was the embryo seeding policy: it selected only one radial local maximum per dust ring even when several neighboring cells were streaming-unstable and held enough independent solid mass.

## Changes

- Switched the formation orchestrator to the existing all-unstable-cells seeding mode.
- Retained the finite per-cell seed-mass fraction and the four-mutual-Hill-radius isolation criterion.
- Added calibration diagnostics for unstable-cell count, seed count, seeded solid mass and selected radial cells.
- Updated the PSFE model version to 10D-21.

## Validation

The first full run created 24 seeds and retained 23 planets. This demonstrated that the old four-mutual-Hill-radius spacing was too permissive for the short post-disk encounter interval: the direct N-body stage is not long enough to merge a crowded seed population into a mature system. Stage 10D-20.4 therefore exposes mutual-Hill spacing as a physical seeding parameter and calibrates it independently. The eight-planet target is not yet achieved.
