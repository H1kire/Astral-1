"""Numba-accelerated, vertically integrated 2-D polar gas/dust hydrodynamics.

State layout is (radial_cell, azimuthal_cell, conserved_variable):
gas = [Sigma, Sigma*vr, Sigma*vphi, total_energy]
dust = [Sigma_d, Sigma_d*vr_d, Sigma_d*vphi_d]
All quantities use SI units. Numerical fluxes are evaluated by the Cython/C++
Rusanov kernel; mesh updates and source terms are Numba-compiled.
"""

from __future__ import annotations

import math
from dataclasses import dataclass
from typing import Any

import numpy as np
from numba import njit

from ._hydro_kernels import rusanov_flux

G = 6.67430e-11
KB = 1.380649e-23
MP = 1.67262192369e-27
SQRT2PI = math.sqrt(2.0 * math.pi)


@njit(cache=True)
def _gas_primitive(u, gamma, density_floor, pressure_floor):
    rho = max(density_floor, u[0])
    vr = u[1] / rho
    vp = u[2] / rho
    kinetic = 0.5 * rho * (vr * vr + vp * vp)
    pressure = max(pressure_floor, (gamma - 1.0) * (u[3] - kinetic))
    sound = math.sqrt(gamma * pressure / rho)
    return rho, vr, vp, pressure, sound


@njit(cache=True)
def _dust_primitive(u):
    rho = max(0.0, u[0])
    if rho > 0.0:
        return rho, u[1] / rho, u[2] / rho
    return 0.0, 0.0, 0.0


@njit(cache=True)
def _gas_flux_data(left, right, direction, gamma, density_floor, pressure_floor):
    rl, vrl, vpl, pl, cl = _gas_primitive(left, gamma, density_floor, pressure_floor)
    rr, vrr, vpr, pr, cr = _gas_primitive(right, gamma, density_floor, pressure_floor)
    fl = np.empty(4, dtype=np.float64)
    fr = np.empty(4, dtype=np.float64)
    if direction == 0:
        fl[0] = rl * vrl
        fl[1] = rl * vrl * vrl + pl
        fl[2] = rl * vrl * vpl
        fl[3] = (left[3] + pl) * vrl
        fr[0] = rr * vrr
        fr[1] = rr * vrr * vrr + pr
        fr[2] = rr * vrr * vpr
        fr[3] = (right[3] + pr) * vrr
        speed = max(abs(vrl) + cl, abs(vrr) + cr)
    else:
        fl[0] = rl * vpl
        fl[1] = rl * vrl * vpl
        fl[2] = rl * vpl * vpl + pl
        fl[3] = (left[3] + pl) * vpl
        fr[0] = rr * vpr
        fr[1] = rr * vrr * vpr
        fr[2] = rr * vpr * vpr + pr
        fr[3] = (right[3] + pr) * vpr
        speed = max(abs(vpl) + cl, abs(vpr) + cr)
    return fl, fr, speed


@njit(cache=True)
def _dust_flux_data(left, right, direction):
    rl, vrl, vpl = _dust_primitive(left)
    rr, vrr, vpr = _dust_primitive(right)
    fl = np.empty(3, dtype=np.float64)
    fr = np.empty(3, dtype=np.float64)
    if direction == 0:
        fl[0], fl[1], fl[2] = rl * vrl, rl * vrl * vrl, rl * vrl * vpl
        fr[0], fr[1], fr[2] = rr * vrr, rr * vrr * vrr, rr * vrr * vpr
        speed = max(abs(vrl), abs(vrr))
    else:
        fl[0], fl[1], fl[2] = rl * vpl, rl * vrl * vpl, rl * vpl * vpl
        fr[0], fr[1], fr[2] = rr * vpr, rr * vrr * vpr, rr * vpr * vpr
        speed = max(abs(vpl), abs(vpr))
    return fl, fr, speed


