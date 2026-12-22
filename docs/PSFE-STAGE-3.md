# PSFE — Stage 3: solid body formation

Stage 3 introduces deterministic growth of a representative dust/pebble population and a separate conversion step that can turn concentrated pebbles into planetesimals. It consumes the Stage 2 disk snapshot and remains renderer-independent. The live N-body engine and visual texture pipeline are untouched.

## Stage 3A — particle growth

`evolveDustGrowth` calculates, per radial annulus:
- local pressure gradient from the evolving gas surface density and temperature;
- a representative Stokes number that grows with the local solid abundance and orbital frequency;
- fragmentation and radial-drift barriers, with growth capped at the lower barrier;
- representative particle radius using the Epstein-regime relation.

The model is deterministic for identical disk state, duration and options. It does not yet track a full particle-size distribution or collisions between individual aggregates.

## Stage 3B — planetesimal formation

`formPlanetesimals` applies a streaming-instability-inspired eligibility test using:
- midplane dust enrichment from vertical settling;
- a configurable Stokes-number interval;
- a pressure-concentration condition.

Eligible cells convert a bounded fraction of their dust inventory over a configurable timescale. The returned ledger separates remaining dust from newly formed planetesimals and reports the number of eligible cells.

## Interfaces

- Input: `ProtoplanetaryDisk` plus `DiskEvolutionSnapshot` from Stage 2.
- Growth output: `DustGrowthSnapshot`.
- Planetesimal output: `PlanetesimalFormationSnapshot`.
- No UI, renderer, N-body or texture-generator dependencies.

## Approximation boundaries

This is a bounded 1D annulus model, not a coagulation/fragmentation kinetic solver or a full streaming-instability hydrodynamics simulation. It uses one representative particle size per cell, parameterized fragmentation velocity, an Epstein drag conversion, and a threshold-based planetesimal conversion efficiency. The pressure criterion and midplane enrichment threshold are calibrated approximations, not universal instability criteria. No individual planetesimal or embryo orbits are integrated in this stage. Gas feedback, porosity, bouncing, erosion, fragmentation cascades, Stokes/Epstein transition, turbulent concentration statistics and self-consistent pressure-maximum formation remain future work.

## Verification

`npm run check` runs strict TypeScript checking, all Vitest suites and the production build. Tests cover deterministic growth, barrier enforcement, mass preservation during growth, planetesimal conversion accounting, no-trigger conditions and invalid inputs.
