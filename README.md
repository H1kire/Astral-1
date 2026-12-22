# Astral-1

A browser-based Solar System simulation built with TypeScript, Three.js and WebGPU.

## Current architecture
- TypeScript strict + Vite.
- Three.js WebGPURenderer, initialized asynchronously; WebGPU is preferred where supported, with the renderer's WebGL2 backend fallback.
- SI-based astronomy catalogue and AU presentation coordinates.
- Live Sun + eight-planet Newtonian N-body propagation using barycentric initial conditions and a fixed-maximum-step leapfrog integrator.
- Selected major moons use parent-relative Keplerian orbits (curated catalogue, not full satellite N-body dynamics).
- Navigation menu for the Sun, eight planets and selected major moons.
- Smooth camera teleport/focus, cosmetic orbit-line visibility with distance fading, and distance-faded object labels.
- Renderer-independent physics core with Vitest coverage.
- Planetary System Formation Engine (PSFE), a deterministic physical model developed independently from the renderer and live N-body simulation.

## Local development
Node.js 22 recommended:
```
npm install
npm run dev
npm run check
cargo test --manifest-path rust/psfe-core/Cargo.toml
```

PSFE physics is implemented in Rust and compiled to WebAssembly for browser execution in a dedicated worker. TypeScript files under `src/formation` are only typed WASM adapters and worker glue; the legacy TypeScript formation solver has been retired. Run the Rust test suite with `cargo test --manifest-path rust/psfe-core/Cargo.toml`.

## Physics scope and accuracy
The live planetary clock integrates the Sun and eight major planets together with Newtonian mutual gravity using a barycentric initial state derived from J2000-style compact orbital elements. The integrator uses a leapfrog (kick-drift-kick / velocity-Verlet) scheme with a maximum timestep of six hours. This is a real interacting N-body model, but it is not a precision ephemeris: the initial elements are compact approximations, no relativistic corrections or planetary figure effects are included, and no comparison against JPL Horizons has yet been performed. Selected moons are propagated on parent-relative Keplerian orbits and are not yet part of the mutual N-body integration.

## Rendering scope
The current milestone intentionally keeps plain untextured spheres. Planet surface textures, terrain, atmospheres, clouds, rings, bloom and post-processing are excluded for now. Orbit paths are cosmetic overlays and are not the authoritative N-body trajectory.

## Planetary System Formation Engine (PSFE)
PSFE is a deterministic, renderer-independent Rust physical model. Its output is intended to become the initial condition for the game’s planetary-system simulation. The Rust core is compiled to WebAssembly and runs off the rendering thread; formation calculations do not run inside the rendering loop.

- [Stage 1 — Disk physical foundation](docs/PSFE-STAGE-1.md)
- [Stage 2 — Disk evolution](docs/PSFE-STAGE-2.md)
- [Stage 3 — Solid body formation](docs/PSFE-STAGE-3.md)
- [Stage 4 — Protoplanet growth and accretion](docs/PSFE-STAGE-4.md)
- [Stage 5 — Physical planetary classification](docs/PSFE-STAGE-5.md)
- [Stage 6A — Gas-driven migration and resonance capture](docs/PSFE-STAGE-6A.md)
- [Stage 6B — Direct gravitational encounters](docs/PSFE-STAGE-6B.md)
- [Stage 7A — Differentiated planetary interiors](docs/PSFE-STAGE-7A.md)
- [Stage 7B — Atmospheric acquisition and evolution](docs/PSFE-STAGE-7B.md)
- [Stage 7C — Planetary thermal evolution](docs/PSFE-STAGE-7C.md)
- [Stage 8A — Satellite formation from circumplanetary disks](docs/PSFE-STAGE-8A.md)
- [Stage 8B — Impact-generated satellites](docs/PSFE-STAGE-8B-IMPACTS.md)
- [Stage 8B — Dissipative gravitational capture](docs/PSFE-STAGE-8B-CAPTURE.md)
- [Stage 8C — Tidal satellite evolution](docs/PSFE-STAGE-8C.md)
- [Stage 8D — Ring spreading and moon accretion](docs/PSFE-STAGE-8D.md)
- [Stage 8E — Small-body reservoirs](docs/PSFE-STAGE-8E.md)
- [Stage 9A — Final system assembly](docs/PSFE-STAGE-9A.md)
- [Stage 9B — N-body transfer](docs/PSFE-STAGE-9B.md)
- [Stage 9C — Formation archive and reproducibility](docs/PSFE-STAGE-9C.md)
- [Stage 9D — Stellar evolution to the endpoint](docs/PSFE-STAGE-9D.md)
- [Stage 10A — Solar System calibration benchmark](docs/PSFE-STAGE-10A.md)
- [Stage 10B — Global formation orchestrator and Solar System trial](docs/PSFE-STAGE-10B.md)
- [PSFE Stage 10C-1 — conservative planetary gas sinks](docs/PSFE-STAGE-10C-1.md)
- [PSFE Stage 10C-2 — time-resolved disk/planet gas coupling](docs/PSFE-STAGE-10C-2.md)
- [PSFE Stage 10C-3 — global integration of time-resolved gas capture](docs/PSFE-STAGE-10C-3.md)
- [PSFE Stage 10C-4 — hydrodynamically informed envelope accretion limits](docs/PSFE-STAGE-10C-4.md)
- [PSFE Stage 10D-1 — conservative pebble accretion and isolation](docs/PSFE-STAGE-10D-1.md)
- [PSFE Stage 10D-2 — concurrent pebble and gas growth](docs/PSFE-STAGE-10D-2.md)
- [PSFE Stage 10D-3 — grown-pebble radial drift](docs/PSFE-STAGE-10D-3.md)
- [PSFE Stage 10D-4 — physically bounded pressure traps](docs/PSFE-STAGE-10D-4.md)
- [PSFE Stage 10D-5 — shared global gas-flow budget](docs/PSFE-STAGE-10D-5.md)
- [PSFE Stage 10D-6 — disk-mass and gas-flow calibration matrix](docs/PSFE-STAGE-10D-6.md)
- [PSFE Stage 10D-7 — viscous alpha calibration](docs/PSFE-STAGE-10D-7.md)
- [PSFE Stage 10D-8 — selectable local and shared gas supply](docs/PSFE-STAGE-10D-8.md)

## Copyright and usage
Copyright © 2026 H1kire. All rights reserved.

Astral-1 is an independently developed project. Unless explicit written permission is granted by the copyright holder, no permission is granted to copy, redistribute, publish, sublicense, or commercially exploit this repository's source code or original project assets. Third-party libraries and assets remain the property of their respective authors and are governed by their own licenses.

This repository does not currently include an open-source license. Public visibility on GitHub does not by itself grant permission to reuse or redistribute the project's original code or assets. For permissions or licensing enquiries, contact the repository owner.
