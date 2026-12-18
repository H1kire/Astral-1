# PSFE hydrodynamics implementation

## H2 delivered: 2-D polar gas dynamics core

`src/formation/polar-hydrodynamics.ts` implements a vertically integrated,
compressible two-dimensional Euler solver in polar coordinates. Each cell stores
surface density, radial momentum, azimuthal momentum and total energy. The solver
uses annular finite volumes, Rusanov (local Lax-Friedrichs) interface fluxes,
periodic azimuthal boundaries, transmissive radial boundaries, stellar gravity,
cylindrical geometric source terms, an ideal-gas equation of state and CFL-limited
time integration.

The diagnostics expose gas mass, radial boundary mass fluxes, the global mass
closure residual, total energy, minimum density/pressure and maximum Mach number.
The implementation is independent of the legacy 1-D viscous disk solver and can
be unit-tested without running a full formation ensemble.

## Explicit physical scope

This is the first genuine 2-D hydrodynamic core, not yet the complete disk model.
It currently solves inviscid, vertically integrated Euler flow. It does not yet
include alpha/resolved viscous stress, radiative transfer/cooling, irradiation
source coupling, dust-fluid drag/back-reaction, planet potentials, self-gravity,
or a 3-D circumplanetary mesh. Those are required follow-on stages H3-H5. The
legacy radial solver remains available for the current PSFE production pipeline
until coupling and benchmark validation are complete.

## Validation gates

- Positivity of density and internal energy; invalid states fail loudly.
- CFL-limited explicit integration and periodic azimuthal fluxes.
- Global mass ledger includes inner and outer boundary fluxes.
- Tests cover construction, positivity, mass closure, invalid inputs, radial-profile import and time integration. The production pipeline now consumes the 2-D gas profile. Full validation still requires Keplerian-equilibrium, shock-tube, viscous-spreading, radiative-cooling and grid-refinement benchmarks.
