# PSFE Rust/WebAssembly migration architecture

## Decision and non-negotiable constraints

The target is a complete, independent PSFE implementation in Rust, compiled to WebAssembly for browser execution. TypeScript remains the Astral-1 UI, visualization, request validation, progress presentation and serialization boundary; it must not remain a hidden source of formation physics after cutover.

- Work on branch `тест` only. Do not modify `main`.
- Keep the current TypeScript implementation intact as the reference backend until the Rust implementation passes end-to-end parity and physical-invariant validation.
- Python, NumPy, Numba and Cython are removed and must not be reintroduced.
- Do not change GitHub Pages configuration or workflows as part of this migration.
- C++ is not part of the initial port. Add it only if native/WASM profiling identifies a measured hotspot and an isolated kernel has a clear ABI and test strategy.
- A successful Rust compile or a single matching test is not evidence that the full PSFE has been ported.

## Repository audit (branch `тест`)

Audit baseline: branch head `093b7d399815738e8e4a25544597e92a6e7c38a`.

### Existing Rust implementation

The current crate is `rust/psfe-core` (package name `psfe-core`), not the proposed future `rust/psfe` directory. Its current modules are:

| Rust module | Existing scope | Migration status |
|---|---|---|
| `cluster.rs` | Deterministic stellar-cluster initial-condition sampler (Kroupa-like IMF, Plummer positions, approximate virial velocities, metallicity scatter) | Partial; not cluster N-body evolution and not a planetary-system generator |
| `radial_disk_evolution.rs` | 1-D radial viscous gas/dust disk evolution | Partial; must be reconciled with the TS disk-evolution contract |
| `polar_hydrodynamics.rs` | 2-D polar gas/dust hydrodynamics, heating/cooling and diagnostics | Partial; has a TS parity harness for selected scenarios |
| `small_bodies.rs` | Mass-conserving statistical annular reservoirs and size bins | Partial; not small-body N-body evolution |
| `lib.rs` | Native module exports and four JSON WASM functions | No unified formation pipeline yet |

The crate uses Serde/serde_json and optional wasm-bindgen. Its current WASM exports are `generate_cluster_json`, `build_small_body_reservoirs_json`, `run_radial_disk_evolution_json` and `run_polar_hydrodynamics_json`.

The current browser bridge is `src/formation/wasm-hydrodynamics.ts` plus `src/formation/psfe-hydro.worker.ts`. It invokes only the polar hydrodynamics export. The bridge is opt-in; `formation-engine.ts` still constructs and runs the TypeScript `PolarProtoplanetaryHydro`. Radial disk, cluster and small-body Rust functions are not yet composed into a browser-side end-to-end pipeline. There is no checked-in top-level `wasm/` integration directory in the audited tree; the current worker imports the generated package from `src/formation/wasm/pkg`.

### TypeScript reference modules and Rust port destinations

The TypeScript inventory below is the source-of-truth checklist. A file is not automatically a separate physics solver: some modules are orchestration, contracts, post-processing or serialization and should be translated into Rust only where they perform compute or define the cross-language data contract.

