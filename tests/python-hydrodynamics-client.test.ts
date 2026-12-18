import { describe, expect, it, vi } from "vitest";
import {
  advanceHydrodynamicsWithPython,
  checkPythonHydroBridge,
  PythonHydroBridgeError
} from "../src/formation/python-hydrodynamics-client";

const request = {
  config: {
    radialCells: 4, azimuthalCells: 8,
    innerRadiusM: 1e10, outerRadiusM: 2e10, stellarMassKg: 1e20
  },
  initial: { surfaceDensityKgM2: 10, temperatureK: 100 },
  durationSeconds: 1
};
const response = () => ({
  protocolVersion: 1,
  backend: "python-numba-cython" as const,
  diagnostics: {
    elapsedTimeSeconds: 1, gasMassKg: 1, initialGasMassKg: 1,
    innerBoundaryMassLossKg: 0, outerBoundaryMassLossKg: 0,
    massConservationErrorKg: 0, totalEnergyJ: 1,
    minimumSurfaceDensityKgM2: 1, minimumPressurePa: 1,
    maximumMachNumber: 0, radialCells: 4, azimuthalCells: 8,
    dustMassKg: 0.01, initialDustMassKg: 0.01,
    dustMassConservationErrorKg: 0, innerDustBoundaryMassLossKg: 0,
    outerDustBoundaryMassLossKg: 0, maximumDustToGasRatio: 0.01,
    viscousHeatingEnergyJ: 0, radiatedEnergyJ: 0, dragDissipationEnergyJ: 0
  },
  radialGasSurfaceDensityKgM2: [10, 10, 10, 10],
  radialDustSurfaceDensityKgM2: [0.1, 0.1, 0.1, 0.1]
});

describe("browser-to-Python PSFE bridge", () => {
  it("checks worker readiness and protocol version", async () => {
    const fetcher = vi.fn().mockResolvedValue({
      ok: true, json: async () => ({ protocolVersion: 1, status: "ready" })
    });
    await expect(checkPythonHydroBridge("http://127.0.0.1:8765", fetcher as typeof fetch))
      .resolves.toBe(true);
  });
  it("sends one complete hydro stage and validates returned radial profiles", async () => {
    const fetcher = vi.fn().mockResolvedValue({ ok: true, json: async () => response() });
    const result = await advanceHydrodynamicsWithPython(
      request, "http://127.0.0.1:8765", fetcher as typeof fetch
    );
    expect(result.backend).toBe("python-numba-cython");
    expect(result.radialGasSurfaceDensityKgM2).toHaveLength(4);
    const body = JSON.parse(fetcher.mock.calls[0][1]?.body as string);
    expect(body.protocolVersion).toBe(1);
    expect(body.durationSeconds).toBe(1);
  });
  it("does not silently fall back when the local worker is unavailable", async () => {
    const fetcher = vi.fn().mockRejectedValue(new Error("connection refused"));
    await expect(advanceHydrodynamicsWithPython(
      request, "http://127.0.0.1:8765", fetcher as typeof fetch
    )).rejects.toBeInstanceOf(PythonHydroBridgeError);
  });
  it("rejects malformed returned profiles", async () => {
    const invalid = { ...response(), radialGasSurfaceDensityKgM2: [10] };
    const fetcher = vi.fn().mockResolvedValue({ ok: true, json: async () => invalid });
    await expect(advanceHydrodynamicsWithPython(
      request, "http://127.0.0.1:8765", fetcher as typeof fetch
    )).rejects.toThrow("radialGasSurfaceDensityKgM2");
  });
});
