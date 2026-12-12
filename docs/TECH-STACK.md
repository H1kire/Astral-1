# Astral-1 — architecture baseline

## Runtime stack
- TypeScript strict: application, simulation orchestration, camera, UI and tests.
- Three.js WebGPURenderer: 3D scene and GPU backend; WebGPU preferred, WebGL2 fallback retained.
- TSL first for future node materials; WGSL only for justified low-level GPU pipelines.
- HTML/CSS and CSS2D objects for interface and labels.
- Rust/WASM deferred until profiling proves a CPU-heavy algorithm needs it. Python is optional offline tooling only.

## Architecture boundaries
1. `physics.ts`: SI constants, body catalogues, orbital element propagation, barycentric initial-state generation, N-body acceleration and leapfrog integration. No renderer imports.
2. `main.ts`: scene orchestration, camera, body meshes, orbit overlays, labels, navigation and rendering.
3. UI: menu commands focus objects and toggle cosmetic overlays.
4. Renderer backend: Three.js WebGPURenderer; astronomy state remains in plain SI data structures.

## Live physics
- The Sun and eight major planets are integrated together under pairwise Newtonian gravity.
- Initial heliocentric states are derived from compact J2000-style elements and shifted to a barycentric frame.
- Propagation uses a kick-drift-kick leapfrog / velocity-Verlet step with a maximum step of 6 hours.
- Selected major moons are currently Keplerian around their parent planet; they are not yet included in the interacting N-body set.
- This is an interacting N-body simulation, not a JPL Horizons-grade ephemeris. No relativistic corrections, oblateness, tides, or fitted initial-condition refinement are included.
- Orbit curves are display-only osculating ellipses based on catalogue elements; they are not regenerated from the N-body state.

## Accuracy and scale
- Authoritative masses, distances, velocities and time are SI. AU is a presentation coordinate only.
- Camera-relative coordinates keep the active focus near the origin.
- Planetary initial states are approximate; future accuracy work requires validating against an authoritative ephemeris and measuring energy/angular-momentum drift at multiple timestep sizes.

## Rendering policy
- WebGPU is preferred when the browser/device supports it; Three.js WebGL2 fallback is retained.
- GTX 1650 4 GB is the performance reference; benchmark both backends.
- No planet surface textures, terrain, atmospheres, clouds, rings, bloom or post-processing in this milestone.
- Orbit paths are cosmetic overlays, independently toggled and faded by view distance. Labels are CSS2D overlays with distance-dependent opacity.

## Quality gates
- `npm run check`: strict TypeScript check, Vitest, Vite production build.
- GitHub Actions installs dependencies and runs `npm run check` before deployment.