| TypeScript reference | Responsibility | Planned Rust destination |
|---|---|---|
| `disk-model.ts` | Disk state, thermodynamics, radial profiles and physical constants | `disk/model.rs`, `physics/constants.rs` |
| `disk-evolution.ts` | Viscous disk evolution, gas/dust flow and accretion allocation | `disk/evolution.rs`, `disk/transport.rs` |
| `polar-hydrodynamics.ts` | 2-D polar gas/dust solver | `hydrodynamics/polar.rs` |
| `dust-growth.ts` | Dust coagulation/growth and drift state | `dust/growth.rs` |
| `planetesimal-formation.ts` | Conversion of concentrated solids into planetesimals | `planetesimals/formation.rs` |
| `small-body-reservoir.ts` | Residual solids, reservoirs and size distributions | `small_bodies/reservoir.rs` |
| `embryo-seeding.ts` | Initial embryo population and spacing policy | `accretion/seeding.rs` |
| `pebble-accretion.ts` | Pebble capture requests, rates and mass flow | `accretion/pebble.rs` |
| `embryo-accretion.ts` | Planetesimal/embryo growth and mergers | `accretion/embryo.rs` |
| `gas-reservoir-allocation.ts` | Shared/local nebular gas budget allocation | `accretion/gas_allocation.rs` |
| `planetary-gas-coupling.ts` | Coupled gas accretion, envelope growth and disk coupling | `accretion/gas_coupling.rs` |
| `migration-engine.ts` | Type-I/II migration, torque traps, resonances and orbital frames | `migration/engine.rs`, `migration/resonance.rs` |
| `encounter-dynamics.ts` | Close encounters, scattering and gravitational integration | `nbody/encounters.rs` |
| `nbody-transfer.ts` | Conversion to final N-body-compatible state | `nbody/transfer.rs` |
| `stellar-evolution.ts` | Stellar endpoint evolution and mass-loss regime | `stellar/evolution.rs` |
| `atmosphere-evolution.ts` | Atmospheric composition, inventories and loss/evolution | `planetary/atmosphere.rs` |
| `celestial-body-structure.ts` | Layered body structure and geometry | `planetary/structure.rs` |
| `interior-model.ts` | Core/mantle/volatile interior model | `planetary/interior.rs` |
| `material-inventory.ts` | Material reservoirs, phases and mass bookkeeping | `planetary/materials.rs` |
| `planetary-thermal-evolution.ts` | Thermal history and cooling | `planetary/thermal.rs` |
| `planetary-postprocessing.ts` | Final body physics composition and classification inputs | `planetary/postprocess.rs` |
| `planet-classification.ts` | Planet class and solid-composition classification | `planetary/classification.rs` |
| `giant-impact-formation.ts` | Giant-impact outcomes and impact-generated satellites | `collisions/giant_impact.rs` |
| `embryo-collisions.ts` | Close-encounter embryo mergers | `collisions/embryo.rs` |
| `gravitational-capture.ts` | Gravitational capture criteria/outcomes | `collisions/gravitational_capture.rs` |
| `planetary-capture.ts` | Planetary capture criteria/outcomes | `collisions/planetary_capture.rs` |
| `impact-satellite-formation.ts` | Satellite formation from impact debris | `satellites/impact.rs` |
| `satellite-formation.ts` | Satellite accretion from circumplanetary disk | `satellites/formation.rs` |
| `satellite-capture.ts` | Dissipative satellite capture | `satellites/capture.rs` |
| `satellite-tidal-evolution.ts` | Tidal migration, heating and terminal events | `satellites/tides.rs` |
| `circumplanetary-disk-formation.ts` | Circumplanetary disk and satellite-system orchestration | `satellites/disk_formation.rs` |
| `circumplanetary-disk-accretion.ts` | Circumplanetary mass accretion | `satellites/disk_accretion.rs` |
| `circumplanetary-disk-evolution.ts` | Circumplanetary disk evolution | `satellites/disk_evolution.rs` |
| `ring-system.ts` | Ring evolution and satellite interactions | `satellites/rings.rs` |
| `satellite-system-capacity.ts` | Reduced-order satellite capacity estimate | `satellites/capacity.rs` |
| `planetary-interaction-pipeline.ts` | Explicit event orchestration across collision/capture modules | `collisions/pipeline.rs` |
| `system-finalization.ts` | Final stellar/planetary records, mass ledger and diagnostics | `formation/finalization.rs` |
| `system-architecture.ts` | Derived architecture and Earth-like candidate report | `formation/architecture.rs` |
| `formation-archive.ts` | Stage history and archive serialization | `formation/archive.rs` |
| `system-export.ts` | Astral-1-facing system export adapter | Keep TS as boundary adapter; define matching Rust DTO |
| `formation-engine.ts` | Full stage orchestration, presets, seed handling and history | `formation/pipeline.rs`, `formation/config.rs`, `formation/result.rs` |

Additional TypeScript files are integration/bridge code, not independent physical stages:
- `wasm-hydrodynamics.ts`: current typed JSON adapter; replace with a unified Rust API bridge after the Rust pipeline exists.
- `psfe-hydro.worker.ts`: current single-solver worker; evolve into a general PSFE worker with progress, cancellation and final-result messages.

## Target repository layout

The destination is a deliberate separation between native Rust source, generated WASM bindings and browser orchestration:

```text
Astral-1/
├── src/
│   └── formation/              # retained TS reference + UI-facing adapters
├── rust/
│   └── psfe/                   # complete Rust PSFE crate
│       └── src/
│           ├── physics/
│           ├── disk/
│           ├── hydrodynamics/
│           ├── dust/
│           ├── planetesimals/
│           ├── accretion/
│           ├── migration/
│           ├── nbody/
│           ├── stellar/
│           ├── planetary/
│           ├── collisions/
│           ├── satellites/
│           └── formation/
└── wasm/                       # browser package/build integration
```

The existing `rust/psfe-core` is not deleted or blindly renamed. First reconcile its tested solvers and public DTOs with the new crate layout; preserve proven implementations and their tests. The final crate name/path can be changed only after build scripts, CI and imports are migrated consistently.

## Canonical pipeline and dependency order

The full Rust API must accept versioned initial conditions and return a complete, serializable system plus stage history and diagnostics. The intended stage graph is:

1. Validate config, seed, model version, units and physical ranges.
2. Construct stellar preset and protoplanetary disk.
3. Derive physically motivated disk structures (condensation fronts, pressure features) from disk state and explicit scenario inputs.
4. Evolve gas/dust hydrodynamics and radial disk transport.
5. Evolve dust growth/drift and form planetesimals.
6. Build residual small-body reservoirs and seed embryos.
7. Evolve planetesimal and pebble accretion, including globally consistent solid/gas budgets.
8. Evolve gas envelopes and orbital migration, including stable trap/resonance handling.
9. Resolve N-body encounters and explicitly supplied collision/capture events.
10. Evolve stellar endpoint and mass loss.
11. Evolve planetary interiors, atmospheres, thermal state and material inventories.
12. Form/evolve circumplanetary disks, satellites, tides and rings.
13. Finalize system records, mass ledgers, architecture, diagnostics and archive.

This is a dependency map, not a claim that every stage must execute in a single fixed order for every physical scenario. Stage activation and event ordering must be explicit and deterministic in the versioned configuration.

## Cross-language data contract

Before broad physics ports, define Rust-owned, versioned DTOs for:
- `FormationConfig`: seed, model version, stellar input, disk input, scenario, solver settings and enabled physics.
- `FormationProgress`: stage ID, elapsed simulated time, progress counters and diagnostic summary.
- `FormationResult`: star, planets, satellites, rings, small-body reservoirs, architecture, mass/energy/angular-momentum ledgers, caveats and full stage history.
- `StageDiagnostics`: step counts, mesh resolution, wall time, conservation residuals, stability limits and solver warnings.

Contract rules:
- Use SI units internally; encode unit-bearing field names or document units in the schema.
- Use stable IDs and explicit enums rather than free-form strings for machine decisions.
- Preserve seed and model version in every archive/result.
- Reject NaN/infinity and invalid ranges at the boundary; do not silently coerce malformed input.
- Version the serialized schema and support deterministic round-trips.
- Do not use JSON serialization as an internal numerical data structure. JSON is only the boundary/archive format; use typed Rust structures and contiguous arrays internally.
- Distinguish a computed zero from unavailable/not-modeled data.
- Report approximations and unsupported physics as explicit caveats.

## Migration and acceptance gates

### Gate A — audit and contracts
- Complete the per-file inventory and dependency graph.
- Identify pure numerical kernels, orchestration, DTOs, diagnostics and presentation-only code.
- Record current TS tests and Rust tests by subsystem.
- Freeze representative reference fixtures (config + seed + model version + stage outputs) from the TypeScript implementation.
- Define canonical units, deterministic RNG contract and tolerances.

### Gate B — independent Rust pipeline
- Implement a native Rust pipeline that can run from initial conditions through finalization without calling TypeScript.
- Port/reconcile all physical modules, not only disk solvers.
- Preserve mass, angular momentum and energy accounting where the model defines those budgets.
- Add native tests for module invariants, limiting cases, convergence and deterministic replay.
- Keep TypeScript untouched as the reference.

### Gate C — WASM and Worker
- Compile the same Rust pipeline to `wasm32-unknown-unknown`.
- Add a dedicated Worker interface for start/progress/cancel/result/error.
- Keep the main thread limited to config creation, display and result conversion.
- Test large systems, memory bounds, worker failure and cancellation; do not block rendering.