@njit(cache=True)
def _build_gas_interfaces(state, gamma, density_floor, pressure_floor):
    nr, nphi, _ = state.shape
    radial_shape = ((nr + 1) * nphi, 4)
    azimuth_shape = (nr * nphi, 4)
    r_left = np.empty(radial_shape, dtype=np.float64)
    r_right = np.empty(radial_shape, dtype=np.float64)
    r_fl = np.empty(radial_shape, dtype=np.float64)
    r_fr = np.empty(radial_shape, dtype=np.float64)
    r_speed = np.empty((radial_shape[0],), dtype=np.float64)
    p_left = np.empty(azimuth_shape, dtype=np.float64)
    p_right = np.empty(azimuth_shape, dtype=np.float64)
    p_fl = np.empty(azimuth_shape, dtype=np.float64)
    p_fr = np.empty(azimuth_shape, dtype=np.float64)
    p_speed = np.empty((azimuth_shape[0],), dtype=np.float64)

    for face in range(nr + 1):
        li = max(0, face - 1)
        ri = min(nr - 1, face)
        for j in range(nphi):
            k = face * nphi + j
            left = state[li, j]
            right = state[ri, j]
            r_left[k] = left
            r_right[k] = right
            fl, fr, speed = _gas_flux_data(left, right, 0, gamma, density_floor, pressure_floor)
            r_fl[k], r_fr[k], r_speed[k] = fl, fr, speed

    for i in range(nr):
        for j in range(nphi):
            k = i * nphi + j
            left = state[i, j]
            right = state[i, (j + 1) % nphi]
            p_left[k] = left
            p_right[k] = right
            fl, fr, speed = _gas_flux_data(left, right, 1, gamma, density_floor, pressure_floor)
            p_fl[k], p_fr[k], p_speed[k] = fl, fr, speed
    return r_left, r_right, r_fl, r_fr, r_speed, p_left, p_right, p_fl, p_fr, p_speed


@njit(cache=True)
def _build_dust_interfaces(state):
    nr, nphi, _ = state.shape
    radial_shape = ((nr + 1) * nphi, 3)
    azimuth_shape = (nr * nphi, 3)
    r_left = np.empty(radial_shape, dtype=np.float64)
    r_right = np.empty(radial_shape, dtype=np.float64)
    r_fl = np.empty(radial_shape, dtype=np.float64)
    r_fr = np.empty(radial_shape, dtype=np.float64)
    r_speed = np.empty((radial_shape[0],), dtype=np.float64)
    p_left = np.empty(azimuth_shape, dtype=np.float64)
    p_right = np.empty(azimuth_shape, dtype=np.float64)
    p_fl = np.empty(azimuth_shape, dtype=np.float64)
    p_fr = np.empty(azimuth_shape, dtype=np.float64)
    p_speed = np.empty((azimuth_shape[0],), dtype=np.float64)

    for face in range(nr + 1):
        li = max(0, face - 1)
        ri = min(nr - 1, face)
        for j in range(nphi):
            k = face * nphi + j
            left, right = state[li, j], state[ri, j]
            r_left[k], r_right[k] = left, right
            fl, fr, speed = _dust_flux_data(left, right, 0)
            r_fl[k], r_fr[k], r_speed[k] = fl, fr, speed

    for i in range(nr):
        for j in range(nphi):
            k = i * nphi + j
            left, right = state[i, j], state[i, (j + 1) % nphi]
            p_left[k], p_right[k] = left, right
            fl, fr, speed = _dust_flux_data(left, right, 1)
            p_fl[k], p_fr[k], p_speed[k] = fl, fr, speed
    return r_left, r_right, r_fl, r_fr, r_speed, p_left, p_right, p_fl, p_fr, p_speed


@njit(cache=True)
def _stable_timestep(state, dust, radial_edges, radial_centres, stellar_mass,
                     gamma, density_floor, pressure_floor, cfl, alpha, stokes, max_dt):
    nr, nphi, _ = state.shape
    dphi = 2.0 * math.pi / nphi
    limit = max_dt
    for i in range(nr):
        dr = radial_edges[i + 1] - radial_edges[i]
        radius = radial_centres[i]
        omega = math.sqrt(G * stellar_mass / (radius * radius * radius))
        gravity_limit = 0.05 / omega
        for j in range(nphi):
            gas = state[i, j]
            rho, vr, vp, pressure, sound = _gas_primitive(gas, gamma, density_floor, pressure_floor)
            dust_rho, dust_vr, dust_vp = _dust_primitive(dust[i, j])
            nu = alpha * pressure / rho / max(omega, 1e-30)
            viscous_limit = 0.2 * dr * dr / nu if nu > 0.0 else 1e300
            drag_limit = 0.5 * stokes / omega
            limit = min(
                limit,
                cfl * dr / max(abs(vr) + sound, 1e-30),
                cfl * radius * dphi / max(abs(vp) + sound, 1e-30),
                cfl * dr / max(abs(dust_vr), 1e-30),
                cfl * radius * dphi / max(abs(dust_vp), 1e-30),
                gravity_limit,
                viscous_limit,
                drag_limit,
            )
    return limit


