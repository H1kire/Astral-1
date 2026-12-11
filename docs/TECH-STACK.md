# Astral-1 technology direction

Status: proposed architecture baseline, to be adopted incrementally on branch `тест`.

## Rendering

**Target: Three.js WebGPURenderer + TSL, with WebGPU as the preferred backend.**

Why this direction:
- Three.js provides a broad 3D ecosystem and flexible scene/camera abstractions without forcing the project into a game-engine workflow.
- WebGPURenderer can use WebGPU and automatically fall back to WebGL 2 when WebGPU is unavailable; TSL provides a path to write node-based materials that can target WGSL or GLSL.
- WebGPU compute pipelines can later help with procedural surface generation, particle fields, large batches, and GPU-side preprocessing.
- Keep the renderer behind a small Astral rendering interface so the astronomy simulation does not depend on Three.js classes.

Important caveat: Three.js documents WebGPURenderer as experimental and notes that some legacy ShaderMaterial/onBeforeCompile and EffectComposer workflows do not carry over. We must pin and test the chosen Three.js version, write new custom materials in TSL, and keep a known-good WebGL2 fallback during the migration. Do not build new core features on legacy GLSL hooks that will be discarded.

Babylon.js is the main alternative. Its WebGPU engine and WebGL support are both actively maintained, and it offers more batteries-included engine features. It would be a strong choice for a game-like application with built-in editor/physics/GUI needs. Astral-1 is primarily a custom astronomical simulation and renderer, so Three.js is the preferred fit.

## Languages and formats

| Area | Primary language | Responsibility |
|---|---|---|
| Application, simulation orchestration, UI logic | TypeScript | Main application code, types, modules, tests |
| GPU materials and compute shaders | TSL first; WGSL where direct control is needed | Planet shading, atmosphere, clouds, GPU compute |
| Existing/portable numerical core | Rust, compiled to WebAssembly only when justified | CPU-heavy deterministic algorithms, geometry generation, validated numerical kernels |
| Interface | HTML + CSS | Layout, panels, controls, accessibility |
| Scientific/configuration data | JSON initially; typed TypeScript schemas | Planet catalogue, materials, atmosphere presets, settings |
| Offline asset/data tooling | Python (optional) | Import, conversion, validation, research scripts; not required at runtime |

Do not introduce C++ at this stage. It adds build/toolchain complexity without a clear advantage over TypeScript + WebGPU + optional Rust/WASM for this browser-first project.

## Architecture boundaries

1. **astronomy-core** — SI units, constants, body catalogue, coordinate frames, time scales, orbital propagation, later N-body integration. No DOM or renderer imports.
2. **world-state** — authoritative simulation state, snapshots, deterministic stepping, interpolation for rendering.
3. **camera** — orbit/pan/zoom, focus targets, camera transitions, hierarchical navigation. Independent of GPU backend.
4. **rendering** — scene graph, body meshes, lighting, materials, atmosphere, post-processing, GPU resource lifetime.
5. **data** — versioned body/material/preset definitions and validation.
6. **ui** — panels and controls; sends commands to simulation/camera rather than mutating renderer internals.
7. **workers** — optional Web Workers for CPU tasks; Rust/WASM modules can be called from workers if profiling demonstrates a need.

## Large-distance rendering rules

- Store authoritative positions, velocities, masses, and radii in SI units (metres, seconds, kilograms).
- Use AU only as a presentation/coordinate conversion unit, never as the authoritative physics unit.
- Use camera-relative rendering origins to reduce floating-point precision loss.
- Use logarithmic or reversed depth and dynamically selected clip planes for astronomical zoom ranges.
- Use a hierarchical camera transition for system -> planet -> moon/surface views; do not distort physical orbital distances to fit the screen.
- Visual size exaggeration, if ever introduced, must be an explicit display-only setting and must never alter physics or picking coordinates.

## Migration sequence

1. Keep the current WebGL2 scene as the reference while physical AU coordinates and KSP camera controls are validated.
2. Add TypeScript/Vite build, lint/type-check, and browser smoke tests.
3. Introduce Three.js and WebGPURenderer in a separate rendering milestone; preserve the same physical data and camera behavior.
4. Port sphere/orbit rendering and picking, then lighting/materials, then advanced atmosphere and surface effects.
5. Only after profiling, move expensive CPU generation to workers and selected Rust/WASM modules; use GPU compute for workloads that benefit from it.

## Hardware target

The current development target is the GTX 1650 4 GB system. Keep quality settings explicit and test low-memory paths. Do not assume WebGPU automatically makes every workload faster; benchmark actual frame time, GPU memory, shader compilation, and browser behavior on the target machine.
