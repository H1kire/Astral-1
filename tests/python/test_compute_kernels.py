from __future__ import annotations

import numpy as np
import pytest

from psfe_compute.kernels import annulus_areas, conservative_upwind_step, disk_mass
from psfe_compute.linear import implicit_radial_diffusion, solve_tridiagonal
from psfe_compute.selftest import run


def test_annulus_areas_and_mass_match_numpy_reference() -> None:
    edges = np.geomspace(0.1, 100.0, 65)
    sigma = np.linspace(0.1, 10.0, 64)
    expected_areas = np.pi * (edges[1:] ** 2 - edges[:-1] ** 2)
    np.testing.assert_allclose(annulus_areas(edges), expected_areas, rtol=2e-15)
    assert disk_mass(sigma, edges) == pytest.approx(float(np.dot(sigma, expected_areas)), rel=2e-15)


def test_closed_boundary_upwind_transport_conserves_mass_and_positivity() -> None:
    edges = np.geomspace(0.1, 50.0, 129)
    centres = np.sqrt(edges[:-1] * edges[1:])
    sigma = np.exp(-((np.log(centres) - np.log(5.0)) / 0.4) ** 2)
    velocity = np.zeros(edges.size)
    velocity[1:-1] = -1.0e-8
    before = disk_mass(sigma, edges)
    after_state = conservative_upwind_step(sigma, edges, velocity, 10.0)
    assert np.all(np.isfinite(after_state))
    assert np.all(after_state >= 0)
    assert disk_mass(after_state, edges) == pytest.approx(before, rel=2e-14)


def test_implicit_diffusion_is_positive_and_mass_conservative() -> None:
    edges = np.geomspace(0.1, 100.0, 129)
    centres = np.sqrt(edges[:-1] * edges[1:])
    sigma = np.exp(-((np.log(centres) - np.log(10.0)) / 0.5) ** 2)
    diffusivity = np.full(sigma.size, 1.0e-3)
    before = disk_mass(sigma, edges)
    after = implicit_radial_diffusion(sigma, diffusivity, edges, 1.0e8)
    assert np.all(np.isfinite(after))
    assert np.all(after >= 0)
    assert disk_mass(after, edges) == pytest.approx(before, rel=2e-12)
    assert not np.allclose(after, sigma)


def test_scipy_tridiagonal_solver_residual() -> None:
    lower = np.array([0.0, -1.0, -1.0, -1.0])
    diagonal = np.array([4.0, 4.0, 4.0, 4.0])
    upper = np.array([-1.0, -1.0, -1.0, 0.0])
    rhs = np.array([2.0, 4.0, 6.0, 13.0])
    solution = solve_tridiagonal(lower, diagonal, upper, rhs)
    reconstructed = diagonal * solution
    reconstructed[1:] += lower[1:] * solution[:-1]
    reconstructed[:-1] += upper[:-1] * solution[1:]
    np.testing.assert_allclose(reconstructed, rhs, rtol=1e-13, atol=1e-13)


def test_python_compute_selftest_closes_both_mass_ledgers() -> None:
    result = run()
    assert result["finite"] is True
    assert result["minimum_diffused_density"] >= 0
    assert result["advection_mass_relative_error"] < 1e-12
    assert result["diffusion_mass_relative_error"] < 1e-10


def test_cython_cpp_rusanov_kernel_matches_numpy_reference() -> None:
    from psfe_compute._hydro_kernels import rusanov_flux

    left = np.arange(20, dtype=np.float64).reshape(5, 4)
    right = left + 0.25
    left_flux = left * 2.0
    right_flux = right * 3.0
    speed = np.linspace(0.1, 1.0, 5)
    actual = rusanov_flux(left, right, left_flux, right_flux, speed)
    expected = 0.5 * (left_flux + right_flux) - 0.5 * speed[:, None] * (right - left)
    np.testing.assert_allclose(actual, expected, rtol=0, atol=0)
