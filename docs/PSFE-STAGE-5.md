# PSFE — Stage 5: physical planetary classification

Stage 5 converts a formed body's physical state into a broad planetary class. It is deterministic and renderer-independent. It does not create planets, alter their mass, or change their orbits.

## Inputs

`classifyPlanet` receives:
- total mass, physical radius, semimajor axis and equilibrium temperature;
- gas-envelope mass fraction of the complete body;
- normalized iron, silicate, water-ice and carbonaceous mass fractions within the solid component;
- optional evidence that self-gravity likely places a small body in hydrostatic equilibrium.

Stage 4 currently supplies mass, orbital distance and a radius based on a configurable assumed bulk density. It does **not** calculate differentiated composition, gas capture, volatile loss or a self-consistent thermal radius. Stage 5 therefore requires those quantities explicitly; it never fabricates them from the Stage 4 radius. The later interior/atmosphere stages are responsible for producing better values.

## Classes and broad decision rules

| Class | Main criteria in this stage |
| --- | --- |
| Mercury-like | Iron-rich (at least 45% of solid component), at most 2 Earth masses, negligible envelope |
| Rocky | Below 2 Earth masses, refractory-dominated, negligible envelope |
| Super-Earth | At least 2 Earth masses, solid-dominated, not meeting a giant/envelope class |
| Ocean-world candidate | At least 35% of total mass in water ice, negligible envelope |
| Icy world | At least 35% volatile-rich solids (water ice + carbonaceous), negligible envelope |
| Mini-Neptune | At least 2 Earth masses and at least 1% gas envelope, outside ice-/gas-giant regimes |
| Ice giant | 5–30 Earth masses, at least 1% envelope, volatile-rich solid component |
| Gas giant | At least 30 Earth masses and at least 10% gas envelope |
| Dwarf-planet candidate | Below 0.1 Earth masses with supplied hydrostatic evidence, or a small volatile-rich body |

These are transparent, broad formation-regime thresholds, not universal natural boundaries or IAU definitions. The order of evaluation is explicit in the implementation. A small volatile-rich body is only a *candidate*: this stage does not evaluate orbital clearing, shape or hydrostatic equilibrium from first principles.

## Output

The result contains the class, Earth/Jupiter mass equivalents, derived bulk density, water and volatile mass fractions, a qualitative confidence level, rationale and caveats. The function is pure and deterministic: identical inputs produce identical results. It does not mutate the embryo or feed the renderer/N-body engine.

## Important limitations

- Stage 4's radius is based on a fixed assumed bulk density, not a composition-dependent equation of state.
- Solid composition and gas-envelope fraction are supplied inputs until later physical stages calculate them.
- Equilibrium temperature is used for transparent context/warnings; this stage does not solve atmospheric escape, phase diagrams, ocean formation or volatile chemistry.
- "Ocean-world candidate" means water-rich bulk composition, not proof of a liquid global ocean.
- Dwarf-planet candidate is not a formal dwarf-planet determination.
- The thresholds are intentionally broad and configurable in a future calibration pass; no false precision is claimed.

## Verification

Tests cover all nine classes, deterministic output, composition normalization, input validation, thermal caveats and diagnostic fields. Run `npm run check` for type-checking, all Vitest suites and the production build.
