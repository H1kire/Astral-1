# PSFE Stage 10D.30 — Solar architecture sensitivity diagnostics

## Goal

Measure which physical inputs control the gap between the current formation output and the eight-planet Solar System target. This stage is diagnostic: it does not force a planet count, inject bodies, or alter formed orbital elements.

## Controlled matrix

All runs use the same deterministic seed, solar-mass star, 0.02 solar-mass disk, shared-throughput gas supply and formation options. The matrix varies:

- mutual-Hill embryo spacing: 2, 3, 4 and 8;
- outer disk radius: 100 AU baseline, plus 40 AU and 60 AU truncation cases at 4 mutual Hill radii.

The 2–3 Hill-radius cases are deliberately exploratory instability tests, not proposed defaults. They test whether the current oligarchic-merger proxy can convert a crowded embryo population into a smaller surviving system.

## Measurements

Each case records:

- seed count, seeded solid mass and pairwise mutual-Hill spacing distribution;
- final bound planet count and major/terrestrial/giant population;
- exact count and values of Earth-like candidates;
- embryo-accretion mergers and direct N-body collisions, mergers, ejections, close encounters and substeps;
- final masses, semimajor axes, eccentricities, inclinations and radii;
- per-reference-planet benchmark errors and missing/unexpected bodies.

The existing benchmark's normalized error is reported in its declared tolerance units. Current limits are 10% for planetary mass, radius and semimajor axis, 0.02 absolute eccentricity, and 2 degrees absolute inclination. The eccentricity and inclination limits are absolute, not percentages; a percentage is ill-conditioned for near-zero reference values. The 5–10% target will be applied to positive scale parameters, while angular elements will use explicit absolute tolerances.

## Baseline evidence from 10D.29

The completed calibration run showed 23 planets at 8 mutual Hill radii, 13 at 12, and 11 at 16 in the 100 AU disk. The local-maxima mode produced 7 planets but with severe inner giant overgrowth. A separate 1-solar-mass population case produced 5 giant-rich planets and no Earth-like candidate.

The direct encounter interval in the Solar preset is currently only 1e8 seconds (about 3.17 years). This stage explicitly measures whether the N-body solver is registering collisions or mergers; a short integration window must not be misrepresented as long-term dynamical clearing.

## Acceptance policy

This stage does not assert that any matrix row meets the target. A successful test means the deterministic diagnostic sweep completed and preserved finite, auditable output. The physical target remains exactly 8 major planets and exactly 1 Earth-like candidate, with planetary masses, radii and semimajor axes within the declared 5–10% calibration band and orbital angles evaluated against explicit absolute tolerances.

## Scope

PSFE formation and calibration tests/documentation only. No renderer, game scene, UI, Pages workflow, or main-branch changes.
