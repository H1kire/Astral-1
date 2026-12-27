# PSFE Stage 10D.35 — Visual-system robustness ensemble

## Purpose

Stage 10D.34 established one deterministic passing visual-system candidate. Stage 10D.35 measures whether the same physical configuration produces similarly suitable architectures under alternate formation seeds.

## Fixed physical configuration

All seeds use the same stellar and disk parameters and the same engine options as the 10D.34 passing candidate:
- one solar-mass G-type star;
- disk mass fraction 0.02;
- 8 mutual-Hill embryo spacing;
- minimum embryo seed mass 5e23 kg;
- shared-throughput gas supply with 0.25 global flow budget;
- pebble Stokes cap 0.01;
- orbital migration enabled;
- runaway accretion exponent 0.

Only the deterministic formation seed changes.

## Measurements

For each seed, record:
- final planet and major-planet counts;
- Earth-sized rocky visual candidates;
- giant count and giant preset distribution;
- whether the 10D.34 visual acceptance target is met;
- physical mass, radius, semi-major axis and class for every planet.

The benchmark requires physically valid nonempty outputs, but does not force every alternate seed to reproduce the same eight-planet architecture. The pass fraction is descriptive and must not be presented as a universal formation probability.

## Interpretation

A high pass fraction would support moving toward final-system selection. A low pass fraction means the 10D.34 candidate is currently a reproducible tuned scenario rather than a robust outcome; further calibration should focus on the sensitivity that the measured seed ensemble reveals.

## Scope

Renderer-independent PSFE calibration only. No scene, UI, Pages, or main-branch changes.


## Stage 10D.36 — Calibration runner hardening

The calibration suite is split into three sequential Vitest processes. This isolates long-running groups instead of keeping the entire multi-stage matrix inside one worker lifecycle. The runner uses the threads pool and compact dot reporter. The visual ensemble records its architecture score in the emitted JSON diagnostic while independently checking that the architecture report exists and that all final dynamical bodies have finite positive mass, radius and orbital distance.

This change is test-runner hardening only. It does not change formation physics or claim that alternate seeds pass the eight-planet target.