@njit(cache=True)
def _conservative_update(gas, dust, gas_r_flux, gas_phi_flux, dust_r_flux, dust_phi_flux,
                         radial_edges, radial_centres, areas, stellar_mass, gamma,
                         density_floor, pressure_floor, dt):
    nr, nphi, _ = gas.shape
    dphi = 2.0 * math.pi / nphi
    next_gas = np.empty_like(gas)
    next_dust = np.empty_like(dust)
    inner_loss = 0.0
    outer_loss = 0.0
    inner_dust_loss = 0.0
    outer_dust_loss = 0.0

    for j in range(nphi):
        inner_loss -= gas_r_flux[0, j, 0] * radial_edges[0] * dphi * dt
        outer_loss += gas_r_flux[nr, j, 0] * radial_edges[nr] * dphi * dt
        inner_dust_loss -= dust_r_flux[0, j, 0] * radial_edges[0] * dphi * dt
        outer_dust_loss += dust_r_flux[nr, j, 0] * radial_edges[nr] * dphi * dt

    for i in range(nr):
        dr = radial_edges[i + 1] - radial_edges[i]
        radius = radial_centres[i]
        for j in range(nphi):
            area = areas[i, j]
            inner_face = radial_edges[i] * dphi
            outer_face = radial_edges[i + 1] * dphi
            kprev = (j - 1) % nphi
            g = gas[i, j]
            rho, vr, vp, pressure, sound = _gas_primitive(g, gamma, density_floor, pressure_floor)
            for q in range(4):
                updated = g[q] - dt / area * (
                    gas_r_flux[i + 1, j, q] * outer_face
                    - gas_r_flux[i, j, q] * inner_face
                    + (gas_phi_flux[i, j, q] - gas_phi_flux[i, kprev, q]) * dr
                )
                next_gas[i, j, q] = updated
            geometric_radial = (rho * vp * vp + pressure) / radius
            gravity = G * stellar_mass / (radius * radius)
            next_gas[i, j, 1] += dt * (geometric_radial - rho * gravity)
            next_gas[i, j, 2] -= dt * rho * vr * vp / radius
            next_gas[i, j, 3] -= dt * rho * vr * gravity
            if (not math.isfinite(next_gas[i, j, 0]) or not math.isfinite(next_gas[i, j, 1])
                    or not math.isfinite(next_gas[i, j, 2]) or not math.isfinite(next_gas[i, j, 3])
                    or next_gas[i, j, 0] <= 0.0):
                raise ValueError("Hydrodynamic gas state became non-finite or non-positive.")
            kinetic = 0.5 * (next_gas[i, j, 1] ** 2 + next_gas[i, j, 2] ** 2) / next_gas[i, j, 0]
            if next_gas[i, j, 3] - kinetic <= 0.0:
                raise ValueError("Hydrodynamic gas internal energy became non-positive.")

            d = dust[i, j]
            dust_rho, dust_vr, dust_vp = _dust_primitive(d)
            for q in range(3):
                next_dust[i, j, q] = d[q] - dt / area * (
                    dust_r_flux[i + 1, j, q] * outer_face
                    - dust_r_flux[i, j, q] * inner_face
                    + (dust_phi_flux[i, j, q] - dust_phi_flux[i, kprev, q]) * dr
                )
            next_dust[i, j, 1] += dt * (dust_rho * dust_vp * dust_vp / radius - dust_rho * gravity)
            next_dust[i, j, 2] -= dt * dust_rho * dust_vr * dust_vp / radius
            if (not math.isfinite(next_dust[i, j, 0]) or not math.isfinite(next_dust[i, j, 1])
                    or not math.isfinite(next_dust[i, j, 2]) or next_dust[i, j, 0] < -1e-12):
                raise ValueError("Hydrodynamic dust state became non-finite or negative.")
            if next_dust[i, j, 0] <= 1e-30:
                next_dust[i, j, 0] = 0.0
                next_dust[i, j, 1] = 0.0
                next_dust[i, j, 2] = 0.0
    return next_gas, next_dust, inner_loss, outer_loss, inner_dust_loss, outer_dust_loss


