# PSFE TypeScript → Rust migration audit
Audit date: 2026-12-20
Branch: `тест`
Audited head before Stage 8A commit: `3dffaf1e9341f9b7ad19bee4368b838534ffd674`

## Purpose and migration rule

The objective is a functional port of the existing TypeScript PSFE to an independent Rust/WASM implementation. This is not a module-by-module redesign or a campaign to perfect each Rust solver before translating the rest.

For every TypeScript source file, classify its responsibility and map it to the Rust implementation. Port the existing behavior, data contracts, stages, defaults, diagnostics and integration points first. Rust-specific improvements already present may remain when they are compatible, tested and do not silently change the reference behavior. Any deliberate algorithmic difference must be documented and covered by parity tests.

TypeScript remains the reference implementation and the browser-facing UI/worker/serialization layer until the Rust pipeline reaches end-to-end parity. Do not delete or bypass the TypeScript physics prematurely.

## Repository shape observed

- TypeScript reference: `src/formation/`, with the main orchestration in `formation-engine.ts`.
- TypeScript verification: `tests/formation-*.test.ts` and `tests/psfe-*.test.ts`.
- Rust implementation: `rust/psfe-core/` (not yet the originally proposed `rust/psfe/` directory).
- Rust/WASM bridge: generated package under `src/formation/wasm/pkg`, typed adapters and dedicated workers under `src/formation/`.
- Rust crate uses Serde/serde_json and optional wasm-bindgen. No Python/server runtime is involved.
- Current production orchestration remains TypeScript. Rust `pipeline.rs` is an executable early-stage pipeline, not a complete planetary-system generator.

## Per-module migration matrix

Status meanings:
- **Partial** — a Rust counterpart exists, but its feature set, configuration, output contract, or integration does not yet cover the TypeScript reference.
- **Missing** — no corresponding Rust implementation was found in the audited crate.
- **Boundary** — intentionally remains TypeScript as application integration/serialization, but must consume the canonical Rust result contract.
- **Rust addition** — useful Rust functionality with no one-to-one TypeScript source; retain it, but do not count it as a completed port of an unrelated TS module.

