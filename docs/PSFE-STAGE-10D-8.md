# PSFE — Stage 10D-8: selectable local and shared gas supply

## Motivation

The shared-throughput limiter prevents several planets from independently consuming the same reference viscous stream. However, treating the maximum local viscous flux as a hard global cap may be too restrictive: planets can also draw from distinct, finite gas reservoirs in their local annuli. The disk already evolves as a finite-volume radial grid, and gas sinks are applied to the live annular inventory.

A single mandatory global cap therefore conflates two different closures:
- gas supplied through a shared inward viscous stream;
- gas captured from distinct local annular reservoirs.

## Change

The gas-coupling kernel and global formation engine now expose two explicit modes:

- local-annulus (default): no global throughput scaling. Each planet requests gas from its current live annulus, subject to Kelvin–Helmholtz contraction, Machida 3D/2D rates and local viscous supply. The annulus allocator limits capture to the actual gas present and shares same-annulus inventory proportionally. Finite-volume disk evolution and the gas ledger remain authoritative for total mass.
- shared-throughput: all planetary requests are proportionally scaled to one conservative system-wide viscous-flow reference budget. globalFlowBudgetFraction tunes that cap.

Both modes return the same diagnostics, including the reference flow budget, requested mass, rejected demand, limiter step count and selected mode. The reference budget is not treated as a hard limit in local-annulus mode.

## Validation

- Unit tests compare both modes using three planets at distinct orbital radii and the same disk conditions.
- Shared-throughput mode must activate the limiter at a deliberately restrictive fraction.
- Local-annulus mode must leave the limiter inactive, allow capture from separate annular reservoirs, and close the actual disk gas mass ledger.
- The Solar disk-mass calibration explicitly selects shared-throughput mode so its previous results remain reproducible.
- The primary end-to-end Solar calibration now uses the default local-annulus mode and reports its new benchmark score and per-planet gas/core distribution.

## Physical boundary

Local-annulus mode is a better representation of distinct local gas inventories than a single system-wide cap, but it is still operator-split. The solver does not yet insert planetary sink terms directly into the radial viscous flux equation, resolve overlapping gap hydrodynamics, or model circumplanetary recycling. Those remain explicit approximation boundaries.

## Reproducibility

Model version: psfe-10d.8. The selected gas supply mode is part of the formation options and the archived gas-coupling result.


## Local-annulus calibration

The dedicated `npm run calibrate` suite runs the shared-throughput and local-annulus end-to-end parameter matrices outside the blocking CI path. The local-annulus cases use 0.0200 and 0.0225 solar masses with the same deterministic seed, alpha viscosity, pressure-bump profile, Stokes cap and endpoint. The runner logs planet count, tolerance score, captured gas, reference flow budget, masses and semimajor axes for direct comparison. This separation keeps expensive exploratory sweeps reproducible without making ordinary CI worker scheduling depend on several long-running formation runs.