@njit(cache=True)
def _apply_viscosity_cooling(gas, radial_edges, radial_centres, areas, irradiation,
                             stellar_mass, gamma, alpha, cooling_beta, mean_molecular_weight,
                             dt, pressure_floor):
    nr, nphi, _ = gas.shape
    dphi = 2.0 * math.pi / nphi
    torque = np.zeros((nr + 1, nphi), dtype=np.float64)
    viscous_energy = 0.0
    radiated_energy = 0.0

    if alpha > 0.0:
        for j in range(nphi):
            for i in range(1, nr):
                left = gas[i - 1, j]
                right = gas[i, j]
                rl, _, vpl, pl, _ = _gas_primitive(left, gamma, 1e-300, pressure_floor)
                rr, _, vpr, pr, _ = _gas_primitive(right, gamma, 1e-300, pressure_floor)
                rface = radial_edges[i]
                omega_left = vpl / radial_centres[i - 1]
                omega_right = vpr / radial_centres[i]
                gradient = (omega_right - omega_left) / (radial_centres[i] - radial_centres[i - 1])
                sigma = 0.5 * (rl + rr)
                sound2 = 0.5 * (pl / rl + pr / rr)
                omega = math.sqrt(G * stellar_mass / (rface * rface * rface))
                nu = alpha * sound2 / omega
                # Outward angular-momentum flux is -2πr²τ_rφ; Keplerian shear has dΩ/dr < 0.
                tau = -sigma * nu * rface * gradient
                torque[i, j] = rface * rface * tau * dphi

    for i in range(nr):
        radius = radial_centres[i]
        omega = math.sqrt(G * stellar_mass / (radius * radius * radius))
        cooling_time = cooling_beta / omega
        for j in range(nphi):
            u = gas[i, j]
            rho, vr, vp, pressure, sound = _gas_primitive(u, gamma, 1e-300, pressure_floor)
            area = areas[i, j]
            u[2] += dt * (torque[i, j] - torque[i + 1, j]) / (area * radius)
            if alpha > 0.0:
                if i > 0:
                    _, _, left_vp, _, _ = _gas_primitive(gas[i - 1, j], gamma, 1e-300, pressure_floor)
                    left_omega = left_vp / radial_centres[i - 1]
                    left_r = radial_centres[i - 1]
                else:
                    left_omega, left_r = vp / radius, radius
                if i + 1 < nr:
                    _, _, right_vp, _, _ = _gas_primitive(gas[i + 1, j], gamma, 1e-300, pressure_floor)
                    right_omega = right_vp / radial_centres[i + 1]
                    right_r = radial_centres[i + 1]
                else:
                    right_omega, right_r = vp / radius, radius
                shear = radius * (right_omega - left_omega) / max(right_r - left_r, 1.0)
                nu = alpha * pressure / rho / omega
                heating = rho * nu * shear * shear
                u[3] += dt * heating
                viscous_energy += dt * heating * area

            kinetic = 0.5 * (u[1] * u[1] + u[2] * u[2]) / u[0]
            internal = max(pressure_floor / (gamma - 1.0), u[3] - kinetic)
            equilibrium_pressure = rho * KB * irradiation[i] / (mean_molecular_weight * MP)
            equilibrium_internal = equilibrium_pressure / (gamma - 1.0)
            relaxed_internal = equilibrium_internal + (internal - equilibrium_internal) * math.exp(-dt / cooling_time)
            energy_change = relaxed_internal - internal
            u[3] += energy_change
            radiated_energy -= energy_change * area
    return viscous_energy, radiated_energy


