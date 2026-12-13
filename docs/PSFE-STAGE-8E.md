# PSFE — Stage 8E: asteroid, Kuiper and comet reservoirs

Stage 8E partitions the remaining solid disk into statistical small-body reservoirs. It does not spawn millions of individual bodies or run a second N-body simulation.

## Reservoir regions

The caller supplies non-overlapping radial bands for:
- asteroid belt,
- classical Kuiper belt,
- scattered disk,
- detached-comet reservoir candidate.

The bands are explicit inputs rather than fixed AU assumptions, so they can be adapted to different stellar masses and planetary architectures. Each region has a supplied long-term retention fraction and composition.

## Statistical size distribution

Each retained reservoir receives a power-law size distribution:

`dN/dR = C R^(−q)`

The normalization `C` is chosen so the integrated mass matches the retained reservoir mass. Logarithmic size bins report expected object counts and mass. Counts are statistical and may be non-integer; the module does not create individual asteroids, KBOs or comets.

## Mass accounting

Residual disk mass is partitioned into:
- retained small-body reservoirs,
- material dynamically cleared from those regions,
- mass outside the configured reservoir bands.

Previously ejected bodies are reported separately because Stage 6 may already have removed them from the bound-system mass inventory.

## Approximation boundaries

Retention fractions are explicit inputs; long-term scattering, resonance sweeping and secular chaos are not independently integrated here. A detached-comet reservoir is a parameterized distant bound population, not a dynamically formed Oort cloud. Galactic tides, stellar passages and external capture are outside this stage.

## Validation

Tests cover radial partitioning, mass conservation, deterministic power-law size bins, ejected-body accounting, non-overlapping regions and bounded bin counts.
