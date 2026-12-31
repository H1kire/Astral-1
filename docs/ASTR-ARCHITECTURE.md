# ASTR — Astral Scene & Rendering

Status: initial architecture baseline (work in progress).

## Responsibilities

ASTR owns presentation only: scene construction, rendering orchestration, camera presentation, lighting, materials, visual effects, atmospheric appearance, clouds, rings, space background, LOD and GPU resource lifetime.

ASTR does not calculate physical formation or evolution. It does not import PSFE, read PSFE internals, or depend on PSFE crate types. Physical data may later arrive through a versioned, renderer-neutral scene description owned by the application boundary.

## Rendering decision

- Three.js remains the current rendering facade and WebGPU backend.
- WebGPU is the preferred backend; the existing Three.js backend selection keeps a WebGL2 fallback.
- TSL/node materials are required for custom shaders shared by WebGPU and its WebGL2 fallback; GLSL `ShaderMaterial` and `RawShaderMaterial` are unsupported by `WebGPURenderer`.
- Rust/WASM owns deterministic effect calculations, validation, effect configuration and renderer-neutral preparation. GPU shaders perform massively parallel rendering work.
- Do not replace the existing renderer or introduce a second graphics API until an audited requirement demonstrates a measurable benefit.

This avoids a costly renderer migration and lets ASTR be introduced incrementally without breaking the current scene.

## Module layout

- rust/astr-core: Rust/WASM ABI, effect configuration and deterministic graphics-side calculations.
- src/astr/bridge: future WASM loading and lifecycle boundary.
- src/astr/scene: scene graph, render-neutral scene contracts, and view-adapted stellar-lighting helpers.
- src/astr/renderer: Three.js WebGPU/WebGL2 backend adapter.
- src/astr/effects: visual effects, currently including compact nearest-star solar corona with restrained four-point diffraction, faint lens ghosts, apparent-angular-size scaling with camera distance and celestial-body occlusion; no artificial background star points are rendered.
- src/astr/materials: material contracts and resource handles.
- src/astr/textures: future texture resource pipeline; no procedural texture generator yet.
- src/astr/atmosphere, clouds, rings, terrain, space, lod: staged visual subsystems.

## Dependency rules

1. The game application may call ASTR through its public facade.
2. ASTR may use renderer-neutral scene data supplied by the application.
3. ASTR must not import PSFE or its Rust crate.
4. PSFE must not import ASTR.
5. The application is the only integration point between physical output and visual representation.
6. No visual effect may mutate physical simulation state.

## Resource and texture groundwork

Texture generation is deferred. The material/texture boundary will use stable resource identifiers, explicit color-space and sampler metadata, asynchronous loading, disposal ownership, and cache keys. This allows a future generator to produce assets without changing consumers.

## Initial effect sequence

1. Black vacuum background and physically attenuated stellar lighting.
2. Multi-layer nearest-star sunflare, optical ghosts, diffraction rays and occlusion by bodies.
3. Physically based surface response with inverse-square stellar illumination and camera-distance exposure compensation for outer-planet close-ups, restrained hemispheric environment fill, and dynamically ranged stellar shadows.
4. Ring illumination, ring shadows and shadow reception.
5. Planetary atmospheric rim/scattering.
6. Volumetric-looking cloud layers and cloud shadows.
7. Nebulae, dust and distant stellar populations when generated star objects are integrated.
8. LOD, batching, GPU memory budgets and quality presets.

## Scene presentation primitives

Body-name labels and orbit-line visual primitives live under `src/astr/scene`. The application still supplies orbital state and updates line geometry from N-body results; ASTR owns only their presentation primitives. This keeps labels/orbits visually unchanged while preventing ASTR from acquiring a dependency on PSFE or the physics engine.

## Quality and compatibility

The WebGL2 fallback must remain functional. Effects must declare capability requirements and provide a reduced-cost fallback rather than preventing the scene from starting. Physical coordinates remain untouched; presentation scaling belongs to the renderer boundary.