@njit(cache=True)
def _apply_drag(gas, dust, radial_centres, areas, stellar_mass, stokes, dt):
    nr, nphi, _ = gas.shape
    dissipated_total = 0.0
    for i in range(nr):
        radius = radial_centres[i]
        omega = math.sqrt(G * stellar_mass / (radius * radius * radius))
        stopping_time = stokes / omega
        for j in range(nphi):
            g = gas[i, j]
            d = dust[i, j]
            sigma_g, sigma_d = g[0], d[0]
            if sigma_g <= 0.0 or sigma_d <= 0.0:
                continue
            eps = sigma_d / sigma_g
            vg_r, vg_p = g[1] / sigma_g, g[2] / sigma_g
            vd_r, vd_p = d[1] / sigma_d, d[2] / sigma_d
            bary_r = (vg_r + eps * vd_r) / (1.0 + eps)
            bary_p = (vg_p + eps * vd_p) / (1.0 + eps)
            decay = math.exp(-dt * (1.0 + eps) / stopping_time)
            rel_r, rel_p = (vd_r - vg_r) * decay, (vd_p - vg_p) * decay
            next_vg_r = bary_r - eps * rel_r / (1.0 + eps)
            next_vg_p = bary_p - eps * rel_p / (1.0 + eps)
            next_vd_r = bary_r + rel_r / (1.0 + eps)
            next_vd_p = bary_p + rel_p / (1.0 + eps)
            before = 0.5 * sigma_g * (vg_r * vg_r + vg_p * vg_p) + 0.5 * sigma_d * (vd_r * vd_r + vd_p * vd_p)
            after = 0.5 * sigma_g * (next_vg_r * next_vg_r + next_vg_p * next_vg_p) + 0.5 * sigma_d * (next_vd_r * next_vd_r + next_vd_p * next_vd_p)
            dissipated = max(0.0, before - after)
            g[1], g[2] = sigma_g * next_vg_r, sigma_g * next_vg_p
            g[3] += dissipated
            d[1], d[2] = sigma_d * next_vd_r, sigma_d * next_vd_p
            dissipated_total += dissipated * areas[i, j]
    return dissipated_total


@njit(cache=True)
def _diagnostic_reductions(gas, dust, areas, gamma, density_floor, pressure_floor):
    nr, nphi, _ = gas.shape
    gas_mass = 0.0
    dust_mass = 0.0
    energy = 0.0
    min_rho = 1e300
    min_pressure = 1e300
    max_mach = 0.0
    max_ratio = 0.0
    for i in range(nr):
        for j in range(nphi):
            g, d, area = gas[i, j], dust[i, j], areas[i, j]
            rho, vr, vp, pressure, sound = _gas_primitive(g, gamma, density_floor, pressure_floor)
            gas_mass += g[0] * area
            dust_mass += d[0] * area
            energy += g[3] * area
            min_rho = min(min_rho, rho)
            min_pressure = min(min_pressure, pressure)
            max_mach = max(max_mach, math.sqrt(vr * vr + vp * vp) / sound)
            max_ratio = max(max_ratio, d[0] / max(g[0], density_floor))
    return gas_mass, dust_mass, energy, min_rho, min_pressure, max_mach, max_ratio


@dataclass(frozen=True)
class PolarHydroDiagnostics:
    elapsedTimeSeconds: float
    gasMassKg: float
    initialGasMassKg: float
    innerBoundaryMassLossKg: float
    outerBoundaryMassLossKg: float
    massConservationErrorKg: float
    totalEnergyJ: float
    minimumSurfaceDensityKgM2: float
    minimumPressurePa: float
    maximumMachNumber: float
    radialCells: int
    azimuthalCells: int
    dustMassKg: float
    initialDustMassKg: float
    dustMassConservationErrorKg: float
    innerDustBoundaryMassLossKg: float
    outerDustBoundaryMassLossKg: float
    maximumDustToGasRatio: float
    viscousHeatingEnergyJ: float
    radiatedEnergyJ: float
    dragDissipationEnergyJ: float


