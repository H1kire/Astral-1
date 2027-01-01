# ASTR procedural texture generator

The texture generator owns the visible envelope from the rendered surface (or gas-giant cloud-top level) to the upper static atmospheric shell.

## Render contract

- All surface albedo textures are generated at runtime from deterministic body seeds. No pre-baked planet image files are loaded.
- Rocky, oceanic and icy bodies use a displaced spherical mesh plus a generated color map. The displacement is visual relief only; it is not a physical crust/mantle model.
- Gas giants use procedural banded cloud-top coloration on a spherical atmospheric envelope. They do not receive a fictitious solid ground mesh.
- Ice giants use their own blue/cyan atmospheric palette and band scale.
- The optional static atmosphere shell uses a built-in transparent back-face material for a restrained atmospheric limb. It deliberately avoids GLSL `ShaderMaterial`, which is unsupported by `WebGPURenderer` and its WebGL2 fallback. Dynamic clouds, storms, aurorae and weather are explicitly outside this module and belong to the future dynamic-atmosphere module.
- The module has no imports, fields or callbacks for core, mantle, crust, internal heat or subsurface oceans. Subsurface layers are not rendered or queried.

## Supported families

| Family | Visible surface model |
| --- | --- |
| Rocky | Procedural mineral albedo + low-amplitude 3D relief |
| Oceanic | Procedural ocean/land mask + relief |
| Icy | Procedural ice albedo + cratered/ridged relief |
| Gas giant | Procedural latitude bands and turbulent cloud-top variation |
| Ice giant | Procedural blue/cyan bands and atmospheric variation |

The body classifier uses known Solar-System classes first and falls back to bulk density/mass for unknown bodies. Future PSFE exports should pass an explicit surface-family/material profile so the renderer can use generated composition and atmosphere data instead of name-based defaults.

## Camera / detail target

The main scene clamps a focused body's camera distance to at least 32.5 km above its mean radius. The geometry and texture budgets are chosen for the Tracking Station-style view: a close orbital inspection, not a walkable terrain scene. There is no surface collider, landing system or first-person terrain camera in this module.

## Streamed surface resolution

- The 256 px base maps are still created for immediate scene setup, but **all high-resolution surface rasterization is completed before the 3D scene starts**. The start screen displays body-level and scanline progress.
- Every planet and satellite in the active star system is pre-rasterized to **4096×2048** before entry, except Earth and Mars, which use **8192×4096**. No surface target exceeds the conservative 8192 px WebGPU 2D texture limit.
- Pre-game work is sequential and checkpointed every 512 rows. If the tab closes or the browser interrupts generation, the next start resumes the unfinished body from its last IndexedDB checkpoint and skips already completed surfaces.
- The completed color and height PNG tiles are persisted in IndexedDB. During gameplay, the foreground SOI stream only restores those tiles, performs Basis KTX2 encoding in workers, and uploads the resulting textures; it does not rasterize pixels in the live 3D scene.
- The generator requests persistent browser storage and sizes its cache budgets from the browser's reported quota. Startup verifies that every body remains present after cache trimming; it refuses to enter the scene if the browser cannot retain the complete active system.
- Surface cache keys and deterministic generator seeds are namespaced by star-system ID and body ID, so future star systems can reuse the same storage architecture without colliding with Sol.
- The GPU surface residency budget is 1024 MiB so an 8K primary planet can remain resident alongside one 4K focused satellite. Other surfaces continue to use LRU eviction.
- The generator version is part of the IndexedDB cache contract. Changing the version clears old KTX2, PNG raster and checkpoint records so a previous generator cannot be restored as current data.
- Simulation time, the complete N-body positions/velocities, camera target/orientation, focused body, time scale, orbit visibility and label visibility are saved locally in a separate IndexedDB database keyed by star-system ID.

## Satellite geology

Satellite albedo and height use deterministic, body-specific material palettes and warped 3D terrain fields. Europa's salts/fractures, Ganymede's ancient terrain and grooved ice, Callisto's impact terrain, Titan's dune/highland regions, Enceladus' south-polar fractures and Triton's volatile deposits use distinct spatial fields rather than a shared latitude/longitude line pattern. Compact moons also have separate regolith/ice palettes, crater ejecta and relief amplitudes. These remain procedural visual approximations, not measured global geological maps.

## Future extension points

1. Add PSFE-authored biome, mineral, ice, ocean and cloud-top composition fields to the texture input.
2. Add deterministic multi-scale crater, ridge, dune, tectonic and flow-field generators.
3. Add adaptive cube-sphere tiles / patches for close orbital detail without increasing every body's permanent mesh cost.
4. Keep time-varying clouds, storms, aurorae and atmospheric circulation in a separate dynamic-atmosphere renderer.


## Rust LOD geometry and SOI residency

The detailed terrain mesh is generated by `rust/astr-core` and compiled to WebAssembly. Rust builds deterministic cube-sphere geometry (six consistently oriented faces) with multi-scale relief and seeded crater fields. The five mesh levels use per-face grid resolutions 8, 16, 32, 64 and 128. Gas and ice giants receive a smooth cloud-top sphere with zero solid-terrain displacement.