| TypeScript source | Rust counterpart at audited head | Status / gap |
|---|---|---|
| `disk-model.ts` | `radial_disk_evolution.rs` | Partial: disk parameters/state are embedded in radial solver; reconcile all TS state, composition, thermodynamics and defaults. |
| `disk-evolution.ts` | `radial_disk_evolution.rs` | Partial: 1-D radial transport exists; verify pressure bumps, all transfer paths, diagnostics and exact input/output behavior. |
| `polar-hydrodynamics.ts` | `polar_hydrodynamics.rs` | Partial: 2-D polar solver exists; parity currently covers selected cases, not full engine integration. |
| `dust-growth.ts` | `dust_growth.rs` | Partial: one-population closure exists; compare all TS options, snapshots and mass/transport behavior. |
| `planetesimal-formation.ts` | `planetesimal_formation.rs` | Partial: threshold conversion exists; reconcile candidate rules, options and output details. |
| `small-body-reservoir.ts` | `small_bodies.rs` | Partial: annular statistical reservoirs exist; full TS distributions and pipeline hand-off need reconciliation. |
| `embryo-seeding.ts` | `embryo_seeding.rs` | Partial: seed extraction exists; compare selection modes, spacing, limits and deterministic behavior. |
| `pebble-accretion.ts` | — | Missing. |
| `embryo-accretion.ts` | `solid_accretion.rs` | Partial: feeding-zone solid accretion exists; TS embryo mergers and all growth pathways are not covered. |
| `gas-reservoir-allocation.ts` | — | Missing. |
| `planetary-gas-coupling.ts` | `gas_accretion.rs` + radial disk transfer | Partial: Kelvin–Helmholtz requests and disk transfer exist; complete coupled TS behavior and shared allocation are not ported. |
| `migration-engine.ts` | `orbital_migration.rs` | Partial: secular Type-I/II migration exists; TS resonance capture, trap behavior, history and coupling need parity. |
| `encounter-dynamics.ts` | `n_body.rs`, `orbital_state.rs`, `collision.rs` | Partial: direct gravity and geometric collision detection exist; TS encounter/scattering/event semantics are not a full port. |
| `nbody-transfer.ts` | `orbital_state.rs`, `migration_nbody.rs` | Partial: orbital-state hand-off exists; compare all TS conversion and diagnostics. |
| `stellar-evolution.ts` | — | Missing. |
| `atmosphere-evolution.ts` | — | Missing. |
| `celestial-body-structure.ts` | — | Missing. |
| `interior-model.ts` | — | Missing. |
| `material-inventory.ts` | — | Missing. |
| `planetary-thermal-evolution.ts` | — | Missing. |
| `planetary-postprocessing.ts` | — | Missing. |
| `planet-classification.ts` | — | Missing. |
| `giant-impact-formation.ts` | `impact.rs` | Partial: reduced-order impact closure exists; compare TS equations, options, diagnostics and output contract. Neither implementation is SPH. |
| `embryo-collisions.ts` | `collision.rs`, `n_body.rs` | Partial: swept-sphere collision candidates and stop-at-contact exist; TS merger/encounter outcomes are not ported. |
| `gravitational-capture.ts` | `satellite_interactions.rs` | Partial: explicit dissipation energy, Kepler capture outcome and Hill-stability test ported; full three-body dynamics remain out of scope. |
| `planetary-capture.ts` | `satellite_interactions.rs` | Partial: explicit-energy-loss post-encounter capture classification ported; not a full star-host-intruder integration. |
| `impact-satellite-formation.ts` | `impact.rs` | Partial: reduced-order impact debris/satellite outcome exists; parity and full coupling remain. |
| `satellite-formation.ts` | `satellite_formation.rs` | Partial: deterministic 1-D CPD oligarchic formation is ported with Roche/Hill limits, mutual-Hill spacing, optional exponential migration and no fixed moon-count ceiling; CPD hydrodynamic formation and full parity/integration remain. |
| `satellite-capture.ts` | `satellite_interactions.rs` | Partial: fixed-angular-momentum dissipative capture, Roche/Hill rejection and captured-moon diagnostics ported. |
| `satellite-tidal-evolution.ts` | `satellite_tides.rs` | Partial: constant-Q parent tide, circular orbit, synchronization/Roche/Hill stopping, angular-momentum ledger and history ported; multi-moon and satellite-raised tides remain absent. |
| `circumplanetary-disk-formation.ts` | — | Missing. |
| `circumplanetary-disk-accretion.ts` | `satellite_formation.rs` | Partial: finite incoming-mass routing to disk/planet/escape is ported; capture fractions remain explicit caller-supplied closures. |
| `circumplanetary-disk-evolution.ts` | `satellite_formation.rs` | Partial: conservative rate-integrated accretion/photoevaporation/stripping/transfer ledger is ported; rates remain upstream inputs. |
| `ring-system.ts` | `satellite_interactions.rs` | Partial: one-zone viscous spreading, optical-depth/scale-height diagnostics, moon/debris partition and mass ledger ported. |
| `satellite-system-capacity.ts` | — | Missing. |
| `planetary-interaction-pipeline.ts` | `collision_impact.rs`, `post_impact.rs` | Partial: explicit collision→impact bookkeeping path exists; capture, circumplanetary and satellite interaction branches are absent. |
| `system-finalization.ts` | — | Missing. |
| `system-architecture.ts` | — | Missing. |
| `formation-archive.ts` | — | Missing as a complete TS-equivalent archive/history implementation. |
| `formation-engine.ts` | `pipeline.rs` + `contracts.rs` | Partial: Rust pipeline executes early stages only; full TS stage graph, presets, orchestration and finalized output are not present. |
| `system-export.ts` | — | Boundary: keep the Astral-1 presentation adapter in TS, but define and consume a stable complete Rust result DTO. |
| `wasm-hydrodynamics.ts`, workers | typed WASM adapters/workers | Partial integration: individual worker paths exist; a single production full-pipeline worker with progress/cancel/result is not complete. |

