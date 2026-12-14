# PSFE Stage 10D-20.3 — multi-embryo streaming-instability seeding

## Finding

The thermodynamic-front plus turbulent-zonal-flow disk produced four final planets in the 0.0200 solar-mass calibration. The bottleneck was the embryo seeding policy: it selected only one radial local maximum per dust ring even when several neighboring cells were streaming-unstable and held enough independent solid mass.

## Changes

- Switched the formation orchestrator to the existing all-unstable-cells seeding mode.
- Retained the finite per-cell seed-mass fraction and the four-mutual-Hill-radius isolation criterion.
- Added calibration diagnostics for unstable-cell count, seed count, seeded solid mass and selected radial cells.
- Updated the PSFE model version to 10D-21.

## Validation

The no-hand-placed-orbit Solar calibration must now create multiple embryos from each sufficiently broad streaming-unstable ring and recover an eight-planet final system. The mass of all extracted seeds must remain accounted for in the solid-mass ledger; no artificial planets or reference orbital radii are inserted.
