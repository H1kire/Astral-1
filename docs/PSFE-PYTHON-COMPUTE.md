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

## Browser ↔ Python execution bridge

The browser remains the game runtime. TypeScript owns the UI, WebGPU rendering,
simulation orchestration and all non-migrated PSFE stages. The asynchronous
`runPlanetaryFormationWithPython()` entry point sends the complete 2-D
hydrodynamics stage to a local Python process, then passes its annular gas and
dust profiles into the existing TypeScript disk-evolution stage. The
synchronous `runPlanetaryFormation()` remains the TypeScript reference path.

Start the local worker from the repository root:

```bash
python -m pip install -e ".[test]"
python -m psfe_compute.service
```

The worker binds only to `127.0.0.1:8765`, accepts the Astral-1 GitHub Pages
origin and local Vite preview/development origins, and exposes `/health` plus
`/v1/hydrodynamics/advance`. Keep this process running while using the Python
backend in the browser. The current 128-cell radial profiles are small enough
for the versioned JSON stage-boundary contract; larger meshes should move to a
binary Float64 transport without changing the solver API.

Flask could implement the same HTTP adapter, but it does not run Python inside
the browser. The current worker uses Python's standard-library HTTP server to
avoid adding a framework dependency; Flask would not accelerate NumPy/Numba
kernels. Do not expose this loopback worker on a public interface. Flask's
built-in development server is explicitly not intended for production use
([Flask deployment guidance](https://flask.palletsprojects.com/en/stable/deploying/)).

## Remaining integration boundary

The asynchronous entry point now routes the 2-D hydro stage through the local
worker and hands the returned profiles into the existing TypeScript disk
evolution and planet-formation stages. It does not silently fall back: a
missing worker rejects the async run with a clear error. The browser-facing
caller must explicitly choose this async entry point and keep the local worker
running. GitHub Pages itself still cannot host or start the Python process.
Full migration of the long-timescale radial disk solver and other heavy PSFE
modules remains future work.