## Rust modules that are additions, not completed TS ports

- `cluster.rs`: stellar-cluster initial-condition sampler; no direct equivalent in the current TS planetary formation engine.
- `rng.rs`: shared deterministic Rust RNG; useful infrastructure, but not a substitute for porting TS stochastic stages.
- `contracts.rs`: versioned cross-language request/result contracts; required infrastructure.
- `collision_impact.rs`, `post_impact.rs`: explicit collision-to-impact and post-impact bookkeeping/continuation extensions. They are valuable, but do not replace missing collision, capture, satellite or planetary evolution modules.
- `orbital_state.rs`: shared orbital conversion/state support.

## Current conclusion

The previous rough estimate of approximately 30% was a high-level functional estimate, not a file-by-file parity measurement. The audit confirms that the Rust implementation contains a meaningful early formation chain and several deeper specialist kernels, but it does **not** yet reproduce the complete TypeScript PSFE. The four broad areas previously named are not the only remaining work: pebble accretion, gas allocation/coupling, encounter outcomes, capture, classification, finalization, architecture, archive and export contracts also matter.

Do not calculate migration completion by counting files. The next progress report must be based on weighted functional coverage: (1) TS behavior represented in Rust, (2) connected to the Rust pipeline, (3) tested against TS fixtures, and (4) exposed through the WASM boundary. A module existing in Rust but not wired into the pipeline does not count as fully ported.

## Revised work order

1. Freeze the TS module contracts and representative deterministic fixtures for each subsystem.
2. Reconcile existing Rust counterparts against their TS sources; fill missing behavior rather than polishing already-working kernels.
3. Port missing core formation blocks in dependency order: pebble accretion and gas allocation/coupling; full migration/encounter outcomes; stellar evolution; planetary classification/materials/interior/structure/atmosphere/thermal evolution; collision and capture branches; circumplanetary disks, satellites, tides and rings.
4. Port finalization, architecture reports, archive/history and complete result DTOs.
5. Connect every stage in one independent Rust pipeline and a single WASM Worker interface.
6. Run intermediate-stage TS/Rust parity fixtures and independent physical-invariant tests across a matrix of stars/disks/scenarios.
7. Only after all gates pass, switch production runtime to Rust/WASM. Keep TS as reference until then.

## Scope discipline for future batches

Each batch should translate a coherent group of TS functionality into Rust, including types, options, defaults, validation, diagnostics, tests and pipeline wiring. Avoid spending a batch solely on increasing the fidelity of one already-present Rust module unless a TS parity defect or a required physical invariant demands it. Preserve documented Rust improvements when they are compatible; explicitly record any behavior that intentionally differs from TS.

## 2026-12-21 update — capture and ring evolution (Stage 8B/8D)

- Added `satellite_interactions.rs` with TypeScript-compatible dissipative satellite capture, gravitational/planetary encounter capture classification, and one-zone particulate-ring evolution.
- Capture retains the TypeScript requirement for an explicit energy-loss closure, conserves specific angular momentum during satellite capture, rejects parent impact/Roche crossing/unstable Hill orbits, and reports unbound/collision/unstable outcomes without inventing capture.
- Ring evolution ports the TypeScript defaults (0.65 satellite accretion efficiency; 1e16 kg minimum moon), viscous timescale, optical depth, scale height, Roche-limited spreading, representative moon formation and debris/mass closure.
- Added four WASM JSON entry points and Rust tests for capture validation, ring spreading, mass conservation and invalid Roche geometry.
- These are standalone opt-in WASM stages. They are not yet connected to the full Rust formation pipeline; three-body encounter resolution and detailed ring hydrodynamics remain explicit limitations.

## 2026-12-21 update — atmosphere and classification

