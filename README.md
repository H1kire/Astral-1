# Astral-1

A physically scaled 3D Solar System simulation foundation.

## Current milestone

- Full-screen interactive 3D scene rendered with WebGL2.
- Sun and all eight major planets represented by untextured spheres.
- Heliocentric positions use physical AU scale (1 AU = 149,597,870,700 m); body radii use physical SI values converted to AU for rendering.
- KSP-style camera: right mouse drag orbits, middle mouse drag pans, wheel zooms, left click focuses a planet, Home resets the view.
- Logarithmic fragment depth supports the large camera zoom range.
- Keplerian elliptical orbits from J2000.0 mean elements adapted from the former `H1kire/Cosmo-riders` catalogue.
- Time acceleration controls and a draggable, initially empty Menu window.

## Run locally

Requires Node.js 20+ (no build dependencies):

```bash
npm test
npm run check
```

Serve the repository root with any static HTTP server and open `index.html`.

## Physics scope

The current scene propagates each planet on its J2000.0 mean-element Kepler orbit around the Sun using Newtonian two-body mean motion and a numerical solution of Kepler's equation. This is a compact deterministic ephemeris approximation, not a full N-body integrator or a JPL Horizons replacement. Planetary positions and radii are rendered at their physical AU/SI scale; apparent sizes therefore become extremely small in a full-system overview and become visible as the camera approaches a body.

## Rendering roadmap

The initial renderer is a small WebGL2 implementation used to establish physical scale and camera behavior. The planned long-term renderer is Three.js `WebGPURenderer` with TSL/WGSL materials, after a dedicated migration and compatibility/performance milestone. Renderer-independent astronomy and camera logic should remain separate from GPU-specific code.
