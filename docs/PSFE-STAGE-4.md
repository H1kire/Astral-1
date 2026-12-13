# PSFE — Stage 4: protoplanet growth and accretion

Stage 4 consumes the Stage 3 planetesimal surface-density reservoir and a deterministic set of embryo seeds. Embryos grow by accreting material from their local feeding zones. Neighbouring embryos compete for the same finite annulus inventory; material removed by one body is unavailable to every other body.

## Stage 4A — embryo accretion

`accreteEmbryos` provides:
- Hill-radius-based feeding zones that expand as embryos gain mass;
- physical embryo radii from configurable bulk density;
- gravitational focusing with an explicit numerical cap;
- a velocity-dispersion estimate including mutual stirring by neighbouring embryos;
- vertically averaged planetesimal density and a collision/accretion cross-section;
- per-annulus demand sharing, so competing embryos cannot accrete the same mass twice;
- remaining planetesimal surface density, feeding-zone depletion and an isolation-mass estimate;
- a global mass ledger and bounded integration substeps.

The orbital guiding centres remain fixed in this stage. Migration and full orbital evolution are later stages.

## Stage 4B — unresolved close encounters

`resolveCloseEncounterMergers` merges adjacent embryos when their guiding-centre separation falls below two mutual Hill radii. The merger conserves mass and approximates near-circular orbital angular momentum with a mass-weighted semimajor axis.

This is an oligarchic-instability / unresolved close-encounter proxy, not a direct collision integrator. It does not calculate impact geometry, fragmentation, hit-and-run outcomes or ejecta. Those require orbital phase-space integration and a dedicated collision outcome model.

## Interfaces

- Input disk: `ProtoplanetaryDisk`.
- Solid reservoir: `PlanetesimalFormationSnapshot` from Stage 3.
- Initial embryos: explicit deterministic `EmbryoSeed[]`.
- Accretion output: `EmbryoAccretionSnapshot`.
- Merger utility: `resolveCloseEncounterMergers`.
- No renderer, UI or live N-body dependency.

## Approximation boundaries

This is a one-dimensional annulus-resolved oligarchic accretion model. It uses representative planetesimal surface density, a prescribed initial planetesimal eccentricity, a simplified vertical scale height, capped two-body gravitational focusing, and a bounded time integration. Mutual stirring is an analytic local approximation. Feeding-zone depletion is represented by annulus mass removal. There is no planetesimal size distribution, fragmentation cascade, stochastic encounter phase, full three-dimensional collision geometry, gas drag on embryos, Type I/II migration, eccentricity/inclination integration, or N-body scattering. The close-encounter merger rule is deliberately labeled as an approximation and must not be interpreted as a physically resolved impact.

## Verification

Tests cover deterministic embryo growth, gravitational focusing, shared-reservoir competition, merger mass conservation, feeding-zone depletion, invalid input handling and integration bounds. `npm run check` runs type-checking, all Vitest suites and the production build.
