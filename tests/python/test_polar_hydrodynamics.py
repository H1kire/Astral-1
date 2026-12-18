from __future__ import annotations

import math

import numpy as np
import pytest

from psfe_compute.polar_hydrodynamics import PolarProtoplanetaryHydro, _apply_drag


BASE = {
    "radialCells": 8,
    "azimuthalCells": 12,
    "innerRadiusM": 1.0e10,
    "outerRadiusM": 2.0e10,
    "stellarMassKg": 1.0e20,
    "maximumTimeStepSeconds": 100.0,
}


def initial(**overrides):
    values = {"surfaceDensityKgM2": 10.0, "temperatureK": 100.0}
    values.update(overrides)
    return values


def test_python_solver_builds_annular_mesh_and_preserves_radial_profiles():
    solver = PolarProtoplanetaryHydro(
        {**BASE, "radialCells": 4},
        initial(
            meanMolecularWeight=28.0,
            surfaceDensityProfileKgM2=[2.0, 3.0, 4.0, 5.0],
            temperatureProfileK=[100.0, 200.0, 300.0, 400.0],
            azimuthalVelocityProfileMPerSecond=[10.0, 20.0, 30.0, 40.0],
        ),
    )
    np.testing.assert_allclose(solver.radial_average_surface_density_kg_m2(), [2, 3, 4, 5])
    assert solver.cell(2, 0)["temperatureK"] == pytest.approx(300.0, rel=1e-12)
    assert solver.cell(3, 4)["azimuthalVelocityMPerSecond"] == pytest.approx(40.0)


def test_python_solver_advances_gas_and_dust_with_closed_mass_ledgers():
    solver = PolarProtoplanetaryHydro(
        {**BASE, "dustStokesNumber": 0.1},
        initial(dustSurfaceDensityProfileKgM2=[2.0] * 8),
    )
    before = solver.diagnostics
    result = solver.advance(1.0)
    assert result.elapsedTimeSeconds == pytest.approx(1.0, rel=1e-12)
    assert result.gasMassKg > 0.0
    assert result.dustMassKg > 0.0
    assert abs(result.massConservationErrorKg) < before.initialGasMassKg * 1e-10
    assert abs(result.dustMassConservationErrorKg) < before.initialDustMassKg * 1e-10
    assert result.minimumSurfaceDensityKgM2 > 0.0
    assert result.minimumPressurePa > 0.0


def test_python_solver_applies_viscous_heating_and_radiative_cooling():
    radii = np.geomspace(BASE["innerRadiusM"], BASE["outerRadiusM"], 9)
    centres = np.sqrt(radii[:-1] * radii[1:])
    orbital = np.sqrt(6.67430e-11 * BASE["stellarMassKg"] / centres)
    solver = PolarProtoplanetaryHydro(
        {
            **BASE,
            "alphaViscosity": 1.0e-3,
            "coolingTimeOrbits": 10.0,
            "irradiationTemperatureK": 50.0,
        },
        initial(
            temperatureK=500.0,
            azimuthalVelocityProfileMPerSecond=orbital.tolist(),
            dustSurfaceDensityProfileKgM2=[0.1] * 8,
        ),
    )
    result = solver.advance(10.0)
    assert result.viscousHeatingEnergyJ > 0.0
    assert result.radiatedEnergyJ > 0.0
    assert math.isfinite(result.dragDissipationEnergyJ)


def test_python_solver_drag_conserves_mixture_momentum_and_dissipates_energy():
    solver = PolarProtoplanetaryHydro(
        {**BASE, "dustStokesNumber": 0.2},
        initial(
            azimuthalVelocityMPerSecond=100.0,
            dustSurfaceDensityProfileKgM2=[5.0] * 8,
            dustRadialVelocityProfileMPerSecond=[20.0] * 8,
            dustAzimuthalVelocityProfileMPerSecond=[0.0] * 8,
        ),
    )
    areas = solver.areas[:, :, None]
    before_momentum = np.sum(
        (solver.state[:, :, 1:3] + solver.dust_state[:, :, 1:3]) * areas,
        axis=(0, 1),
    )
    dissipated = _apply_drag(
        solver.state, solver.dust_state, solver.radial_centres_m, solver.areas,
        solver.config["stellarMassKg"], solver.config["dustStokesNumber"], 10.0,
    )
    after_momentum = np.sum(
        (solver.state[:, :, 1:3] + solver.dust_state[:, :, 1:3]) * areas,
        axis=(0, 1),
    )
    np.testing.assert_allclose(after_momentum, before_momentum, rtol=1e-12, atol=1e-8)
    assert dissipated > 0.0


@pytest.mark.parametrize(
    "config, state, message",
    [
        ({**BASE, "radialCells": 3}, initial(), "radialCells"),
        (BASE, initial(temperatureK=0.0), "temperatureK"),
        (BASE, initial(surfaceDensityProfileKgM2=[1.0, 2.0]), "match radialCells"),
        (BASE, initial(dustSurfaceDensityProfileKgM2=[1.0, 2.0, -1.0, 4.0, 5.0, 6.0, 7.0, 8.0]), "non-negative"),
    ],
)
def test_python_solver_rejects_invalid_inputs(config, state, message):
    with pytest.raises(ValueError, match=message):
        PolarProtoplanetaryHydro(config, state)
