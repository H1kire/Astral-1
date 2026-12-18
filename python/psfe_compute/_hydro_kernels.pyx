# distutils: language = c++
# cython: language_level=3, boundscheck=False, wraparound=False, cdivision=True

"""C++-compiled Rusanov flux kernel used by the polar hydro solver."""

import numpy as np
cimport numpy as cnp
from libc.math cimport isfinite


def rusanov_flux(
    const double[:, ::1] left_state,
    const double[:, ::1] right_state,
    const double[:, ::1] left_flux,
    const double[:, ::1] right_flux,
    const double[::1] max_wave_speed,
):
    cdef Py_ssize_t cells = left_state.shape[0]
    cdef Py_ssize_t variables = left_state.shape[1]
    cdef Py_ssize_t i, j
    cdef double speed
    if right_state.shape[0] != cells or left_flux.shape[0] != cells or right_flux.shape[0] != cells:
        raise ValueError("Rusanov state/flux cell counts differ.")
    if right_state.shape[1] != variables or left_flux.shape[1] != variables or right_flux.shape[1] != variables:
        raise ValueError("Rusanov state/flux variable counts differ.")
    if max_wave_speed.shape[0] != cells:
        raise ValueError("max_wave_speed must have one value per interface.")
    cdef cnp.ndarray[cnp.float64_t, ndim=2] output = np.empty((cells, variables), dtype=np.float64)
    cdef double[:, ::1] out_view = output
    for i in range(cells):
        speed = max_wave_speed[i]
        if not isfinite(speed) or speed < 0.0:
            raise ValueError("Rusanov wave speeds must be finite and non-negative.")
        for j in range(variables):
            out_view[i, j] = 0.5 * (left_flux[i, j] + right_flux[i, j]) - 0.5 * speed * (
                right_state[i, j] - left_state[i, j]
            )
    return output
