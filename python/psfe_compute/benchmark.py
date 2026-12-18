"""Warm-JIT microbenchmarks for the migrated numerical kernels.

Run with: python -m psfe_compute.benchmark
Timings are informational; CI does not enforce machine-dependent speed ratios.
"""

from __future__ import annotations

import json
import time

import numpy as np

from .kernels import annulus_areas

def _python_annulus_areas(edges: np.ndarray) -> list[float]:
    return [
        np.pi * (edges[i + 1] ** 2 - edges[i] ** 2)
        for i in range(edges.size - 1)
    ]


def _measure(callable_, repeats: int) -> float:
    start = time.perf_counter()
    for _ in range(repeats):
        callable_()
    return (time.perf_counter() - start) / repeats


def run() -> dict[str, float | int]:
    edges = np.geomspace(0.05, 250.0, 32_769, dtype=np.float64)
    # Exclude Numba's first-call compilation from steady-state measurements.
    annulus_areas(edges)
    repeats = 100
    python_seconds = _measure(lambda: _python_annulus_areas(edges), repeats)
    numba_seconds = _measure(lambda: annulus_areas(edges), repeats)
    numpy_seconds = _measure(
        lambda: np.pi * (edges[1:] ** 2 - edges[:-1] ** 2),
        repeats,
    )
    return {
        "radial_cells": int(edges.size - 1),
        "repeats": repeats,
        "python_loop_seconds": python_seconds,
        "numba_kernel_seconds": numba_seconds,
        "numpy_vectorized_seconds": numpy_seconds,
        "numba_vs_python_speedup": python_seconds / max(numba_seconds, 1e-15),
        "numpy_vs_python_speedup": python_seconds / max(numpy_seconds, 1e-15),
    }


if __name__ == "__main__":
    print(json.dumps(run(), indent=2, sort_keys=True))
