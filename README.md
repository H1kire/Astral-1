# Astral-1

A clean foundation for a physically informed 3D solar-system simulation.

## Current milestone

- Full-screen interactive 3D scene rendered with WebGL2.
- Sun and all eight major planets represented by simple untextured spheres.
- Keplerian elliptical orbits from J2000.0 mean elements adapted from the former `H1kire/Cosmo-riders` catalogue.
- Real SI masses, radii, semimajor axes, eccentricities, inclinations, and rotation periods retained in the physics catalogue.
- Time acceleration controls and a draggable, initially empty Menu window.
- Left rail and top status/time panel; the 3D scene occupies the remaining workspace.

## Run locally

Requires Node.js 20+ (no build dependencies):

```bash
npm test
npm run check
```

Serve the repository root with any static HTTP server and open `index.html`.

## Physics scope

The initial scene propagates each planet on its J2000.0 osculating/mean-element Kepler orbit around the Sun using Newtonian two-body mean motion and a numerical solution of Kepler's equation. This is a compact deterministic ephemeris approximation, not a full N-body integrator or JPL Horizons replacement. Physical data remains SI; display radii and AU-to-scene conversion are intentionally exaggerated/compressed for legibility.

## Rendering

WebGL2 is the only renderer in this first milestone. Planet surfaces are deliberately plain solid-color spheres: textures, procedural terrain, atmospheres, and other visual effects are not part of this foundation milestone.