- `atmosphere-evolution.ts` → `planetary_atmosphere.rs`: standalone Rust port of the finite-reservoir atmospheric prescription, including Kelvin–Helmholtz H/He capture, optional local gas supply ceiling, volatile outgassing, energy-limited XUV escape, optional single impact-stripping event, atmospheric species inventory, pressure/scale-height/Jeans diagnostics, history and mass ledger. Exported through WASM JSON and a browser worker.
- `planet-classification.ts` → `planet_classification.rs`: standalone Rust port of the nine TypeScript classification branches, thresholds, confidence, rationale and caveats. Exported through WASM JSON and the same browser worker.
- Initial Rust unit tests cover mass closure, finite gas/envelope caps, explicit zero-energy impact presence, invalid composition, rocky and mini-Neptune classification.

**Still not complete:** the orchestration in `planetary-postprocessing.ts` has not been ported. Gas allocation, interior structure, thermal evolution, material inventory, atmosphere and classification are not yet assembled into one Rust postprocessing stage. No claim of end-to-end TypeScript/Rust parity is made yet.


## 2026-12-21 update — integrated planetary post-processing

- Added `planetary_postprocessing.rs`, composing the existing Rust gas-reservoir allocation, interior structure, atmosphere evolution, thermal evolution, material inventory, universal body structure and planet classification into one Stage 10C system call.
- The request contains the 128-cell gas snapshot, radial grid, disk alpha viscosity, stellar epoch/luminosity/mass, embryos and each embryo's disk-derived solid composition. Optional pre-accreted envelopes preserve the TypeScript behavior of skipping a second nebular allocation.
- The output mirrors the TypeScript snapshot/body structure and includes system/body mass ledgers, finite gas allocation, local viscous supply and gap reduction, atmosphere/interior/thermal histories, material inventory, universal structure and classification.
- Added WASM JSON export, TypeScript adapter, dedicated browser Worker and Rust integration tests for end-to-end stage composition, finite gas allocation, pre-accreted envelopes, empty embryo sets and validation.
- Boundary note: the caller must sample the TypeScript disk's condensation-zone composition and pass it per embryo; the Rust solver does not deserialize the TypeScript class instance. This is a deliberate data-transfer boundary, not full PSFE pipeline migration. The Rust integrated stage is now available, but TypeScript/Rust numerical parity fixtures and replacement of the existing TypeScript caller remain follow-up work.


## 2026-12-21 update — CPD reservoirs and satellite formation (Stage 8A)

- Added `satellite_formation.rs` with a Rust port of the current TypeScript `satellite-formation.ts` behavior: SI validation, default settings, annular solid-mass integration, fluid Roche reservoir, 0.4-Hill stable boundary, local annular maxima, deterministic mass ranking, mutual-Hill rejection, optional exponential inward migration, moon radii/periods and ring/residual/satellite mass closure.
- The candidate selection has **no configured satellite-count ceiling**. A zero-moon outcome remains valid when no annulus passes the physical/model thresholds.
- Ported `circumplanetary-disk-accretion.ts` and `circumplanetary-disk-evolution.ts` mass routing into the same module, preserving the TypeScript closure parameters and donor-side transfer accounting.
- Added Rust tests for Roche/Hill constraints, mass conservation, deterministic multi-moon formation, no artificial moon cap, inward migration into the ring reservoir, CPD accretion/evolution ledgers and invalid input rejection.
- Added three WASM JSON exports plus a typed TypeScript adapter and dedicated Worker. The new Rust functions are opt-in and are not yet wired into the production TypeScript formation-engine stage graph.
- **Not included in this batch:** CPD radial gas/solid profile generation from circumstellar disk snapshots, 2-D CPD hydrodynamics, satellite capture, tidal evolution, ring spreading/viscous evolution and system-wide capacity estimates. These remain separate audited modules.


## 2026-12-21 update — satellite tidal evolution

