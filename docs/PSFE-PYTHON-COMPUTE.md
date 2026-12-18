# PSFE Python compute backend

This package starts the numerical-core migration without changing the browser-facing TypeScript application yet.

## Technology allocation

- NumPy: contiguous float64 state arrays and vectorized finite-volume geometry.
- Numba: compiled annular geometry, mass reductions and conservative advection loops.
- SciPy: LAPACK-backed tridiagonal solves for backward-Euler radial diffusion.
- Cython/C++: compiled Rusanov interface-flux kernel for the polar Euler solver.

## Run locally

```bash
python -m pip install -e ".[test]"
python -m pytest tests/python
python -m psfe_compute.selftest
```

The Cython extension is built as part of the editable install. The first Numba call includes JIT compilation; subsequent calls use Numba's cache where supported.

## Numerical contracts

- SI units throughout.
- Radial finite-volume cells use exact annular areas, `pi * (r_outer^2 - r_inner^2)`.
- Advection and diffusion use closed radial boundaries in this first kernel slice.
- Diffusion is backward Euler and conserves the area-weighted mass.
- No clipping of materially negative states is permitted; an unstable explicit advection step raises an error.
- The Cython Rusanov kernel is algebraically equivalent to the standard local Lax-Friedrichs/Rusanov flux.

## Migration boundary

This is the first compute-kernel slice, not yet a complete replacement of `runPlanetaryFormation`. The existing TypeScript implementation remains the reference path until each physical stage has a Python implementation, parity tests against deterministic fixtures, and an integrated runner. The next port targets the 2-D polar gas/dust hydrodynamics and its radial-profile handoff; then the long-timescale disk evolution, solid growth, embryo accretion, migration, encounters and planetary/satellite post-processing.

GitHub Pages is static hosting and cannot execute a Python server process. The final integration therefore needs a separate Python execution target (local CLI or hosted compute service) and a stable JSON result contract for the Three.js client. The browser must not silently fall back to a different physical model.
