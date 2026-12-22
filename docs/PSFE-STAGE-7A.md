# PSFE — Stage 7A: differentiated planetary interiors

Stage 7A converts the explicit bulk composition from Stage 5 into a bounded, radial, composition-aware interior model. It is deterministic, SI-based, headless and separate from the live Astral-1 N-body and renderer.

## Model

The solid component is divided into up to three concentric reservoirs:

- **Iron core** — iron mass fraction, reference density 7,800 kg/m³ and bulk modulus 160 GPa.
- **Silicate mantle** — silicate mass fraction, reference density 3,500 kg/m³ and bulk modulus 250 GPa.
- **Volatile-rich outer layer** — water-ice and carbonaceous material, represented by a volume-mixed reference density and 15 GPa bulk modulus.

The gas-envelope fraction is excluded from the solid radial structure but retained in the total mass ledger for Stage 7B. A bounded set of equal-mass radial shells is used per non-empty layer. A spherical hydrostatic pressure estimate is calculated shell-by-shell. Layer densities are iteratively compressed using the linearized relation:

`rho(P) = rho0 * (1 + P/K)`

where `K` is the layer's reference bulk modulus. The output includes layer boundaries, bulk density, central pressure and a radial profile of enclosed mass, density, pressure and temperature.

Temperature currently uses an explicit mean geothermal gradient from the surface inward. It is a transparent first-order profile, not a time-dependent cooling or convection solver.

## Determinism and bounds

- SI units throughout.
- Identical inputs produce identical output.
- 8–128 shells per non-empty layer; default 32.
- Compression iteration count is bounded (default 12, maximum 40).
- Composition fractions must be normalized and the solid mass budget is explicit.
- No renderer, browser API, random source or live N-body dependency.

## Approximation boundaries

This is a first-order differentiated-interior model, not a mineral-physics solver. It assumes spherical hydrostatic equilibrium and omits rotation, tides, nonsphericity, mantle convection, mineral phase transitions, pressure-dependent chemistry and detailed iron-alloy/silicate equations of state. The volatile-rich reservoir combines water and carbonaceous material. Gas-envelope radial structure, atmospheric chemistry, escape and thermal evolution are reserved for Stage 7B. These outputs should be treated as physically informed estimates, not precision interior profiles.

## Validation

Tests cover layered ordering, mass accounting, deterministic radial profiles, pressure/temperature trends, absent material layers, input validation and resolution bounds. Run `npm run check` for strict TypeScript checking, all Vitest suites and the production build.
