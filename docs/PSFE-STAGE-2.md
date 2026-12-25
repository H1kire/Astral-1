# PSFE — Stage 2: protoplanetary disk evolution

Stage 2 evolves the Stage 1 disk on a one-dimensional radial finite-volume mesh. It remains deterministic, SI-based, headless and separate from the live Astral-1 N-body simulation.

## Implemented processes

- Viscous gas transport using the thin-disk diffusion equation.
- Gas accretion through the inner stellar boundary; the outer boundary is closed in this version.
- Time-dependent viscous heating driven by the evolving stellar accretion rate; irradiation remains as the thermal floor, so the disk cools as accretion fades.
- Photoevaporation as a normalized, radially localized wind sink. Removed gas and entrained dust are accounted for separately.
- Dust radial drift from gas advection and pressure support, plus turbulent diffusion of the dust-to-gas ratio.
- Optional fixed Gaussian pressure bumps in ln(P), which can reverse local drift and act as dust traps.
- Water snow-line recalculation from the evolving temperature profile.
- Time-dependent Toomre-Q diagnostics for detecting regions that may become gravitationally unstable.
- Annulus-averaged initialization so the finite-volume mesh preserves the integrated Stage 1 gas and dust inventories.
- Adaptive substeps constrained by diffusion, advection and local wind-depletion limits.
- Explicit gas and dust mass ledgers for accretion, photoevaporation and remaining disk material.

## Numerical model

Gas surface density follows the standard axisymmetric viscous thin-disk equation:

∂Σ_g/∂t = (3/r) ∂/∂r [ r^(1/2) ∂/∂r (ν Σ_g r^(1/2)) ] − Σ̇_w.

The inward-positive gas mass flux is computed from the radial gradient of ν Σ_g sqrt(r). Kinematic viscosity uses ν = α c_s H. Gas is removed at the inner boundary and no gas crosses the outer boundary in this stage.

Dust is treated as a pressure-coupled, single-Stokes-number component. Its radial velocity combines gas advection with pressure-driven drift; turbulent diffusion acts on the dust-to-gas concentration. This is a transport approximation, not yet a grain-size distribution or coagulation/fragmentation calculation.

Photoevaporation is represented by a Gaussian profile in log radius whose integrated sink is the configured total mass-loss rate. Pressure bumps are prescribed static inputs; their formation and evolution are not yet simulated. The thermal model recomputes viscous heating from the current accretion rate while retaining stellar irradiation as the floor. Full radiative transfer and vertical thermal structure are outside this stage.

## Boundaries and limitations

The model uses 128 logarithmically spaced annular cells. The inner boundary approximates a zero-torque stellar sink; the outer boundary is closed. The explicit solver selects stable adaptive timesteps and has a configurable substep ceiling. A request exceeding that ceiling fails clearly and can be split into smaller intervals.

This stage does not create planetesimals, grow grains, open planet-carved gaps, or perform N-body migration. Those belong to later PSFE stages.
