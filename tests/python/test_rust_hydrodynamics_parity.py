from __future__ import annotations

import json
import math
import shutil
import subprocess
from dataclasses import asdict
from pathlib import Path

import numpy as np
import pytest

from psfe_compute.polar_hydrodynamics import PolarProtoplanetaryHydro

G = 6.67430e-11
SOLAR_MASS_KG = 1.98847e30


def _case() -> tuple[dict, dict, float, list[list[int]]]:
    nr, nphi = 8, 8
    inner, outer = 1.0e10, 2.0e10
    edges = np.geomspace(inner, outer, nr + 1)
    centres = np.sqrt(edges[:-1] * edges[1:])
    sigma = [150.0 * math.exp(-0.12 * i) for i in range(nr)]
    temperature = [140.0 * (r / centres[0]) ** -0.35 for r in centres]
    keplerian = [math.sqrt(G * SOLAR_MASS_KG / r) * 0.999 for r in centres]
    irradiation = [max(15.0, t * 0.8) for t in temperature]
    config = {
        "radialCells": nr,
        "azimuthalCells": nphi,
        "innerRadiusM": inner,
        "outerRadiusM": outer,
        "stellarMassKg": SOLAR_MASS_KG,
        "adiabaticIndex": 1.4,
        "cfl": 0.2,
        "densityFloorKgM2": 1.0e-12,
        "pressureFloorPa": 1.0e-12,
        "maximumTimeStepSeconds": 10.0,
        "alphaViscosity": 2.0e-3,
        "coolingTimeOrbits": 0.2,
        "irradiationTemperatureK": 20.0,
        "irradiationTemperatureProfileK": irradiation,
        "dustStokesNumber": 0.05,
        "gasToDustRatio": 80.0,
    }
    initial = {
        "surfaceDensityKgM2": sigma[0],
        "temperatureK": temperature[0],
        "surfaceDensityProfileKgM2": sigma,
        "temperatureProfileK": temperature,
        "radialVelocityMPerSecond": -1.0,
        "radialVelocityProfileMPerSecond": [-1.0 - 0.1 * i for i in range(nr)],
        "azimuthalVelocityMPerSecond": keplerian[0],
        "azimuthalVelocityProfileMPerSecond": keplerian,
        "dustSurfaceDensityProfileKgM2": [value / 80.0 for value in sigma],
        "dustRadialVelocityProfileMPerSecond": [-5.0 - 0.1 * i for i in range(nr)],
        "dustAzimuthalVelocityProfileMPerSecond": [value - 15.0 for value in keplerian],
        "meanMolecularWeight": 2.34,
    }
    return config, initial, 1000.0, [[0, 0], [3, 4], [7, 7]]


def _close(
    actual: float,
    expected: float,
    field: str,
    rel_tol: float = 2.0e-6,
) -> None:
    assert math.isclose(actual, expected, rel_tol=rel_tol, abs_tol=1.0e-9), (
        f"{field}: Rust={actual:.16g}, Python={expected:.16g}, rel_tol={rel_tol:g}"
    )


def test_rust_solver_matches_python_reference_on_identical_disk_case() -> None:
    cargo = shutil.which("cargo")
    if cargo is None:
        pytest.skip("Rust toolchain is not installed; CI installs it before this parity test.")

    root = Path(__file__).resolve().parents[2]
    config, initial, duration, sample_cells = _case()
    request = {
        "config": config,
        "initial": initial,
        "durationSeconds": duration,
        "sampleCells": sample_cells,
    }
    command = [
        cargo,
        "run",
        "--quiet",
        "--manifest-path",
        str(root / "rust" / "psfe-core" / "Cargo.toml"),
        "--bin",
        "psfe-hydro-probe",
    ]
    completed = subprocess.run(
        command,
        input=json.dumps(request),
        text=True,
        capture_output=True,
        cwd=root,
        timeout=300,
        check=False,
    )
    assert completed.returncode == 0, completed.stderr
    rust = json.loads(completed.stdout)

    reference = PolarProtoplanetaryHydro(config, initial)
    reference.advance(duration)
    expected = asdict(reference.diagnostics)
    actual = rust["snapshot"]["diagnostics"]

    compared = (
        "elapsedTimeSeconds",
        "gasMassKg",
        "initialGasMassKg",
        "innerBoundaryMassLossKg",
        "outerBoundaryMassLossKg",
        "totalEnergyJ",
        "minimumSurfaceDensityKgM2",
        "minimumPressurePa",
        "maximumMachNumber",
        "dustMassKg",
        "initialDustMassKg",
        "innerDustBoundaryMassLossKg",
        "outerDustBoundaryMassLossKg",
        "maximumDustToGasRatio",
        "viscousHeatingEnergyJ",
        "radiatedEnergyJ",
    )
    for field in compared:
        _close(actual[field], expected[field], field)

    # This is a time-integrated diagnostic accumulated in a different floating-point
    # operation order by the two implementations; keep a tight but realistic tolerance.
    _close(
        actual["dragDissipationEnergyJ"],
        expected["dragDissipationEnergyJ"],
        "dragDissipationEnergyJ",
        rel_tol=1.0e-5,
    )

    for field, mass_field in (
        ("massConservationErrorKg", "initialGasMassKg"),
        ("dustMassConservationErrorKg", "initialDustMassKg"),
    ):
        _close(
            actual[field] / actual[mass_field],
            expected[field] / expected[mass_field],
            f"normalized {field}",
        )

    for field, rust_values, python_values in (
        (
            "gas radial average",
            rust["snapshot"]["radialAverageSurfaceDensityKgM2"],
            reference.radial_average_surface_density_kg_m2(),
        ),
        (
            "dust radial average",
            rust["snapshot"]["radialAverageDustSurfaceDensityKgM2"],
            reference.radial_average_dust_surface_density_kg_m2(),
        ),
    ):
        assert len(rust_values) == len(python_values), field
        for index, (actual_value, expected_value) in enumerate(zip(rust_values, python_values)):
            _close(actual_value, float(expected_value), f"{field}[{index}]")

    for sample, expected_cell in zip(rust["cells"], sample_cells):
        i, j = expected_cell
        assert [sample["i"], sample["j"]] == expected_cell
        python_cell = reference.cell(i, j)
        for field, expected_value in python_cell.items():
            _close(sample["state"][field], expected_value, f"cell({i},{j}).{field}")
