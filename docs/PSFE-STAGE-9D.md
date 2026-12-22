# PSFE — Stage 9D: stellar evolution to the system endpoint

Stage 9D estimates the star's state at the requested endpoint epoch. This closes an important gap between the formation-era stellar mass used by the disk/encounter solvers and the star that exists at the final system age.

## Approximate tracks

- Main-sequence luminosity, radius and lifetime use broad mass/metallicity scaling relations.
- Low/intermediate-mass stars pass through parameterized subgiant and giant phases, then become white dwarfs.
- Massive stars enter a supergiant phase and then become neutron stars or black holes.
- White-dwarf mass uses a simple initial-final mass relation; neutron-star and black-hole remnant prescriptions are deliberately bounded approximations.

## Orbital mass-loss regime

The output identifies how the stellar mass change should affect planetary orbits:
- `none`: no modeled mass loss.
- `adiabatic`: slow, approximately isotropic giant-branch winds; the expected semimajor-axis expansion factor is `M_initial / M_final`.
- `impulsive`: core-collapse mass loss; planetary orbital binding must be recalculated using the reduced remnant mass. Natal kicks are not modeled.

Stage 9A can consume this snapshot to transform the final stellar mass and recalculate which planets remain bound.

## Limitations

This is not MESA or a detailed stellar evolution code. Rotation, binary interaction, mass transfer, detailed nuclear networks, metallicity-dependent tracks, supernova fallback and natal kicks are omitted. The result is a broad population-level estimate, not a precision prediction for an individual star.

## Verification

Tests cover a Sun-like white-dwarf endpoint, long-lived red dwarfs, neutron-star and black-hole remnants, a subgiant phase and input bounds.
