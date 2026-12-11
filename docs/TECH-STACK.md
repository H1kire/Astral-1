# Astral-1 — architecture baseline

## Runtime stack
- TypeScript strict: application, simulation orchestration, camera, UI and tests.
- Three.js WebGPURenderer: 3D scene and GPU backend; use WebGPU where supported and Three.js WebGL2 fallback where available.
- TSL first for future node materials; WGSL only for carefully justified low-level GPU pipelines.
- HTML/CSS for interface and CSS2D object labels.
- Rust/WASM is deferred until profiling proves a CPU-heavy algorithm needs it. Python is optional offline tooling only.

## Architecture boundaries
1. `physics.ts`: SI constants, orbital catalogues, Kepler propagation, N-body acceleration and leapfrog integration. No renderer imports.
2. `main.ts`: view orchestration, camera, body meshes, orbit overlays, labels and navigation.
3. UI: menu commands focus objects and toggle cosmetic overlays.
4. Renderer backend: Three.js WebGPURenderer; don't bind astronomy state to Three.js vectors as authoritative state.

## Accuracy and scale
- Authoritative physical values remain SI. AU is a presentation coordinate only.
- Planet positions currently use J2000-style compact Kepler elements; not JPL Horizons precision.
- N-body leapfrog is available as a tested core primitive but not active in the displayed timeline yet. Activation requires barycentric initial states, convergence/energy-drift tests, and a bounded timestep strategy.
- Selected moons are illustrative orbital catalog entries. Their orbital planes and phases are approximate; no claim of a complete ephemeris.
- Camera-relative coordinates keep the active focus near the origin; visual coordinates are rebased each frame.

## Rendering policy
- WebGPU is preferred when the browser/device supports it; fallback to WebGL2 is retained.
- The GTX 1650 4 GB is the performance reference. Benchmark both backends and avoid assuming WebGPU is always faster.
- No planet surface textures, terrain, atmospheres, clouds, rings, bloom or post-processing are part of this milestone.
- Orbit paths are cosmetic overlays, independently toggled and faded by view distance. Labels are CSS2D overlays and fade with camera distance.

## Quality gates
- `npm run check`: strict TypeScript check, Vitest, Vite production build.
- GitHub Actions runs npm ci and npm run check before deployment.
