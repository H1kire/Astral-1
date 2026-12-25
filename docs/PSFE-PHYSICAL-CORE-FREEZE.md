# PSFE Physical Core — Game-Ready Freeze Criteria

Status: game-ready freeze baseline for Astral-1.
Scope: physically grounded procedural generation for a game, not laboratory-grade astrophysical prediction.

## Acceptance checklist

- [ ] Main physical processes execute through the Rust formation pipeline and exchange their required state.
- [ ] Mass ledgers are checked automatically at the major transfer and population stages.
- [ ] The current 2D-to-1D disk-hydrodynamics model is stable and produces plausible game-generation outputs.
- [x] Solid accretion, live pebble/gas accretion, orbital migration, N-body hand-off, collision closure and post-impact continuation are coordinated in the formation workflow.
- [x] N-body integration has game-ready orbital checks, conservation diagnostics, collision detection and guarded post-impact continuation.
- [ ] Small-body populations pass size-distribution and reservoir checks.
- [ ] Multiple initial conditions produce varied and physically plausible systems.
- [ ] A selected system completes generation and receives its object/system information catalog.

## Completed criterion 4 — accretion, migration and collisions

The formation pipeline couples solid-accretion results into the live pebble/disk-growth stage. Live migration advances alongside that disk coupling; gas capture uses the coupled result. The migrated orbital architecture is then handed to the N-body encounter stage.

When physical radii are supplied for all integrated bodies, the encounter stage performs swept-contact detection. A detected contact is passed to the reduced-order giant-impact closure when matching impact settings are supplied. If the caller also supplies the required remnant radius and explicit Cartesian states for any resolved satellite/debris components, the pipeline constructs a conservative post-impact state and resumes N-body integration when no unresolved debris mass remains.

The migration-to-N-body hand-off is intentionally staged and one-way: gas-driven migration occurs while the disk is present; post-dispersal N-body dynamics then evolves the resulting architecture. N-body does not feed forces back into a disk that has already dispersed. This is a deliberate game-ready phase boundary, not a missing bidirectional solver.

Relevant implementation:
- `rust/psfe-core/src/pipeline.rs`
- `rust/psfe-core/src/pebble_accretion_pipeline.rs`
- `rust/psfe-core/src/orbital_migration.rs`
- `rust/psfe-core/src/migration_nbody.rs`
- `rust/psfe-core/src/collision.rs`
- `rust/psfe-core/src/collision_impact.rs`
- `rust/psfe-core/src/post_impact.rs`
- `rust/psfe-core/src/collision_lifecycle.rs`

Game-ready scope boundaries:
- Giant impacts use a reduced-order closure, not SPH or shock-resolved hydrodynamics.
- Physical radii, material/disruption parameters and post-impact Cartesian states are explicit inputs; the engine does not invent them.
- Unresolved debris remains in a mass ledger and blocks post-impact N-body continuation rather than being silently discarded.

Existing regression coverage includes live migration during disk growth, pipeline stage hand-off, N-body encounter integration, swept collision detection, collision mass validation, conservative impact transition and resolved post-impact N-body continuation.

## Completed criterion 5 — N-body dynamics

The N-body stage uses adaptive kick-drift-kick leapfrog integration with pair-timescale timestep control. The solver reports energy, angular-momentum and linear-momentum diagnostics, rejects invalid or under-resolved states, and supports swept physical-radius collision detection. The pipeline derives final osculating orbital elements from the post-encounter Cartesian state and carries them into final planet records.

Post-impact continuation is guarded by mass closure: all material must be represented by resolved bodies within tolerance. This is the intended game-ready approximation; it does not claim to model unresolved debris as individually integrated particles.

Relevant implementation:
- `rust/psfe-core/src/n_body.rs`
- `rust/psfe-core/src/migration_nbody.rs`
- `rust/psfe-core/src/pipeline.rs`
- `rust/psfe-core/src/post_impact.rs`

## Explicitly out of scope for this freeze

- Laboratory-grade or publication-grade numerical accuracy.
- Full 3D disk hydrodynamics or particle-by-particle dust simulation.
- SPH-resolved giant impacts.
- Individual N-body integration of every statistical asteroid/comet.
- Continuous disk-force feedback after the gas disk has dispersed.
- A separate performance gate: Rust/WASM performance has already been established through the project's repeated build, runtime and comparative workflow history; performance is monitored during development, but is not an additional Physical Core freeze criterion.

This freeze records the current game-ready physical scope. It does not prevent later targeted bug fixes or improvements; it prevents expanding the core's scope merely to pursue unnecessary scientific complexity.