The TypeScript `PlanetLodManager` only selects levels, manages Three.js GPU resources and caches the Rust typed arrays. It does not perform terrain synthesis. LOD selection is based on camera altitude divided by the body's mean radius, with the finest level selected below 1.2% of the radius. It is designed around the current 32.5 km minimum camera clearance.

### Primary-planet SOI residency

- The active render domain is selected from the star-orbiting planets' Laplace SOI radii, using the camera position relative to each planet.
- While inside a primary planet's SOI, that planet and its satellites can acquire detailed Rust meshes. The mesh itself is generated only when the camera is within 96 body radii; distant moons keep their low-cost base mesh.
- Leaving the primary planet's SOI restores low-cost base geometry and disposes the detailed GPU buffers. The Rust-generated typed arrays remain cached in ordinary browser RAM, keyed by body and LOD level.
- Re-entering the same SOI reconstructs Three.js geometry directly from cached typed arrays rather than invoking the Rust generator again.
- Planetary rings use a 48-segment far-view annulus and a 256-segment detailed annulus while their parent planet is the active SOI. Detailed GPU resources are released on SOI exit.
- SOI transitions affect rendering residency only. They do not alter N-body gravity, orbital state or physical simulation.

The Rust crate is built separately from PSFE in CI and Pages workflows. This keeps graphics geometry generation isolated from planetary formation physics.

## Giant-planet atmosphere cleanup

Gas-giant albedo now uses low-frequency zonal band variation rather than the former high-frequency noise octaves. The static atmospheric shell uses a built-in back-face material with depth testing, preventing the transparent shell from washing over or speckling the visible cloud-top disk while remaining compatible with WebGPU. Time-varying clouds and storms remain reserved for the future dynamic-atmosphere module.

Relief normals are estimated in Rust from the tangent-space gradient of the procedural height field. This makes mountain-scale relief respond to lighting instead of relying only on silhouette changes. The highest level uses a 128×128 grid per cube face; gas and ice giants keep radial normals and zero solid displacement.

## Camera-local tiled LOD and worker pipeline

The Rust geometry API now exposes `generate_lod_tile`: a cube-face patch is generated from its face index, tile coordinates, tile-grid size, LOD level, body seed and surface family. Each cube face is an adaptive quadtree, split to a maximum depth of three only where the camera-to-patch surface distance warrants it. The far side stays coarse while the near-camera region receives smaller leaves and one of five mesh resolutions. Adjacent leaves may have different sizes; Rust-generated inward skirts hide T-junction cracks.

Tile generation runs in a dedicated module Web Worker. Requests are held in a priority queue ordered by nearest patch distance, and the worker processes the most urgent queued tile first. Rust/WASM initialization and geometry synthesis therefore do not block the animation frame on the main thread. The worker transfers typed-array buffers back to the renderer without copying.

Tile edges include inward skirts to conceal T-junction cracks when adjacent patches use different LOD levels. The coarse sphere remains visible until the complete desired leaf set is ready. Leaf geometries are merged into one BufferGeometry and one draw call per body. Rebuilds cross-fade over 240 ms to avoid visible LOD popping. On SOI exit, merged GPU geometry is disposed while a bounded 256-entry per-body LRU cache retains CPU buffers in RAM. Re-entry can restore cached patches without rerunning Rust.

A requested tile is deduplicated while generation is in flight. If the camera moves and selects another LOD before a previous request finishes, the stale result is cached but is not allowed to replace the currently desired tile level.

\n\n## LOD profiling\n\nAppend `?lodDebug=1` to the game URL to display an opt-in runtime overlay with frame-rate estimate, active bodies and quadtree leaves, worker queue depth, generated tile count, CPU cache bytes, and estimated resident geometry bytes. GPU memory is an estimate from geometry buffer sizes, not a driver-reported VRAM measurement. The overlay is disabled by default.\n

## Screen-space LOD and quadtree balancing

Adaptive terrain subdivision now combines the existing camera-to-surface distance thresholds with projected patch diameter in pixels. The renderer passes the live viewport height and camera vertical field of view to the LOD manager, which derives focal length in pixels. Patches that occupy more than the 180 px target are subdivided, subject to the existing maximum depth of three; gas and ice giants remain capped at depth two. This makes detail respond to viewport size and camera projection rather than using a distance-only heuristic.

Within each cube face, neighboring quadtree leaves are balanced so their depths differ by no more than one level. Cube-face seams continue to use Rust-generated inward skirts because their adjacency requires cube-face coordinate transforms. The screen-space target is a patch-selection heuristic, not a claim that the renderer guarantees a fixed geometric pixel-error bound.


## Solar illumination and planetary shadow stability

The solar-system scene uses AU-scale coordinates. A single point-light shadow map spanning the full system cannot resolve planetary radii, so enabling its global shadow frustum causes severe self-shadowing and nearly black surfaces. The renderer therefore keeps direct inverse-square solar illumination but disables the undersampled global shadow map. A restrained hemispheric fill is retained to keep unlit terrain legible. Planet-scale shadowing requires a separate local shadow solution (for example, a camera/active-SOI fitted shadow frustum) and must not reuse a tens-of-AU point-light map.