### Gate D — parity and physical validation
- Run TS and Rust with identical inputs, seed, model version, constants and explicit solver settings.
- Compare intermediate stage outputs as well as final star, planets, masses, radii, compositions, orbits, classifications, satellites and reservoirs.
- Use deterministic equality where algorithms are intended to be identical; otherwise use documented absolute/relative tolerances and explain algorithmic differences.
- Test a matrix of stellar masses, metallicities, disk masses/lifetimes and formation scenarios. A single solar-like case is insufficient.
- Validate independent physical invariants (mass, angular momentum, energy where applicable), positivity, ordering, orbital stability and finite values.
- Require successful native tests, WASM integration tests, TypeScript reference tests and physical validation artifacts.

### Gate E — runtime cutover
- Switch the application to the Rust/WASM full-pipeline API only after Gates B–D pass.
- Verify browser output against native Rust output.
- Keep the TS reference harness available during a soak period.
- Delete TS numerical solvers only after the user-visible application demonstrably runs full formation with Rust/WASM alone and the parity evidence is retained.

## Current implementation status

- Rust core contains executable disk evolution, dust growth, planetesimal conversion, embryo seeding, solid/gas accretion, orbital migration, direct N-body integration and orbital-state initialization.
- The Rust pipeline orchestrates these stages and exposes an incomplete result envelope; it is not yet a complete star-system generator.
- Opt-in browser Workers exist for the Rust pipeline and giant-impact calculation. They do not replace the production TypeScript formation engine.
- Giant-impact and impact-debris satellite formation are implemented as reduced-order closures. The Rust pipeline accepts explicit `impactEvents`, records a dedicated `giant-impact-formation` snapshot and mass ledger, and does not infer collision events from the current N-body solver. A separate opt-in collision-impact closure now accepts a detected `CollisionCandidate`, requires the caller to select the target body and provide disruption-specific energy, parent orbit, stellar mass, debris density and optional ejecta-speed fraction, then returns the reduced-order impact/debris/satellite result. It is exposed through a dedicated WASM Worker and typed TypeScript bridge; it does not mutate the N-body snapshot or auto-append an impact to the formation pipeline.
- Rust exposes a swept-sphere collision-candidate kernel and an opt-in collision-aware N-body integrator. The integrator invokes the detector after each leapfrog half-kick and before committing the drift, halts at the earliest geometric contact, advances all bodies to a mutually time-aligned contact estimate and returns the event plus a partial N-body snapshot. At that event it evaluates Newtonian accelerations at the contact geometry and re-centers the leapfrog half-step velocities to the contact instant with a local second-order correction; the collision candidate's relative speed is updated from those event-time velocities. It is available through a dedicated WASM Worker and typed TypeScript bridge; the legacy point-mass API remains unchanged. The event is not automatically passed to Giant Impact Formation because disruption energy, material density and orbital context must be supplied explicitly. No merger, fragmentation, collision impulse or post-impact trajectory is yet resolved. Event-time velocity re-centering is a local numerical correction, not a physical collision impulse.
- Production formation and full-run parity still rely on the TypeScript reference implementation. No full Rust/WASM cutover has been completed; old TypeScript solvers must remain available.

## Next implementation batches

1. Validate the reduced-order collision-to-impact closure against published SPH/hydrodynamic reference cases; keep material thresholds and closure inputs explicit and do not invent impact properties.
2. Add physical models for unresolved debris trajectories and gravitational coupling before enabling continuation when unresolved debris mass is non-zero.
3. Continue porting remaining stellar, planetary, atmosphere, satellite and late-evolution stages into Rust, with conservation and convergence tests.
4. Build a repeatable TS/Rust intermediate-stage parity suite; only consider runtime cutover after the complete pipeline and browser Worker pass it.



## Validated post-impact N-body continuation

The opt-in `continue_post_impact_nbody_json` API and `psfe-post-impact-continuation.worker.ts` bridge continue a post-impact state only when the unresolved debris mass is zero within the documented numerical tolerance. The function validates the transition's mass and linear-momentum ledgers, confirms that the resolved bodies contain the complete pre-impact system mass and momentum, then invokes the existing fixed-step Newtonian N-body integrator.

