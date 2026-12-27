# PSFE Stage 10D.33 — Seed threshold × migration cross-calibration

## Motivation

The 10D.32 deterministic ensemble found two exact eight-body outcomes among eight pressure-bump realizations, but no Earth-like candidates. One realization contained a 0.868-Earth-mass rocky body initially seeded near 1.61 AU that migrated to about 0.20 AU, becoming too hot for the Earth-like temperature window. Another had a roughly 2.17-Earth-mass core near 1.8 AU with a small but non-negligible gas envelope, while a neighboring core became a gas giant.

This indicates that the embryo threshold and disk migration history must be evaluated together. A single-parameter seed sweep cannot distinguish an absent terrestrial embryo from one that forms in the right region and is later displaced.

## Controlled matrix

Use the deterministic 10D.32 ensemble seed 03 and fixed solar disk parameters. Cross seven minimum embryo seed masses (4.0, 4.5, 5.0, 5.25, 5.5, 5.75 and 6.0 × 10²³ kg) with two migration modes:

- migration disabled during the live gas-disk coupling (a diagnostic control, not a proposed physical default);
- normal gas-coupled orbital migration enabled.

All other parameters remain fixed: 0.02-solar-mass disk, 8 mutual Hill radii, shared-throughput gas supply, 0.25 global flow budget, Stokes transport cap 0.01 and runaway exponent 0.

## Measurements

For each of 14 runs, record the selected seed radial distribution, final planet count, major/terrestrial/giant counts, Earth-like candidate count and values, per-body initial/final axes and migration regime, core/envelope masses, gas-flow conservation, merger/collision/ejection diagnostics, final orbital elements and benchmark pass counts.

The test reports exact-eight and exactly-one-Earth-like booleans but does not assert either as a test pass condition. It never inserts, removes, renames or reorders formed planets.

## Interpretation

The no-migration mode isolates the effect of gas-driven radial transport; it is not an acceptable final model if it merely suppresses migration. If it reveals a naturally formed Earth-like core at a viable radius, the next calibration should test physically motivated migration traps or torque reduction rather than globally disabling migration.

A successful row still needs exactly eight final planets, exactly one Earth-like candidate, and scale-parameter errors within the 5–10% target. Eccentricity and inclination must be judged against explicit orbital-element tolerances with a pinned reference frame.

## Scope

PSFE calibration only. No renderer, game scene, UI, Pages workflow, or main-branch changes.
