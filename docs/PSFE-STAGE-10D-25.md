# PSFE Stage 10D-25 — system architecture and Earth-like candidate report

## Goal

The PSFE is a general planetary-system formation engine. The Solar System is one calibration scenario, not the only supported output. This stage adds a renderer-independent description of the final architecture so Astral-1 can later replace its current hard-coded system with a real PSFE result.

## Output

- Major-planet count excludes bodies below 0.1 Earth masses.
- Earth-like candidates are reported, not injected: 0.5–2 Earth masses, rocky/iron-rich classification, no substantial gas envelope, bulk density 3,000–8,000 kg/m³ and equilibrium temperature 180–320 K.
- A Solar-like architecture candidate requires exactly eight major planets, at least one Earth-like candidate, at least two terrestrial planets inside 2 AU and at least two giant planets beyond 3 AU.
- The visual similarity score describes only radial architecture and body-class distribution. It is not the physical-validity score and is not a probability.
- Generic outputs are labelled sparse, compact, terrestrial-rich, giant-rich or mixed.
- A display-radius hint uses cube-root compression so large giants remain legible without altering physical radii or masses.

## Guardrails

No planet is created, deleted, renamed or moved by this report. No orbital or mass values are changed. Earth-like is a candidate label, not a habitability claim. A hot rocky planet, super-Earth or gas-rich mini-Neptune is not counted as an Earth-like candidate.

## Integration

The formation engine returns this report alongside the physical system, benchmark and archive. It does not import or modify the game renderer. The eventual Astral-1 handoff can consume the report and finalized physical records as a separate integration task.

## Model version

The model version advances to `psfe-10d.25`.
