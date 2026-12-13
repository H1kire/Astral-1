# PSFE — Stage 10C-2: time-resolved disk/planet gas coupling

## Purpose

This increment adds a deterministic operator-split coupling kernel that evolves the live gas disk and planetary H/He envelope reservoirs over a shared timeline.

## Per-interval algorithm

1. Advance the finite-volume disk transport and photoevaporation model.
2. Read the updated local gas surface density and temperature at every embryo's orbital radius.
3. Estimate local viscous supply using 3πνΣ.
4. Reduce supply using a Kanagawa-style gap parameter recalculated from the current core-plus-envelope mass.
5. Estimate envelope demand using a Kelvin–Helmholtz relaxation timescale and the remaining envelope-mass ceiling.
6. Submit all planetary demands together. Bodies in the same annulus share the actual remaining gas inventory proportionally.
7. Add accepted gas to each body's envelope and continue to the next coupling interval.

## Conservation and determinism

Planetary sinks are removed from the live disk by the Stage 10C-1 annulus allocator. The disk's gas ledger therefore tracks stellar accretion, photoevaporation, remaining gas and gas transferred to planetary envelopes. Identical inputs and interval settings produce identical results.

## Scope and approximations

- This is operator-split coupling: disk transport is advanced over an interval, then sinks are applied. It is not a simultaneous hydrodynamic solve.
- The 3πνΣ supply and Kanagawa-style gap factor are local approximations; radial gap-flow redistribution, multi-planet gap overlap and circumplanetary recycling are unresolved.
- Envelope growth is a Kelvin–Helmholtz relaxation closure, not a radiation-hydrodynamic envelope solver.
- Atmospheric escape, volatile evolution, interiors, migration and N-body dynamics remain separate modules. This kernel is not yet wired into the global formation orchestrator.

## Verification

Tests cover non-zero capture, shared-annulus competition, finite inventory, conservation, deterministic replay, input validation and bounded coupling steps.
