# PSFE Stage 10D.31 — Fine embryo seed-mass calibration

## Goal

Narrow the seed-mass threshold between the previously measured 15-planet and 4-planet outcomes. This is a physically meaningful streaming-instability threshold, not a post-formation planet-count clamp.

## Controlled sweep

The new matrix uses the same solar-mass star, 0.02 solar-mass disk, deterministic seed, 8 mutual-Hill-radius spacing, shared-throughput gas supply and 0.25 global flow budget as the coarse 10D.23 sweep.

Minimum embryo seed masses are 4e23, 5e23, 6e23, 7e23 and 8e23 kg. The earlier coarse results were:

- 1e23 kg: 24 final bodies;
- 3e23 kg: 15 final bodies;
- 1e24 kg: 4 final bodies;
- 3e24 kg: 1 final body.

The fine sweep tests whether a threshold near the transition can produce a compact system without discarding the physical formation history.

## Measurements

Each run records seed and final counts, major/terrestrial/giant counts, the number of Earth-like candidates, per-planet mass/orbit/eccentricity/inclination/radius, gas capture and envelope/core masses per body, Kelvin–Helmholtz timescales, gas-budget conservation, merger events and per-parameter benchmark pass counts.

The report keeps the final system untouched. No body is inserted, deleted or renamed to achieve eight planets.

## Findings from 10D.30

The solar architecture matrix found:

- 2–4 mutual Hill radii produced the same 22-body result for the selected deterministic seed; the actual minimum selected pair spacing was about 4.67 mutual Hill radii.
- The 8-Hill baseline produced 18 final bodies, 8 major planets and zero Earth-like candidates.
- The 40 AU and 60 AU truncated disks produced 37 and 24 final bodies respectively; truncating the disk while preserving its total mass concentrated solids and increased the inner embryo population.
- The 2–4 Hill case recorded one direct collision merger; the 8-Hill case recorded none. There were no mergers during the embryo-accretion stage in these cases.
- The direct encounter interval remained 1e8 seconds (about 3.17 years), too short to represent long-term dynamical clearing.
- Most final eccentricities remained near 0.01 and inclinations near 0.286 degrees, indicating that orbital excitation is not yet adequately represented through the full formation pipeline.

The benchmark still fails: mass and semimajor-axis tolerances are the largest gaps, and no case produced exactly one Earth-like candidate.

## Acceptance policy

A completed sweep is diagnostic, not a success claim. The target remains exactly eight planets with exactly one Earth-like candidate. Mass, radius and semimajor-axis errors must fall within the 5–10% engineering band; eccentricity and inclination require explicit absolute tolerances because percentage errors are unstable for near-zero reference values.

## Scope

PSFE formation calibration tests and documentation only. No renderer, game scene, UI, Pages workflow, or main-branch changes.
