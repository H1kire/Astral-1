# Astral-1
A browser-based Solar System simulation built with TypeScript, Three.js and WebGPU.

## Current architecture
- TypeScript strict + Vite.
- Three.js WebGPURenderer, initialized asynchronously; Three.js selects WebGPU where available and can use its WebGL 2 backend fallback.
- SI-based astronomy catalogue, AU scene presentation, Keplerian orbital propagation and a standalone Newtonian N-body leapfrog integrator core.
- Navigation menu for the Sun, eight planets and selected major moons.
- Camera teleport/focus, orbit-line visibility with distance fading, and distance-faded object labels.
- WebGPU rendering and DOM-based CSS2D labels are separate systems.

## Local development
Node.js 22 recommended:
```bash
npm ci
npm run dev
npm run check
```

## Physics limits
The live visual simulation currently propagates planets and selected satellites from compact Keplerian elements. The N-body core is implemented and tested as a separate velocity-Verlet/leapfrog primitive, but is not yet wired into the live Solar System clock. The compact orbital elements are not a JPL Horizons ephemeris. Satellite coverage is a curated subset, not an exhaustive moon catalogue. Pluto/Charon are not yet included as a dwarf-planet system in the main planetary navigation.
