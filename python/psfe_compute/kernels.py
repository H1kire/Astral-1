"""NumPy/Numba kernels shared by the PSFE disk and hydro solvers."""

from __future__ import annotations

import math

import numpy as np
from numba import njit


@njit(cache=True)
def annulus_areas(radial_edges_m: np.ndarray) -> np.ndarray:
    """Return exact areas of axisymmetric radial finite-volume cells."""
    count = radial_edges_m.size - 1
    areas = np.empty(count, dtype=np.float64)
    for i in range(count):
        inner = radial_edges_m[i]
        outer = radial_edges_m[i + 1]
        areas[i] = math.pi * (outer * outer - inner * inner)
    return areas


@njit(cache=True)
def _weighted_mass(surface_density: np.ndarray, areas: np.ndarray) -> float:
    total = 0.0
    for i in range(surface_density.size):
        total += surface_density[i] * areas[i]
    return total


def disk_mass(surface_density_kg_m2: np.ndarray, radial_edges_m: np.ndarray) -> float:
    """Integrate a radial surface-density profile in kilograms."""
    sigma = np.ascontiguousarray(surface_density_kg_m2, dtype=np.float64)
    edges = np.ascontiguousarray(radial_edges_m, dtype=np.float64)
    if edges.size != sigma.size + 1 or sigma.size == 0:
        raise ValueError("radial_edges_m must contain exactly one more value than surface density.")
    if not np.all(np.isfinite(edges)) or np.any(edges <= 0) or np.any(np.diff(edges) <= 0):
        raise ValueError("Radial edges must be finite, positive and strictly increasing.")
    if not np.all(np.isfinite(sigma)) or np.any(sigma < 0):
        raise ValueError("Surface density must be finite and non-negative.")
    return float(_weighted_mass(sigma, annulus_areas(edges)))


@njit(cache=True)
def _upwind_step(
    surface_density: np.ndarray,
    radial_edges_m: np.ndarray,
    face_velocity_m_s: np.ndarray,
    dt_seconds: float,
) -> np.ndarray:
    count = surface_density.size
    areas = annulus_areas(radial_edges_m)
    face_flux = np.zeros(count + 1, dtype=np.float64)
    # Closed inner/outer boundaries: no mass is created or lost at the edges.
    for face in range(1, count):
        velocity = face_velocity_m_s[face]
        donor = surface_density[face - 1] if velocity >= 0.0 else surface_density[face]
        face_flux[face] = 2.0 * math.pi * radial_edges_m[face] * velocity * donor

    result = np.empty(count, dtype=np.float64)
    for cell in range(count):
        mass = surface_density[cell] * areas[cell]
        updated_mass = mass - dt_seconds * (face_flux[cell + 1] - face_flux[cell])
        if updated_mass < -1e-12 * max(1.0, mass):
            raise ValueError("Advection timestep violates positivity; reduce dt_seconds.")
        result[cell] = max(0.0, updated_mass) / areas[cell]
    return result


def conservative_upwind_step(
    surface_density_kg_m2: np.ndarray,
    radial_edges_m: np.ndarray,
    face_velocity_m_s: np.ndarray,
    dt_seconds: float,
) -> np.ndarray:
    """One conservative finite-volume radial advection step with closed edges."""
    sigma = np.ascontiguousarray(surface_density_kg_m2, dtype=np.float64)
    edges = np.ascontiguousarray(radial_edges_m, dtype=np.float64)
    velocity = np.ascontiguousarray(face_velocity_m_s, dtype=np.float64)
    if sigma.ndim != 1 or sigma.size == 0 or edges.size != sigma.size + 1:
        raise ValueError("Incompatible one-dimensional disk arrays.")
    if velocity.size != sigma.size + 1:
        raise ValueError("face_velocity_m_s must have one value per radial face.")
    if not np.all(np.isfinite(sigma)) or np.any(sigma < 0):
        raise ValueError("Surface density must be finite and non-negative.")
    if not np.all(np.isfinite(edges)) or np.any(edges <= 0) or np.any(np.diff(edges) <= 0):
        raise ValueError("Radial edges must be finite, positive and strictly increasing.")
    if not np.all(np.isfinite(velocity)) or not math.isfinite(dt_seconds) or dt_seconds <= 0:
        raise ValueError("Face velocities and timestep must be finite; timestep must be positive.")
    return _upwind_step(sigma, edges, velocity, float(dt_seconds))
