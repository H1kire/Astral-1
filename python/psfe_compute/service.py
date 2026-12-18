"""Loopback HTTP bridge between the browser client and native PSFE kernels.

Run with: python -m psfe_compute.service
The server binds only to 127.0.0.1; it is not an internet-facing service.
"""
from __future__ import annotations

import json
import math
from dataclasses import asdict
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from typing import Any

from .polar_hydrodynamics import PolarProtoplanetaryHydro

HOST = "127.0.0.1"
PORT = 8765
PROTOCOL_VERSION = 1
MAX_REQUEST_BYTES = 8 * 1024 * 1024
ALLOWED_ORIGINS = {
    "https://h1kire.github.io",
    "http://localhost:5173",
    "http://127.0.0.1:5173",
    "http://localhost:4173",
    "http://127.0.0.1:4173",
}


def execute_hydrodynamics(payload: dict[str, Any]) -> dict[str, Any]:
    if payload.get("protocolVersion") != PROTOCOL_VERSION:
        raise ValueError(f"Unsupported protocolVersion; expected {PROTOCOL_VERSION}.")
    config = payload.get("config")
    initial = payload.get("initial")
    duration = payload.get("durationSeconds")
    if not isinstance(config, dict) or not isinstance(initial, dict):
        raise ValueError("config and initial must be objects.")
    if isinstance(duration, bool) or not isinstance(duration, (int, float)) or not math.isfinite(duration) or duration <= 0:
        raise ValueError("durationSeconds must be finite and positive.")

    solver = PolarProtoplanetaryHydro(config, initial)
    diagnostics = solver.advance(float(duration))
    gas = solver.radial_average_surface_density_kg_m2()
    dust = solver.radial_average_dust_surface_density_kg_m2()
    result = {
        "protocolVersion": PROTOCOL_VERSION,
        "backend": "python-numba-cython",
        "diagnostics": asdict(diagnostics),
        "radialGasSurfaceDensityKgM2": gas.tolist(),
        "radialDustSurfaceDensityKgM2": dust.tolist(),
    }
    if not all(math.isfinite(value) for value in result["radialGasSurfaceDensityKgM2"] + result["radialDustSurfaceDensityKgM2"]):
        raise FloatingPointError("The solver returned non-finite radial profiles.")
    return result


class Handler(BaseHTTPRequestHandler):
    server_version = "AstralPSFECompute/1"

    def _origin_allowed(self) -> bool:
        origin = self.headers.get("Origin")
        return origin is None or origin in ALLOWED_ORIGINS

    def _cors(self) -> None:
        origin = self.headers.get("Origin")
        if origin in ALLOWED_ORIGINS:
            self.send_header("Access-Control-Allow-Origin", origin)
        self.send_header("Access-Control-Allow-Methods", "GET, POST, OPTIONS")
        self.send_header("Access-Control-Allow-Headers", "Content-Type")
        self.send_header("Access-Control-Allow-Private-Network", "true")
        self.send_header("Vary", "Origin")

    def _json(self, status: int, value: dict[str, Any]) -> None:
        body = json.dumps(value, separators=(",", ":"), allow_nan=False).encode("utf-8")
        self.send_response(status)
        self.send_header("Content-Type", "application/json; charset=utf-8")
        self.send_header("Content-Length", str(len(body)))
        self._cors()
        self.end_headers()
        self.wfile.write(body)

    def do_OPTIONS(self) -> None:
        if not self._origin_allowed():
            self._json(403, {"error": "Origin is not allowed to access the local PSFE worker."})
            return
        self.send_response(204)
        self._cors()
        self.send_header("Access-Control-Max-Age", "600")
        self.end_headers()

    def do_GET(self) -> None:
        if not self._origin_allowed():
            self._json(403, {"error": "Origin is not allowed to access the local PSFE worker."})
            return
        if self.path == "/health":
            self._json(200, {"protocolVersion": PROTOCOL_VERSION, "status": "ready", "backend": "python-numba-cython"})
            return
        self._json(404, {"error": "Not found."})

    def do_POST(self) -> None:
        if not self._origin_allowed():
            self._json(403, {"error": "Origin is not allowed to access the local PSFE worker."})
            return
        if self.path != "/v1/hydrodynamics/advance":
            self._json(404, {"error": "Not found."})
            return
        length = self.headers.get("Content-Length")
        try:
            size = int(length or "0")
            if size <= 0 or size > MAX_REQUEST_BYTES:
                raise ValueError("Request body size is invalid or exceeds 8 MiB.")
            payload = json.loads(self.rfile.read(size))
            if not isinstance(payload, dict):
                raise ValueError("Request body must be a JSON object.")
            self._json(200, execute_hydrodynamics(payload))
        except (ValueError, TypeError, KeyError, json.JSONDecodeError) as error:
            self._json(400, {"error": str(error)})
        except Exception as error:
            self._json(422, {"error": f"Hydrodynamics failed: {error}"})

    def log_message(self, format: str, *args: Any) -> None:
        # Keep numerical service logs concise and avoid echoing request payloads.
        print(f"[PSFE] {self.address_string()} {format % args}")


def main() -> None:
    server = ThreadingHTTPServer((HOST, PORT), Handler)
    print(f"PSFE Python compute bridge listening on http://{HOST}:{PORT}")
    print("This process is loopback-only; keep it running while using Python compute in the browser.")
    try:
        server.serve_forever()
    except KeyboardInterrupt:
        print("\nStopping PSFE compute bridge.")
    finally:
        server.server_close()


if __name__ == "__main__":
    main()