A transition with any material unresolved-debris ledger is rejected. This is intentional: the current point-mass solver has no spatial distribution or gravitational field for unresolved debris, so integrating only the resolved bodies would silently omit mass and dynamics. The continuation does not resolve impact energy/angular-momentum residuals into remnant spin or heat, and it does not model finite radii, tides, fragmentation, disk forces or subsequent collisions. The new tests cover a fully resolved continuation and rejection when unresolved debris remains.

## Deterministic RNG contract (initial implementation)

The Rust core now owns a shared RNG primitive in `rust/psfe-core/src/rng.rs`:

- Algorithm ID: `splitmix64-fnv1a64-box-muller-v1`.
- Integer stream: SplitMix64 with fixed 64-bit wrapping constants.
- Uniform values: the open interval (0, 1), avoiding inverse-CDF singularities.
- Normal values: Box-Muller cosine branch.
- Text seed hashing: UTF-8 FNV-1a 64-bit; this is a reproducibility hash, not a security primitive.
- Pipeline subsystems can derive independent streams with `for_stream(master_seed, stream_id)`. Stream IDs are stable identifiers, not display labels.

The existing stellar-cluster sampler now uses this shared implementation without changing its numeric seed path or draw order. This preserves its prior deterministic sequence while removing a duplicated private RNG implementation. The shared RNG has a golden integer test vector, text-seed repeatability tests, subsystem stream-separation tests and finite-range checks.

Rules for future stochastic modules:

1. Use a stable, documented stream ID per physical subsystem and, where needed, per object ID.
2. Never share one mutable RNG across unrelated stages; a new random draw in dust growth must not perturb embryo seeding or satellite formation.
3. Persist the RNG algorithm ID and master seed in parity fixtures and generated-system metadata before full pipeline cutover.
4. Any change to the integer generator, seed hash, uniform mapping or normal transform is a reproducibility-breaking model change and requires a new algorithm ID plus refreshed reference fixtures.
5. This establishes deterministic random streams only; it does not itself implement the missing physical stages or prove TS/Rust parity.


## Post-impact N-body state transition

The opt-in `post_impact` module now consumes a previously validated `CollisionImpactClosureResult` and an explicit pre-impact N-body body list. It verifies that the event IDs exist, the collision masses match the selected bodies, the remnant/debris mass ledger closes, IDs are unique and the requested remnant radius is valid.

The transition removes the two colliding bodies and inserts a remnant. Reaccreted debris is added to remnant mass. If the reduced-order satellite closure predicts a satellite, the caller must supply its explicit Cartesian N-body state (position, velocity and matching mass); the transition never invents orbital phase or orientation from scalar orbital diagnostics. The remnant position and velocity are then adjusted so that the remnant, caller-supplied satellite and unresolved debris ledger close the pair centre-of-mass position and linear momentum. Unaffected bodies are copied unchanged. The caller-supplied remnant physical radius is retained; the point-mass N-body integrator itself still does not model finite radii.

Ring, unbound, unstable and residual debris are not silently deleted: their combined mass and co-moving linear momentum are retained in an unresolved ledger. The transition validates the full debris partition (bound/unbound, reaccreted, ring, satellite, residual and unstable) against the impact closure before accepting it. This closes total mass and linear momentum under the explicit bookkeeping assumption that unresolved debris shares the pair COM velocity. The result also records the pre/post orbital angular-momentum difference and energy difference as unresolved residuals. These residuals are diagnostics, not a resolved spin/thermal/ejecta model and not proof of physical conservation by the reduced-order impact closure.

The API is exposed as `transition_to_post_impact_state_json` and through the dedicated `psfe-post-impact.worker.ts` / `transitionRustPostImpactStateInWorker` browser bridge. It is opt-in and does not modify the production formation engine or automatically chain the collision detector, impact closure and transition. The caller remains responsible for supplying the remnant radius and deciding when to accept the returned state.

Tests cover mass and linear-momentum ledger closure, deterministic replay, preservation of unaffected bodies, complete debris partition validation, explicit satellite materialization, missing satellite state, missing/duplicate IDs, mismatched impact masses, invalid remnant radius, non-finite debris-ledger values and invalid collision-event diagnostics. The transition rejects non-finite initial-debris and reported ledger-error values rather than allowing NaN comparisons to bypass closure checks; it also validates collision time, relative speed and impact-parameter range before constructing the state. The transition does not resolve debris trajectories, collision impulses, remnant spin, fragment distributions, thermal energy partition or subsequent close encounters.
