# PSFE hydrodynamics implementation plan

## Scope and terminology

The current protoplanetary-disk evolution is a conservative, one-dimensional radial
viscous transport model. It is not a solution of the hydrodynamic momentum and
energy equations. The circumplanetary-disk modules currently use reduced-order
capture and reservoir closures; they are not hydrodynamic flow solvers.

The replacement must not be described as full 3D hydrodynamics until it actually
resolves three spatial dimensions and the required conservation laws.

## Target model

Implement a conservative, compressible, vertically integrated 2D polar
(r, phi) Navier-Stokes solver for the circumstellar disk first. The state must
include gas surface density, radial and azimuthal momentum, and total energy.
The solver must include stellar gravity, pressure gradients, alpha or explicitly
resolved viscous stresses, irradiation/cooling, and conservative inner/outer
boundary fluxes. Dust must be evolved as a separate pressure-coupled component
with drag back-reaction enabled when its local mass loading requires it.

The circumplanetary-disk extension must resolve gas flow in the planet's rotating
frame, stellar tides, Coriolis and centrifugal terms, shock heating, angular
momentum transport, and particle drag. It must not infer satellite counts from
a geometric capture fraction.

## Required validation gates

1. Global mass ledger closes across boundary fluxes, accretion sinks, winds and
   transfers.
2. Angular-momentum ledger closes across boundary fluxes, gravitational torques
   and viscous stresses.
3. Energy ledger accounts for work, viscous heating, irradiation and radiative
   losses.
4. Hydrostatic/Keplerian equilibrium tests remain stable without artificial
   radial drift.
5. Shock-tube and viscous-spreading benchmarks converge under grid refinement.
6. Results are checked at multiple resolutions and time-step limits.
7. The reduced-order solver remains available only as a labeled fallback and
   cross-check until the hydrodynamic solver passes the validation gates.

## Implementation sequence

- H1: solver-independent state, mesh, units, boundary conditions and conservation
  ledgers.
- H2: conservative 2D polar gas solver with gravity and energy equation.
- H3: viscous stresses, thermal closure and disk irradiation/cooling.
- H4: dust-fluid transport, drag and back-reaction.
- H5: planet potential, gap formation, migration torques and circumplanetary flow.
- H6: satellite solids, collisions, migration and long-term orbital survival.

A 2D vertically integrated disk solver is a deliberate first physical model, not
a claim that the final 3D circumplanetary problem has already been solved.
