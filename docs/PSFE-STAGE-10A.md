# PSFE — Stage 10A: Solar System calibration benchmark

## Purpose

The Solar System is the principal end-to-end calibration target for PSFE. A successful calibration should show that the physical model can reproduce the architecture of a known planetary system from physically plausible initial conditions, rather than merely classifying a supplied list of planets.

This first substage adds a deterministic evaluator for a finalized eight-major-planet system. It compares the stellar mass/radius/luminosity and system epoch, plus each planet's mass, physical radius, osculating semi-major axis, eccentricity and inclination.

## Epoch

The benchmark represents the present-day Solar System at an approximate age of 4.567 billion years. It is deliberately distinct from the default 13-billion-year PSFE scenario endpoint. A Sun-like star should still be on the main sequence at this calibration epoch.

## Tolerance score

Each metric is normalized against a declared engineering tolerance. A metric score falls linearly from 100 at exact agreement to 0 at or beyond its tolerance. The report passes only when:
- the mean score is at least 90;
- every individual metric is within its declared tolerance;
- all eight expected major planets are present and there are no unexpected planets.

Current tolerance bands:
- stellar mass 2%, radius 5%, luminosity 10%, age 2%;
- planet mass and radius 10%;
- semi-major axis 3%;
- eccentricity absolute error 0.02;
- inclination absolute error 2 degrees.

A score of 90–100 is an engineering acceptance score, not a claim that the model is literally 90–100% scientifically correct.

## Reference provenance and limitations

Planetary masses and mean radii are taken from the [JPL Solar System Dynamics physical-parameter table](https://ssd.jpl.nasa.gov/planets/phys_par.html). Orbital elements initially mirror Astral-1's existing J2000 baseline in `src/physics.ts`; this is useful for regression and integration checks but is not yet an independent ephemeris validation. Before claiming scientific reproduction, import and pin a JPL Horizons solution (epoch, centre, reference plane and time scale). Horizons documents the reference-frame and osculating-element conventions in its [manual](https://ssd.jpl.nasa.gov/horizons/manual.html).

This evaluator compares final system snapshots. It does not yet run the entire formation chain from a stellar/disk/scenario preset. The repository currently has stage-level solvers and finalization/transfer adapters, but no single global PSFE orchestrator that threads a seed through every stage. Building and validating that orchestrator is a required remaining Stage 10 task.

The eight-planet benchmark does not yet validate dwarf planets, satellites, rings, small-body reservoirs, atmospheres or interiors. Those require separate reference datasets and scoring.

## Verification

Tests construct a reference-aligned system through the Stage 6 encounter solver and Stage 9A finalizer, verify a near-100 score, inject missing planets and parameter errors, and check deterministic reporting.