- Added `satellite_tides.rs`, porting the TypeScript constant-Q equilibrium tide raised on the parent, including the 0.25 moment-of-inertia default, 512 integration steps, bounded step count, synchronization root solve, Roche/Hill terminal events, full history frames, mechanical-energy dissipation and exact equal/opposite angular-momentum transfer.
- Added WASM JSON entry point, typed TypeScript bridge, dedicated browser Worker and Rust tests for angular-momentum closure, history cardinality and invalid Roche/Hill/step settings.
- This is an opt-in standalone stage; it is not yet wired into the Rust full-system pipeline or browser Worker. The circular, coplanar, parent-only tide assumptions are retained and documented.


## 2026-12-21 update — circumplanetary supply and system capacity

- Added \`circumplanetary_formation.rs\` as a Rust counterpart for \`circumplanetary-disk-formation.ts\`: it consumes the live circumstellar gas/solid/temperature/Stokes profiles, allocates shared annuli across planetary feeding zones, computes the Hill-cross-section geometry and bounded aerodynamic capture closure, derives a Hill-shear angular-momentum CPD profile, and hands the resulting profile into the existing Rust satellite-formation kernel.
- The stage reports per-planet gas/solid supply, incoming Stokes number, geometry and drag fractions, captured/circularized/uncircularized reservoirs, satellite outcomes, and explicit reduced-order caveats. It retains valid zero-satellite outcomes and does not impose a moon-count ceiling.
- The same module ports \`satellite-system-capacity.ts\`: residual solids are shared across overlapping feeding zones without double counting; Roche/Hill stable widths, mass-budget counts, mutual-Hill orbital packing, configurable mass thresholds and system upper bounds are returned. This is an optimistic capacity bound, not a prediction of actual moon counts.
- Added two WASM JSON entry points, a typed TypeScript bridge and a dedicated browser Worker. Native Rust tests cover capacity mass accounting, zero residual solids, profile validation, overlapping CPD feeding zones and satellite result cardinality.
- These are opt-in Rust/WASM stages. The main TypeScript formation engine still owns production orchestration; CPD gas hydrodynamics, resolved pebble trajectories, CPD viscosity/fragmentation, moon-moon N-body evolution and full TS/Rust numerical parity remain outstanding.


- Conservation correction: review of the TypeScript CPD annulus allocator showed that overlapping feeding-zone overlap fractions could sum above one for a single physical annulus. The TypeScript reference and Rust port now normalize weighted overlap against the larger of the cell area and total weighted overlap. This preserves the intended one-cell/one-reservoir accounting while retaining proportional sharing and leaves non-overlapping material unallocated.


## 2026-12-21 update — composed satellite-system lifecycle

- Added \`satellite_system_pipeline.rs\`, a Rust orchestration layer that composes CPD formation, dissipative satellite capture, gravitational/planetary encounter capture, ring evolution, satellite tides, circumplanetary disk accretion and CPD depletion into one deterministic request/result contract.
- The pipeline preserves rejected/unbound capture outcomes, builds a canonical satellite list, rejects duplicate IDs and unknown tidal targets, and applies the circular-orbit tidal solver only to near-circular satellites. Eccentric captured bodies are deliberately not sent through a circular-only tide model.
- Added a source-separated satellite mass ledger and an explicit warning that independently supplied CPD, capture and ring reservoirs must not double-count the same physical material. CPD accretion/depletion results remain separately reported and are not silently injected into a radial disk profile.
- Added a single WASM JSON entry point, typed browser bridge and dedicated Worker. Rust tests cover empty/zero-satellite systems, rejected capture retention and invalid tidal references.
- This is a composed opt-in Rust lifecycle. It does not yet replace the TypeScript production orchestrator, solve eccentricity damping, resolve three-body capture, or couple CPD gas hydrodynamics and moon N-body evolution.


## 2026-12-21 correction — TypeScript local-peak tolerance declaration

- The first CI run after aligning the TypeScript/Rust local-annulus peak comparison failed because the TypeScript comparison referenced `LOCAL_MASS_PEAK_RELATIVE_TOLERANCE` without declaring the constant in `satellite-formation.ts`.
- Declared the shared relative tolerance as `1e-12` next to the TypeScript satellite-formation defaults. The Rust side already declares the matching `1.0e-12` constant.
- This was a runtime reference error, not a physical-model or Rust/WASM compilation failure. The 17 downstream test failures were cascading failures from this single missing declaration; the next CI run must confirm the full test suite and physical validation.


## 2026-12-21 — residual-lifetime pebble accretion integrated into Rust formation pipeline

- The Rust pipeline previously advanced the radial disk through the full configured disk lifetime before dust growth, then ran embryo solid accretion and gas capture against that already-aged disk. This did not match the TypeScript engine's clock, which advances the disk through solid growth first and then evolves the remaining lifetime during disk/planet coupling.
- The radial disk stage now advances through `solidGrowthDurationSeconds`. If a residual disk lifetime remains, the Rust orchestrator runs a time-stepped pebble-accretion stage (25 kyr nominal interval, capped at 256 steps) against the live radial disk.
- Each interval advances the gas/dust disk, computes simultaneous pebble requests for all embryos, allocates each annulus' finite dust inventory proportionally, updates embryo core masses, and records a dust mass ledger. The updated core masses feed the subsequent Rust gas-accretion planner and migration hand-off.
- Added explicit `pebble-accretion` stage diagnostics and archived snapshots. The stage is omitted when no residual disk lifetime remains; no artificial embryos or pebble mass are introduced.
- This is a meaningful integration step, but it is not yet full TypeScript parity: Rust envelope accretion remains a separate post-coupling closure, migration does not yet reproduce TypeScript resonance/trap/live-gas feedback, and the Rust pipeline is not yet the production backend of `runPlanetaryFormationInternal`.


## 2026-12-21 — time-coupled pebble and gas-envelope growth

- Extended the residual-lifetime Rust disk loop so each coupling interval advances the radial gas/dust disk, allocates finite pebble demand among embryos, updates core masses, then evaluates envelope demand against the same live gas profile.
- Ported the TypeScript local-annulus gas prescription into the Rust loop: Kelvin–Helmholtz demand with the 10 kyr lower bound and core-growth feedback, the 20:1 envelope ceiling, gap depletion, Machida 3D/2D capture limits, inward finite-volume gas flux, and proportional competition for gas in shared annuli.
- Gas and pebble sinks now operate within the same disk lifetime rather than applying a single gas-capture closure after the disk coupling loop. The old standalone gas closure remains only for scenarios with no residual disk lifetime.
- Added separate gas-coupling runtime, requested/captured gas totals, per-embryo envelope state, and a gas mass ledger that includes stellar accretion and photoevaporation boundary losses.
- Deliberately not claimed as full parity: shared-throughput gas budgeting, live orbital migration/resonance capture, radial gap-flow redistribution, circumplanetary recycling, and a TS/Rust numerical fixture matrix are still missing. The TypeScript production engine remains the reference backend.


## 2026-12-21 — first-order orbital resonance capture

- Extended `orbital_migration.rs` with TypeScript-compatible first-order resonance crossing detection for 2:1, 3:2, 4:3 and 5:4 commensurabilities, using the same 2% capture window and convergent-migration condition.
- Captured pairs are projected onto the target period ratio while preserving their combined orbital angular momentum; the active lock is reapplied during subsequent migration substeps.
- Locks are released when the angular-momentum-preserving projection would move either body outside the modeled disk. The result now reports capture events, active locks and accumulated projection residual.
- Added a numerical test for period-ratio projection and angular-momentum closure. This is still a secular lock prescription, not resonant-angle or phase-resolved N-body dynamics.
- Important remaining parity gaps: initial resonance locks/time offsets are not yet accepted as input; migration still uses a frozen disk snapshot in the main pipeline; live migration is not yet interleaved with pebble/gas accretion; user-defined migration traps and the TS/Rust numerical fixture matrix remain outstanding.
