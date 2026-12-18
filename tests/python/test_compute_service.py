from __future__ import annotations

import pytest

from psfe_compute.service import PROTOCOL_VERSION, execute_hydrodynamics


def request():
    return {
        "protocolVersion": PROTOCOL_VERSION,
        "config": {
            "radialCells": 8,
            "azimuthalCells": 8,
            "innerRadiusM": 1.0e10,
            "outerRadiusM": 2.0e10,
            "stellarMassKg": 1.0e20,
            "maximumTimeStepSeconds": 100.0,
        },
        "initial": {"surfaceDensityKgM2": 10.0, "temperatureK": 100.0},
        "durationSeconds": 1.0,
    }


def test_service_executes_python_hydro_and_returns_stage_boundary_profiles():
    result = execute_hydrodynamics(request())
    assert result["protocolVersion"] == PROTOCOL_VERSION
    assert result["backend"] == "python-numba-cython"
    assert len(result["radialGasSurfaceDensityKgM2"]) == 8
    assert len(result["radialDustSurfaceDensityKgM2"]) == 8
    assert result["diagnostics"]["elapsedTimeSeconds"] == pytest.approx(1.0)
    assert result["diagnostics"]["gasMassKg"] > 0.0


def test_service_rejects_wrong_protocol_version():
    payload = request()
    payload["protocolVersion"] = PROTOCOL_VERSION + 1
    with pytest.raises(ValueError, match="protocolVersion"):
        execute_hydrodynamics(payload)


@pytest.mark.parametrize("duration", [0, -1, float("nan"), float("inf")])
def test_service_rejects_invalid_duration(duration):
    payload = request()
    payload["durationSeconds"] = duration
    with pytest.raises(ValueError, match="durationSeconds"):
        execute_hydrodynamics(payload)
