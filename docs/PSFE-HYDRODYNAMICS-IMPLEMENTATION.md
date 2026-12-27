# PSFE hydrodynamics implementation

## H2/H3/H4 coupled disk stage

`src/formation/polar-hydrodynamics.ts` now evolves a vertically integrated
2-D polar gas Euler fluid and a separate pressureless dust fluid on the same
annular mesh. Both fluids have conservative surface-density and momentum
states, Rusanov finite-volume transport, periodic azimuthal boundaries and
stellar gravity. Gas and dust boundary mass fluxes are recorded separately.

The gas closure includes a Shakura-Sunyaev alpha prescription for the
dominant thin-disk (r\phi) shear stress. The associated torque is applied
as a conservative angular-momentum flux; local shear dissipation is returned
to the gas internal energy. A beta-cooling relaxation term drives the gas
toward the supplied radial irradiation-temperature profile. Diagnostics
record viscous heating and signed net radiative energy loss.

Dust is not a passive tracer: it is transported as its own pressureless
momentum-carrying fluid. A semi-implicit local drag relaxation exchanges
equal-and-opposite gas/dust momentum, conserves mixture momentum, and converts
lost relative kinetic energy into gas heat. The long-timescale radial disk
evolution also uses a single-size Nakagawa-Sekiya-Hayashi equilibrium closure,
so dust loading feeds back on the radial gas accretion velocity and gas mass
flux. The azimuthally averaged gas and dust profiles from the 2-D stage seed
the radial Myr evolution.

## Validation and diagnostics

The solver exposes gas and dust mass ledgers, inner/outer boundary losses,
maximum dust-to-gas ratio, viscous heating, net radiative energy exchange and
drag-dissipation heating. Tests cover dust-profile validation, dust mass
closure, drag dissipation, viscous heating, radiative relaxation and the
long-timescale dust-to-gas feedback on gas flux.

## Explicit physical scope and limitations

This is a coupled 2-D gas/dust hydrodynamic approximation, not full 3-D
radiation hydrodynamics. The viscous closure resolves the dominant radial
shear torque rather than the complete tensor stress; cooling is a local beta
relaxation to an irradiation floor, not frequency-dependent radiative
transfer. Dust is one pressureless size/Stokes population: collisions,
fragmentation, coagulation, multi-size kinetic distributions, vertical
settling, dust self-gravity, gas self-gravity, planet potentials and resolved
circumplanetary disks are not part of this 2-D solver. Drag is an exact local
relaxation source, not a fully resolved kinetic collision operator.

The 2-D coupled stage currently runs over the configured short initial orbital
interval. The long disk lifetime remains a conservative radial model using
alpha-viscous transport, thermal equilibrium and a single-size drag
back-reaction closure. It is deliberately not described as a full 2-D
million-year simulation. Additional validation still needed includes
Keplerian equilibrium, viscous spreading against analytic solutions,
radiative relaxation convergence, dust drift benchmarks, shock tubes and
grid-refinement studies.