class PolarProtoplanetaryHydro:
    """Python equivalent of the TypeScript polar solver.

    Public config and initial-state keys intentionally match the TypeScript
    constructor so the orchestration layer can migrate without unit conversion.
    """

    def __init__(self, config: dict[str, Any], initial: dict[str, Any]):
        self.config = self._validate_config(config, initial)
        c = self.config
        self.mu = float(initial.get("meanMolecularWeight", 2.34))
        nr, nphi = c["radialCells"], c["azimuthalCells"]
        self.radial_edges_m = np.geomspace(c["innerRadiusM"], c["outerRadiusM"], nr + 1, dtype=np.float64)
        self.azimuthal_edges_rad = np.linspace(0.0, 2.0 * math.pi, nphi + 1, dtype=np.float64)
        self.radial_centres_m = np.sqrt(self.radial_edges_m[:-1] * self.radial_edges_m[1:])
        self.azimuthal_centres_rad = 0.5 * (self.azimuthal_edges_rad[:-1] + self.azimuthal_edges_rad[1:])
        annulus = 0.5 * (self.radial_edges_m[1:] ** 2 - self.radial_edges_m[:-1] ** 2) * (2.0 * math.pi / nphi)
        self.areas = np.repeat(annulus[:, None], nphi, axis=1)
        self.state = np.empty((nr, nphi, 4), dtype=np.float64)
        self.dust_state = np.empty((nr, nphi, 3), dtype=np.float64)

        sigma = self._profile(initial, "surfaceDensityProfileKgM2", initial["surfaceDensityKgM2"], nr, positive=True)
        temperature = self._profile(initial, "temperatureProfileK", initial["temperatureK"], nr, positive=True)
        vr = self._profile(initial, "radialVelocityProfileMPerSecond", initial.get("radialVelocityMPerSecond", 0.0), nr)
        vp = self._profile(initial, "azimuthalVelocityProfileMPerSecond", initial.get("azimuthalVelocityMPerSecond", 0.0), nr)
        dust_sigma = self._profile(initial, "dustSurfaceDensityProfileKgM2", None, nr, nonnegative=True)
        dust_vr = self._profile(initial, "dustRadialVelocityProfileMPerSecond", None, nr)
        dust_vp = self._profile(initial, "dustAzimuthalVelocityProfileMPerSecond", None, nr)

        for i in range(nr):
            pressure = sigma[i] * KB * temperature[i] / (self.mu * MP)
            kinetic = 0.5 * sigma[i] * (vr[i] ** 2 + vp[i] ** 2)
            self.state[i, :, 0] = sigma[i]
            self.state[i, :, 1] = sigma[i] * vr[i]
            self.state[i, :, 2] = sigma[i] * vp[i]
            self.state[i, :, 3] = pressure / (c["adiabaticIndex"] - 1.0) + kinetic
            ds = sigma[i] / c["gasToDustRatio"] if dust_sigma is None else dust_sigma[i]
            dvr = vr[i] if dust_vr is None else dust_vr[i]
            dvp = vp[i] if dust_vp is None else dust_vp[i]
            self.dust_state[i, :, 0] = ds
            self.dust_state[i, :, 1] = ds * dvr
            self.dust_state[i, :, 2] = ds * dvp

        self.elapsed = 0.0
        self.inner_loss = 0.0
        self.outer_loss = 0.0
        self.inner_dust_loss = 0.0
        self.outer_dust_loss = 0.0
        self.viscous_heating = 0.0
        self.radiated = 0.0
        self.drag_dissipation = 0.0
        d = _diagnostic_reductions(self.state, self.dust_state, self.areas, c["adiabaticIndex"], c["densityFloorKgM2"], c["pressureFloorPa"])
        self.initial_mass, self.initial_dust_mass = d[0], d[1]

    @staticmethod
    def _positive(value: float, name: str) -> float:
        number = float(value)
        if not math.isfinite(number) or number <= 0.0:
            raise ValueError(f"{name} must be finite and positive.")
        return number

    @classmethod
    def _profile(cls, initial, key, default, count, positive=False, nonnegative=False):
        raw = initial.get(key)
        if raw is None:
            if default is None:
                return None
            values = np.full(count, float(default), dtype=np.float64)
        else:
            values = np.ascontiguousarray(raw, dtype=np.float64)
            if values.ndim != 1 or values.size != count:
                raise ValueError(f"{key} must match radialCells.")
        if not np.all(np.isfinite(values)):
            raise ValueError(f"{key} must contain only finite values.")
        if positive and np.any(values <= 0.0):
            raise ValueError(f"{key} contains an invalid value; values must be positive.")
        if nonnegative and np.any(values < 0.0):
            raise ValueError(f"{key} contains an invalid value; values must be non-negative.")
        return values

    @classmethod
    def _validate_config(cls, config, initial):
        nr = config.get("radialCells")
        nphi = config.get("azimuthalCells")
        if not isinstance(nr, int) or nr < 4:
            raise ValueError("radialCells must be an integer >= 4.")
        if not isinstance(nphi, int) or nphi < 4:
            raise ValueError("azimuthalCells must be an integer >= 4.")
        inner = cls._positive(config.get("innerRadiusM"), "innerRadiusM")
        outer = cls._positive(config.get("outerRadiusM"), "outerRadiusM")
        stellar = cls._positive(config.get("stellarMassKg"), "stellarMassKg")
        if outer <= inner:
            raise ValueError("outerRadiusM must exceed innerRadiusM.")
        gamma = float(config.get("adiabaticIndex", 1.4))
        cfl = float(config.get("cfl", 0.35))
        density_floor = cls._positive(config.get("densityFloorKgM2", 1e-12), "densityFloorKgM2")
        pressure_floor = cls._positive(config.get("pressureFloorPa", 1e-12), "pressureFloorPa")
        max_dt = cls._positive(config.get("maximumTimeStepSeconds", 1e300), "maximumTimeStepSeconds")
        alpha = float(config.get("alphaViscosity", 0.0))
        beta = cls._positive(config.get("coolingTimeOrbits", 1.0), "coolingTimeOrbits")
        irradiation = cls._positive(config.get("irradiationTemperatureK", 10.0), "irradiationTemperatureK")
        stokes = float(config.get("dustStokesNumber", 0.01))
        ratio = cls._positive(config.get("gasToDustRatio", 100.0), "gasToDustRatio")
        if not (1.0 < gamma <= 2.0):
            raise ValueError("adiabaticIndex must be in (1, 2].")
        if not (0.0 < cfl <= 0.45):
            raise ValueError("cfl must be in (0, 0.45].")
        if not math.isfinite(alpha) or not (0.0 <= alpha <= 1.0):
            raise ValueError("alphaViscosity must be in [0, 1].")
        if not math.isfinite(stokes) or not (0.0 < stokes <= 1.0):
            raise ValueError("dustStokesNumber must be in (0, 1].")
        profile = np.asarray(config.get("irradiationTemperatureProfileK", []), dtype=np.float64)
        if profile.size == 0:
            profile = np.full(nr, irradiation, dtype=np.float64)
        if profile.ndim != 1 or profile.size != nr or not np.all(np.isfinite(profile)) or np.any(profile <= 0):
            raise ValueError("irradiationTemperatureProfileK must contain radialCells positive finite values.")
        mu = cls._positive(initial.get("meanMolecularWeight", 2.34), "meanMolecularWeight")
        cls._positive(initial.get("surfaceDensityKgM2"), "initial.surfaceDensityKgM2")
        cls._positive(initial.get("temperatureK"), "initial.temperatureK")
        return {
            "radialCells": nr, "azimuthalCells": nphi, "innerRadiusM": inner,
            "outerRadiusM": outer, "stellarMassKg": stellar, "adiabaticIndex": gamma,
            "cfl": cfl, "densityFloorKgM2": density_floor, "pressureFloorPa": pressure_floor,
            "maximumTimeStepSeconds": max_dt, "alphaViscosity": alpha, "coolingTimeOrbits": beta,
            "irradiationTemperatureK": irradiation, "irradiationTemperatureProfileK": profile,
            "dustStokesNumber": stokes, "gasToDustRatio": ratio, "meanMolecularWeight": mu,
        }

    def _step_limit(self):
        c = self.config
        return _stable_timestep(
            self.state, self.dust_state, self.radial_edges_m, self.radial_centres_m,
            c["stellarMassKg"], c["adiabaticIndex"], c["densityFloorKgM2"],
            c["pressureFloorPa"], c["cfl"], c["alphaViscosity"],
            c["dustStokesNumber"], c["maximumTimeStepSeconds"],
        )

    def _step(self, dt):
        c = self.config
        gamma, density_floor, pressure_floor = c["adiabaticIndex"], c["densityFloorKgM2"], c["pressureFloorPa"]
        gas_data = _build_gas_interfaces(self.state, gamma, density_floor, pressure_floor)
        dust_data = _build_dust_interfaces(self.dust_state)
        gas_radial = rusanov_flux(*gas_data[:4], gas_data[4]).reshape((c["radialCells"] + 1, c["azimuthalCells"], 4))
        gas_phi = rusanov_flux(*gas_data[5:9], gas_data[9]).reshape((c["radialCells"], c["azimuthalCells"], 4))
        dust_radial = rusanov_flux(*dust_data[:4], dust_data[4]).reshape((c["radialCells"] + 1, c["azimuthalCells"], 3))
        dust_phi = rusanov_flux(*dust_data[5:9], dust_data[9]).reshape((c["radialCells"], c["azimuthalCells"], 3))
        updated = _conservative_update(
            self.state, self.dust_state, gas_radial, gas_phi, dust_radial, dust_phi,
            self.radial_edges_m, self.radial_centres_m, self.areas, c["stellarMassKg"],
            gamma, density_floor, pressure_floor, dt,
        )
        self.state, self.dust_state = updated[0], updated[1]
        self.inner_loss += updated[2]
        self.outer_loss += updated[3]
        self.inner_dust_loss += updated[4]
        self.outer_dust_loss += updated[5]
        heating, radiation = _apply_viscosity_cooling(
            self.state, self.radial_edges_m, self.radial_centres_m, self.areas,
            c["irradiationTemperatureProfileK"], c["stellarMassKg"], gamma,
            c["alphaViscosity"], c["coolingTimeOrbits"], self.mu, dt, pressure_floor,
        )
        self.viscous_heating += heating
        self.radiated += radiation
        self.drag_dissipation += _apply_drag(
            self.state, self.dust_state, self.radial_centres_m, self.areas,
            c["stellarMassKg"], c["dustStokesNumber"], dt,
        )
        if not np.all(np.isfinite(self.state)) or np.any(self.state[:, :, 0] <= 0.0):
            raise FloatingPointError("Hydrodynamic state became non-physical; reduce timestep or refine mesh.")
        if not np.all(np.isfinite(self.dust_state)) or np.any(self.dust_state[:, :, 0] < 0.0):
            raise FloatingPointError("Dust hydrodynamic state became non-physical.")

    def advance(self, duration_seconds: float) -> PolarHydroDiagnostics:
        duration = self._positive(duration_seconds, "durationSeconds")
        remaining = duration
        steps = 0
        while remaining > max(1e-12, duration * 1e-13):
            steps += 1
            if steps > 2_000_000:
                raise RuntimeError("Hydrodynamic integration exceeded the substep safety limit.")
            dt = min(remaining, self.config["maximumTimeStepSeconds"], self._step_limit())
            if not math.isfinite(dt) or dt <= 0.0:
                raise FloatingPointError("Hydrodynamic solver produced an invalid timestep.")
            self._step(dt)
            self.elapsed += dt
            remaining -= dt
        return self.diagnostics

    @property
    def diagnostics(self) -> PolarHydroDiagnostics:
        c = self.config
        gas_mass, dust_mass, energy, min_rho, min_pressure, max_mach, max_ratio = _diagnostic_reductions(
            self.state, self.dust_state, self.areas, c["adiabaticIndex"],
            c["densityFloorKgM2"], c["pressureFloorPa"],
        )
        return PolarHydroDiagnostics(
            self.elapsed, gas_mass, self.initial_mass, self.inner_loss, self.outer_loss,
            self.initial_mass - gas_mass - self.inner_loss - self.outer_loss,
            energy, min_rho, min_pressure, max_mach, c["radialCells"], c["azimuthalCells"],
            dust_mass, self.initial_dust_mass,
            self.initial_dust_mass - dust_mass - self.inner_dust_loss - self.outer_dust_loss,
            self.inner_dust_loss, self.outer_dust_loss, max_ratio,
            self.viscous_heating, self.radiated, self.drag_dissipation,
        )

    def radial_average_surface_density_kg_m2(self) -> np.ndarray:
        return np.mean(self.state[:, :, 0], axis=1)

    def radial_average_dust_surface_density_kg_m2(self) -> np.ndarray:
        return np.mean(self.dust_state[:, :, 0], axis=1)

    def cell(self, i: int, j: int) -> dict[str, float]:
        nr, nphi = self.config["radialCells"], self.config["azimuthalCells"]
        if not (0 <= i < nr and 0 <= j < nphi):
            raise IndexError("Cell index is outside the mesh.")
        rho, vr, vp, pressure, sound = _gas_primitive(
            self.state[i, j], self.config["adiabaticIndex"],
            self.config["densityFloorKgM2"], self.config["pressureFloorPa"],
        )
        return {
            "surfaceDensityKgM2": rho,
            "radialVelocityMPerSecond": vr,
            "azimuthalVelocityMPerSecond": vp,
            "pressurePa": pressure,
            "temperatureK": pressure / rho * self.mu * MP / KB,
        }
