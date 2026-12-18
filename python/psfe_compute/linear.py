"""SciPy-backed implicit finite-volume operators for viscous disk transport."""

from __future__ import annotations

import numpy as np
from scipy.linalg import solve_banded


def solve_tridiagonal(
    lower: np.ndarray,
    diagonal: np.ndarray,
    upper: np.ndarray,
    rhs: np.ndarray,
) -> np.ndarray:
    """Solve a tridiagonal system through LAPACK-backed SciPy banded solvers."""
    lo = np.ascontiguousarray(lower, dtype=np.float64)
    di = np.ascontiguousarray(diagonal, dtype=np.float64)
    up = np.ascontiguousarray(upper, dtype=np.float64)
    b = np.ascontiguousarray(rhs, dtype=np.float64)
    n = di.size
    if n == 0 or any(x.size != n for x in (lo, up, b)):
        raise ValueError("All tridiagonal arrays must have the same non-zero length.")
    if not all(np.all(np.isfinite(x)) for x in (lo, di, up, b)):
        raise ValueError("Tridiagonal system must contain only finite values.")
    if np.any(di <= 0):
        raise ValueError("Tridiagonal diagonal must be strictly positive.")
    band = np.zeros((3, n), dtype=np.float64)
    band[0, 1:] = up[:-1]
    band[1, :] = di
    band[2, :-1] = lo[1:]
    solution = solve_banded((1, 1), band, b, overwrite_ab=True, overwrite_b=False, check_finite=False)
    if not np.all(np.isfinite(solution)):
        raise FloatingPointError("SciPy returned a non-finite tridiagonal solution.")
    return solution


def implicit_radial_diffusion(
    values: np.ndarray,
    diffusivity_m2_s: np.ndarray,
    radial_edges_m: np.ndarray,
    dt_seconds: float,
) -> np.ndarray:
    """Backward-Euler radial diffusion with zero-flux boundaries.

    The finite-volume matrix is assembled in annular mass coordinates, so the
    area-weighted integral is conserved to the linear-solver tolerance.
    """
    u = np.ascontiguousarray(values, dtype=np.float64)
    diffusion = np.ascontiguousarray(diffusivity_m2_s, dtype=np.float64)
    edges = np.ascontiguousarray(radial_edges_m, dtype=np.float64)
    n = u.size
    if n == 0 or diffusion.size != n or edges.size != n + 1:
        raise ValueError("values, diffusivity and radial edges have incompatible sizes.")
    if not np.all(np.isfinite(u)) or np.any(u < 0):
        raise ValueError("Diffused values must be finite and non-negative.")
    if not np.all(np.isfinite(diffusion)) or np.any(diffusion < 0):
        raise ValueError("Diffusivity must be finite and non-negative.")
    if not np.all(np.isfinite(edges)) or np.any(edges <= 0) or np.any(np.diff(edges) <= 0):
        raise ValueError("Radial edges must be finite, positive and strictly increasing.")
    if not np.isfinite(dt_seconds) or dt_seconds <= 0:
        raise ValueError("dt_seconds must be finite and positive.")

    centres = np.sqrt(edges[:-1] * edges[1:])
    areas = np.pi * (edges[1:] ** 2 - edges[:-1] ** 2)
    conductance = np.zeros(n + 1, dtype=np.float64)
    if n > 1:
        face_diffusion = 2.0 * diffusion[:-1] * diffusion[1:] / np.maximum(
            diffusion[:-1] + diffusion[1:], np.finfo(np.float64).tiny
        )
        conductance[1:-1] = (
            2.0 * np.pi * edges[1:-1] * face_diffusion / np.diff(centres)
        )

    lower = np.zeros(n, dtype=np.float64)
    diagonal = areas.copy()
    upper = np.zeros(n, dtype=np.float64)
    for i in range(n):
        left = dt_seconds * conductance[i]
        right = dt_seconds * conductance[i + 1]
        diagonal[i] += left + right
        if i > 0:
            lower[i] = -left
        if i < n - 1:
            upper[i] = -right
    rhs = areas * u
    result = solve_tridiagonal(lower, diagonal, upper, rhs)
    if np.any(result < -1e-12 * max(1.0, float(np.max(u)))):
        raise FloatingPointError("Implicit diffusion violated positivity.")
    return np.maximum(result, 0.0)
