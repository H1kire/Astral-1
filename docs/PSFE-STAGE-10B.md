# PSFE — Stage 10B: global formation orchestrator

## Purpose

Stage 10B connects the existing renderer-independent physical solvers into one reproducible run. The engine accepts three independent preset layers:

1. A stellar preset (mass, radius, luminosity and metallicity).
2. A protoplanetary-disk preset (mass, radial extent, metallicity, viscosity, gas/dust ratio, photoevaporation and pressure structures).
3. A formation-scenario preset (disk lifetime, growth/accretion intervals, endpoint age and bounded solver budgets).

The Solar System calibration preset starts from a Sun-like star and a massive protoplanetary disk. It does **not** inject Mercury, Venus, Earth, Mars or the giant planets as output bodies.

## Pipeline connected in this pass

- Stage 1: construct the SI-based protoplanetary disk.
- Stage 2: evolve gas and dust transport, photoevaporation and pressure structures.
- Stage 3: grow representative solids and form planetesimals.
- Stage 4: extract embryo seeds from the finite planetesimal reservoir and accrete solids.
- Stage 6A: apply gas-driven migration and resonance-capture approximations.
- Stage 6B: integrate a bounded direct-gravity encounter interval with collisions and ejections.
- Stage 7: post-process formed bodies with composition, interior, atmosphere and thermal evolution; allocate a finite shared nebular gas reservoir before migration. Atmospheric capture is now limited per integration step by a local viscous-supply estimate (3πνΣ), a Kanagawa-style gap-depletion factor and the finite allocated reservoir. This is still a post-processing closure, not a fully simultaneous envelope-hydrodynamics solver.
- Stage 9D: evolve the star to the requested endpoint.
- Stage 9A: finalize the system and evaluate it with the Stage 10A Solar System benchmark.
- Stage 9C: archive the seed, model version, stage snapshots and final system.

The seed determines reproducible initial orbital phases and is retained in the archive. The disk solvers themselves are currently deterministic rather than a stochastic ensemble.

## Solar System calibration target

The preset endpoint is approximately 4.567 billion years. This is intentional: it represents the Solar System calibration epoch and is not the default 13-billion-year procedural-system endpoint.

The benchmark is evaluated from the system actually produced by the pipeline. It is allowed to fail. No reference planet masses, orbital radii or planet IDs are inserted into the generated result to force a passing score.

A successful function return means the physical pipeline completed and produced a final system plus a benchmark report. It does **not** mean the benchmark passed. Read `result.benchmark.passed`, its per-metric report and `result.diagnostics`.

## Important current limitations — not yet Stage 10 complete

This is the first global orchestration pass, not the final scientific acceptance milestone:

- Stage 8 (satellite formation/capture/tides, rings and statistical small-body reservoirs) is not yet connected to this orchestration path. Stage 7 is connected through a post-processing pass, with the documented limitations of the gas-envelope and thermal approximations.
- The direct encounter solver is run only for the explicitly bounded short interval. It does not integrate 4.567 billion years, and the current orbital state must not be interpreted as a fully evolved present-day ephemeris.
- When a run forms more than eight procedural bodies, the benchmark now uses ordered dynamic-programming matching to select the best eight-body subsequence by orbital, mass and radius residuals; unmatched bodies remain explicit unexpected bodies and still fail the planet-count criterion. This avoids shifting every match after an extra inner embryo, but it does not excuse excess bodies.
- The current disk/solid-growth solvers do not yet form a calibrated, multi-seed population. A single seed is not sufficient evidence of procedural reliability.
- The Stage 10A orbital reference still mirrors Astral-1's compact J2000 baseline rather than an independently pinned JPL Horizons state-vector solution.
- The current gas-supply limiter estimates local viscous flow from a single disk snapshot. It does not yet evolve the gas profile while embryos accrete, solve global competition for radial mass flux, or couple gap hydrodynamics back into disk transport.
- The current stage models contain documented approximations; passing a tolerance score is an engineering acceptance criterion, not a universal percentage of scientific truth.

Therefore, this pass establishes the missing orchestration boundary and a real disk-to-embryo-to-system trial path. It does not yet establish 90–100% reproduction of the Solar System. The next acceptance work must run the preset, inspect the actual generated body count and benchmark residuals, replace the single-snapshot gas-supply closure with time-resolved disk/planet coupling, connect Stage 8, and validate multiple seeds and long-term stability.

## Resource bounds

The engine is headless and has no rendering dependency. Disk, migration and encounter substep limits are configurable through `FormationEngineOptions`; the default limits are bounded. The direct encounter solver must remain a short integration segment until a dedicated long-term stability integrator is implemented.

## API

```ts
import {
  runPlanetaryFormation,
  SOLAR_SYSTEM_FORMATION_PRESET
} from "./formation/formation-engine";

const result = runPlanetaryFormation(SOLAR_SYSTEM_FORMATION_PRESET);
console.log(result.system.planets);
console.log(result.benchmark.score, result.benchmark.passed);
console.log(result.archive.checksumFnv1a32);
```
