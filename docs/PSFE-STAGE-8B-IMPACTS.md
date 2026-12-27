# PSFE — Stage 8B: impact-generated satellites

Stage 8B models the orbital fate of debris supplied by an upstream giant-impact calculation. It does not invent impact ejecta; debris mass, bound fraction, mean specific orbital energy and angular momentum are explicit inputs.

## Impact debris partition

For bound debris with specific angular momentum (h), the circularization radius is:

`r_circ = h² / (G M_parent)`

The debris is partitioned by physical location:

- At or below the parent radius: reaccreted by the parent.
- Outside the parent but inside the fluid Roche limit: retained as a ring/debris reservoir.
- Between the Roche limit and 0.4 Hill radii: a fraction can accrete into one moon; the rest remains debris.
- Beyond the stable satellite boundary: retained as an unstable circumplanetary debris reservoir.
- Debris with non-negative mean orbital energy is unbound and cannot form a satellite in this model.

The debris mass ledger explicitly accounts for unbound, reaccreted, ring, satellite, residual and unstable material.

## Approximation boundaries

The model does not simulate impact hydrodynamics, shock physics, ejecta geometry, vaporization, melting, fragmentation or reaccretion. It treats the debris as one mean-energy, one-angular-momentum population. The Roche and Hill boundaries are first-order circular-orbit estimates. A full impact outcome generator can supply these inputs in a later integration stage.

## Validation

Tests cover moon formation outside the Roche limit, ring retention inside it, unbound ejecta, mass conservation and invalid input handling.
