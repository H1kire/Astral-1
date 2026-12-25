# PSFE Stage 10D.40 — M-type red-dwarf ensemble

## Purpose
Run a separate M-dwarf experiment after the K-dwarf ensemble, preserving the G-star baseline and all physical formation mechanisms. No planets or embryos are inserted by the test.

## Stellar and disk inputs
- Main-sequence stellar mass: 0.3 solar masses; spectral class is verified through the shared stellar preset relation.
- Disk-to-star mass ratio: 6%, giving an absolute disk mass of 0.018 solar masses.
- This approximately matches the K-star experiment's 0.021-solar-mass disk and the G baseline's 0.02-solar-mass disk, reducing the confounding effect of reservoir size.
- Disk radial bounds: 0.05–70 AU; characteristic radius: 24 AU.
- Alpha viscosity: 1e-4; gas-to-dust ratio: 100; dust Stokes number: 0.003.
- Five deterministic seeds, with the same formation and acceptance settings used in the K-star ensemble.

## Acceptance target
A seed passes only with exactly eight planets, exactly one Earth-like visual candidate, exactly four giant-family planets, and all three giant presets (gas giant, ice giant, mini-Neptune). The ensemble is considered robust only at 2–3 passes out of five.

## Scope
Calibration-only. No renderer, scene UI, Pages deployment, satellite integration, or G-star baseline changes.
