# PSFE Python compute backend

The Python package contains the numerical kernels being migrated out of the TypeScript formation engine.

## 2-D polar hydrodynamics

`psfe_compute.PolarProtoplanetaryHydro` is the Python/NumPy/Numba port of
`src/formation/polar-hydrodynamics.ts`. Its public constructor uses the same
configuration and initial-state field names, SI units and diagnostics field
names so a later orchestration adapter can replace the TypeScript stage without
inventing a second physical model.

- Gas conservative state: `[Sigma, Sigma*vr, Sigma*vphi, E]`.
- Dust conservative state: `[Sigma_d, Sigma_d*vr_d, Sigma_d*vphi_d]`.
- Mesh: logarithmic radial annuli and periodic azimuth.
- Fluxes: Rusanov fluxes on radial and azimuthal interfaces.
- Sources: cylindrical geometric terms, central-star gravity, alpha shear
  torque, viscous heating, beta cooling and exact local dust/gas drag with
  equal-and-opposite momentum transfer.
- Time step: acoustic/advection CFL plus gravity, viscous and drag limits.
- Diagnostics: gas/dust mass ledgers, energy, Mach number, minimum density and
  pressure, heating, radiative loss and drag dissipation.

NumPy owns contiguous float64 state arrays and vectorized mesh/profile work.
Numba compiles interface assembly, CFL selection, finite-volume updates,
viscous/radiative sources, dust drag and diagnostics. Cython generates a C++
extension for the hot Rusanov interface-flux loops; it is used for gas and dust
radial and azimuthal fluxes in every hydrodynamic step.

The port preserves the current TypeScript solver's radial edge-state treatment
and its equations. It does not silently change boundary conditions during the
language migration. The solver remains a vertically integrated 2-D model, not
3-D radiation hydrodynamics.

## Run and test

```bash
python -m pip install -e ".[test]"
python -m pytest tests/python
python -m psfe_compute.selftest
```

Numba's first invocation includes JIT compilation; steady-state timing must
exclude that first call. The physical validation workflow compiles the Cython
extension and runs the Python numerical tests before the existing TypeScript
PSFE calibration.

## Remaining integration boundary

The TypeScript `runPlanetaryFormation` still calls the TypeScript hydro class.
This Python solver is a parity-tested parallel implementation, not yet the
active production path. GitHub Pages is static hosting and cannot execute a
Python process. Before switching the browser-facing PSFE to Python, the project
needs an explicit execution target (local Python runner or hosted compute
service), a versioned JSON input/output contract, error handling and parity
checks for complete formation scenarios. Until that is in place, the existing
TypeScript path remains the production reference.
