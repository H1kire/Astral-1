# PSFE — Stage 8E: asteroid, Kuiper and comet reservoirs

Stage 8E partitions the post-accretion residual solid disk into statistical small-body reservoirs. It does not spawn millions of individual bodies or run a second N-body simulation.

## Reservoir regions

The caller supplies non-overlapping radial bands for:
- asteroid belt,
- classical Kuiper belt,
- scattered disk,
- detached-comet reservoir candidate.

The bands are explicit inputs rather than fixed AU assumptions, so they can be adapted to different stellar masses and planetary architectures. Each region has an explicit retention fraction, bulk density, size-distribution parameters and composition. The pipeline does not invent belt boundaries or retention fractions.

## Planetary dynamical clearing estimate

When the actual post-accretion planetary embryos and stellar mass are available, the module estimates low-eccentricity chaotic zones using the Wisdom 2/7 resonance-overlap scaling. The orbital eccentricity broadens each interval by the radial orbital excursion; overlapping intervals are merged before mass is counted, preventing double counting.

Only residual material inside these estimated zones is classified as dynamically cleared. This is a statistical approximation, not a long-term stability map or a substitute for direct N-body integrations. In particular, it does not yet model secular resonance structure, mean-motion resonance sweeping, multi-planet diffusion, close encounters, or external stellar perturbations.

## Statistical size distribution

Each retained reservoir receives a power-law size distribution:

`dN/dR = C R^(−q)`

The normalization `C` is chosen so the integrated mass matches the retained reservoir mass. Logarithmic size bins report expected object counts and mass. Counts are statistical and may be non-integer; the module does not create individual asteroids, KBOs or comets.

## Mass accounting

The initial residual disk mass is partitioned into four mutually exclusive categories:
- retained reservoir mass, represented by the statistical size distribution;
- dynamically cleared mass, located inside estimated planetary chaotic zones;
- unretained stable-zone mass, excluded by the explicit retention fraction;
- unassigned disk mass, outside all configured reservoir bands.

The conservation identity is:

`initial = retained + dynamically cleared + unretained + unassigned`

The pipeline stage diagnostics report retained, unretained and unassigned mass as the final inventory; dynamically cleared mass is reported as a boundary loss. The regression test checks that this stage-level ledger closes as well as the reservoir module's internal ledger.

Previously ejected bodies are reported separately because Stage 6 may already have removed them from the bound-system mass inventory. They are not added back into the residual disk balance.

## Approximation boundaries

Retention fractions remain explicit inputs; long-term scattering, resonance sweeping and secular chaos are not independently integrated here. A detached-comet reservoir is a parameterized distant bound population, not a dynamically formed Oort cloud. Galactic tides, stellar passages and external capture are outside this stage.

## Validation

Tests cover radial partitioning, mass conservation across all four categories, deterministic power-law size bins, ejected-body accounting, non-overlapping regions, planetary chaotic-zone overlap merging, planet-free systems and invalid orbital inputs. The formation-pipeline regression test verifies that stage diagnostics close the same mass ledger.
