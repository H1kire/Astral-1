# PSFE Stage 10D.41 — M-dwarf gas-throughput sensitivity

## Motivation
Stage 10D.40 completed technically but produced 0/5 visual-target passes. Several seeds formed four or five giant-family planets, while compact rocky bodies either remained sub-Earth mass or retained enough envelope to classify outside the Earth-like visual preset. This follow-up changes one calibration parameter only.

## Fixed stellar and disk inputs
- M-type main-sequence star: 0.3 solar masses.
- Disk-to-star mass ratio: 6%; absolute disk mass 0.018 solar masses.
- Radial disk bounds: 0.05–70 AU; characteristic radius: 24 AU.
- Alpha viscosity: 1e-4; gas-to-dust ratio: 100; dust Stokes number: 0.003.
- Same five deterministic seed suffixes and same physical formation model as 10D.40.

## Single changed parameter
- Shared global inward gas-flow budget fraction: 0.10 instead of 0.25.
- No change to the disk's total gas/solid inventory, pebble transport, embryo seeding, orbital migration, encounter dynamics, or stellar properties.
- The experiment records each body's mass, radius, density, envelope fraction and visual class to determine whether lower nebular gas capture leaves compact rocky candidates without suppressing the required giant diversity.

## Acceptance target
A seed passes only with exactly eight planets, exactly one Earth-like visual candidate, exactly four giant-family planets, and all three giant presets (gas giant, ice giant, mini-Neptune). Robust calibration requires 2–3 passes out of five.

## Scope
Calibration-only. No renderer, scene UI, Pages deployment, satellite integration, or G-star baseline changes.
