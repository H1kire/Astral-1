# PSFE Stage 10D-27 — stellar population initial conditions

## Goal

Support physically consistent formation inputs around a broad range of single main-sequence stars, rather than requiring hand-entered stellar radius and luminosity values or using only the Solar preset.

## Changes

- Added `createFormationStarPreset`, which derives mass, radius and luminosity from the same mass/metallicity relations used by the stellar evolution model.
- Covers the stellar model's supported 0.08–150 solar-mass range and assigns a broad O/B/A/F/G/K/M spectral label from effective temperature.
- Added `createFormationDiskPreset`, which scales disk mass from an explicit disk-to-star mass fraction and derives disk metallicity from the selected star's metallicity.
- Disk radial geometry and disk mass fraction remain explicit inputs; the factory does not silently choose a Solar-System-shaped disk.
- Default pressure bumps are empty. Any pressure structures must arise from disk physics or explicit scenario input.
- Updated the Solar reference preset model version to `psfe-10d.27`.

## Validation

Tests cover low-mass through high-mass stars, consistency with the stellar endpoint model, disk-to-star mass scaling, metallicity conversion, invalid ranges and absence of pre-seeded Solar-aligned pressure traps.

## Scope

This expands single-star population initial conditions. Binary stars, stellar encounters, detailed tabulated tracks and circumstellar disk chemistry remain separate future work. The current Astral-1 scene is unchanged.
