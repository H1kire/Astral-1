# PSFE Stage 10D.39 — K-type orange-dwarf ensemble

## Purpose
Introduce a separate K-dwarf calibration experiment without replacing or modifying the G-star baseline. The experiment measures whether the existing formation physics can produce the visual architecture target across five deterministic initial-condition seeds.

## Stellar and disk inputs
- Main-sequence stellar mass: 0.7 solar masses (spectral class is verified through the shared stellar preset relation).
- Disk-to-star mass ratio: 3%.
- Disk radial bounds: 0.05–70 AU; characteristic radius: 24 AU.
- Alpha viscosity: 1e-4; gas-to-dust ratio: 100; dust Stokes number: 0.003.
- Five deterministic seeds; no planets or embryos are manually inserted.

## Acceptance target
A seed is counted as a pass only if the physical formation output contains exactly eight planets, exactly one Earth-like visual candidate, exactly four giant-family planets, and all three giant presets (gas giant, ice giant, mini-Neptune). Physical masses, radii and orbital radii are measured, not forced to Solar-System values.

The experiment is considered sufficiently robust when at least 2–3 of the five seeds meet the target. A completed test suite is not itself evidence that the target passed; inspect the per-seed report and summary.

## Scope
This is a calibration-only change. It does not alter the renderer, scene UI, Pages deployment, satellite formation integration, or the G-class baseline.
