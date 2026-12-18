"""Fast deterministic checks used by local runs and GitHub Actions."""

from __future__ import annotations

import numpy as np

from .kernels import conservative_upwind_step, disk_mass
from .linear import implicit_radial_diffusion


def run() -> dict[str, float | bool]:
    edges = np.geomspace(0.1, 100.0, 257, dtype=np.float64)
    sigma = np.exp(-np.log(np.sqrt(edges[:-1] * edges[1:]) / 20.0) ** 2)
    velocity = np.zeros(edges.size, dtype=np.float64)
    velocity[1:-1] = -1.0e-8
    initial_mass = disk_mass(sigma, edges)
    advected = conservative_upwind_step(sigma, edges, velocity, 1.0)
    advected_mass = disk_mass(advected, edges)
    diffused = implicit_radial_diffusion(
        sigma,
        np.full(sigma.size, 1.0e-3, dtype=np.float64),
        edges,
        1.0e5,
    )
    diffused_mass = disk_mass(diffused, edges)
    return {
        "advection_mass_relative_error": abs(advected_mass - initial_mass) / initial_mass,
        "diffusion_mass_relative_error": abs(diffused_mass - initial_mass) / initial_mass,
        "minimum_diffused_density": float(np.min(diffused)),
        "finite": bool(np.all(np.isfinite(diffused))),
    }


if __name__ == "__main__":
    import json

    result = run()
    print(json.dumps(result, sort_keys=True))
    if (
        not result["finite"]
        or result["minimum_diffused_density"] < 0
        or result["advection_mass_relative_error"] > 1e-12
        or result["diffusion_mass_relative_error"] > 1e-10
    ):
        raise SystemExit("PSFE Python numerical self-test failed.")
