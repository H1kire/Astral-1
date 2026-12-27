# PSFE Stage 10D.34 — Visual-system acceptance target

## Goal

The primary acceptance target is now a visually convincing generated planetary system, not a numerical copy of the Solar System.

A passing candidate must contain:
- exactly eight bound planets;
- exactly one Earth-sized rocky visual candidate;
- exactly four giant-class planets;
- at least one gas giant, one ice giant and one mini-Neptune so the giant presets are visually varied.

## Earth-like visual candidate

This is a visual/physical preset classification, not a habitability claim. It requires a refractory rocky or Mercury-like body with:
- mass between 0.5 and 2 Earth masses;
- radius between 0.75 and 1.25 Earth radii;
- bulk density between 3,000 and 8,000 kg/m³;
- no substantial gas envelope (at most 1%).

The candidate does not need to orbit inside the Solar System's habitable-temperature band. Climate, atmosphere retention and liquid water remain separate questions.

## Giant presets

The visual giant family includes gas giants, ice giants and mini-Neptunes. The benchmark checks that all three classes are present and that four planets belong to this family. It does not force a specific orbital order or exact masses.

## Calibration seed

The first controlled candidate uses the deterministic 10D.32 ensemble seed 03, a 0.02-solar-mass disk, 8 mutual Hill radii, 5×10²³ kg minimum embryo seed mass, shared-throughput gas supply, and normal orbital migration. This exact configuration produced eight final planets and four giant-class bodies in the completed 10D.33 matrix. The visual-Earth criterion is now evaluated independently of habitability temperature.

## Integrity

The benchmark only evaluates bodies that the formation engine actually produced. It does not insert, remove, rename, resize or reclassify bodies to force a pass. All masses, radii, orbits and compositions remain outputs of PSFE.

## Scope

Calibration and renderer-independent architecture reporting only. No game scene, UI, Pages workflow or main-branch changes.
