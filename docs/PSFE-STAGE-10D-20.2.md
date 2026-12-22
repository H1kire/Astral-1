# PSFE Stage 10D-20.2 — add seed-dependent turbulent zonal flows

## Finding

Thermal condensation fronts alone produced four bodies in the 0.0200 solar-mass smooth-disk calibration (13.15/100). The configured 100 AU outer edge is warmer than the adopted 20 K CO condensation threshold, so only four of the five volatile fronts occur inside the disk.

## Changes

- Added nine deterministic zonal-flow pressure structures for the 0.1–100 AU disk.
- Radial locations are generated from logarithmically spaced bands with seed-dependent jitter, not copied from Solar System semimajor axes.
- Widths follow the local gas scale height and finite-volume radial resolution.
- Amplitudes are derived from alpha-viscosity with bounded stochastic variation.
- The same condensation-front and zonal-flow structures feed streaming-instability seeding and gas-era migration.
- Added tests for deterministic repeatability, seed sensitivity, radial bounds and physical width/amplitude constraints.

## Validation

The next full calibration determines whether the combined thermal-front and turbulent-zonal-flow model produces a richer seed population without restoring hard-coded planetary orbit locations. The target is a self-consistent eight-body result with closed gas and dust ledgers, not a benchmark score alone.

## Stage 10D-20.3 — multiple embryos per streaming-unstable ring

The zonal-flow run produced four final planets despite thirteen imposed physical pressure structures. The seeding stage still selected only one embryo per radial local maximum, which artificially limited each dust ring to a single starting body. Stage 10D-20.3 changes the engine to seed from all streaming-unstable cells, while retaining finite per-cell mass extraction and mutual-Hill spacing. This allows several embryos to emerge within a broad unstable ring without copying any Solar System orbital radii.
