# PSFE Stage 10D-20.1 — derive dust traps from disk thermodynamics

## Finding

The first 10D-20 run removed the nine hand-placed Solar pressure bumps but the end-to-end model then produced no planetesimal seeds. This exposed that the same bumps were being used twice: as migration traps and as imposed pressure-gradient structures for streaming-instability seed formation.

## Changes

- Added a deterministic condensation-front model for water, ammonia, carbon dioxide, methane and carbon monoxide.
- Located each front by bisection over the actual disk temperature profile; no reference semimajor axes are used.
- Derived each bump width from local gas scale height and the finite-volume grid's radial resolution.
- Derived perturbation amplitude from the disk's alpha-viscosity and volatile-specific relative strengths.
- Feed the same physically derived structures into disk evolution and migration; the preset's explicit pressure-bump list stays empty.
- Added tests that verify each generated radius reproduces its condensation temperature and that all fronts are radially ordered.

## Validation

The full formation calibration must form planetesimal seeds and eight planets without manually placing pressure bumps at the reference Solar System orbits. Mass conservation and the shared gas-flow cap remain mandatory.

## Stage 10D-20.2 — turbulent zonal-flow structures

The first condensation-front-only run produced four planets from the 0.0200 solar-mass disk and scored 13.15/100. The disk's outer boundary was too warm to contain the 20 K CO front, and the five-front model therefore supplied only four seed-forming pressure structures. Stage 10D-20.2 adds a reduced-order zonal-flow ensemble: seven deterministic, seed-dependent pressure structures distributed in logarithmic radius. Their positions are jittered from evenly spaced radial bands, their widths follow the local scale height and grid resolution, and their amplitudes depend on alpha-viscosity. This is a turbulence-driven distribution, not a list of target planetary orbits.
