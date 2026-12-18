# PSFE client-side Rust/WebAssembly architecture

## Product requirement

PSFE must execute on the player's device. GitHub Pages is a static asset host only;
it serves the game, the WebAssembly module and worker scripts. It does not execute
formation jobs, and Astral-1 must not depend on a developer's local Python process
or a remote compute server.

## Target stack

- **Rust**: primary numerical and physical orchestration core, compiled to
  `wasm32-unknown-unknown` for browser execution. Native Rust builds are also
  used for deterministic tests and profiling.
- **C++**: optional specialist kernels only after profiling proves a measurable
  benefit. Any production kernel must compile to WebAssembly and use a documented
  stable memory/ABI boundary. No native-only extension is allowed in the browser
  build.
- **TypeScript**: browser UI, simulation controls, data contracts and rendering.
- **WebGPU**: visualization and only those compute kernels that map naturally to
  GPU parallelism; it is not a blanket replacement for CPU numerical solvers.
- **Web Workers**: run WASM work away from the UI thread. Parallel workers are
  introduced only where data dependencies and transfer costs justify them.

## Python migration status

Python/NumPy/Numba/Cython is no longer the target production runtime. The existing
Python implementation is frozen as a temporary numerical reference for regression
comparisons while Rust ports are validated. It is not required by players and must
not be launched by GitHub Pages. Remove the Python bridge and reference package
only after equivalent Rust/WASM coverage and physical regression checks exist.

## First Rust slice: stellar-cluster initial conditions

The initial `psfe-core` crate currently samples:
- a deterministic, two-segment Kroupa-like initial mass function;
- Plummer-sphere stellar positions;
- approximate isotropic Gaussian velocities scaled to a selected virial ratio;
- a shared mean metallicity with configurable star-to-star scatter.

The velocity distribution is explicitly approximate, not an exact Plummer
distribution-function sample. This stage produces initial conditions only. It
does **not** yet evolve cluster N-body dynamics, model molecular-cloud collapse,
calculate external UV photoevaporation, or run a planetary system around each
member star.

## Cluster-to-systems roadmap

1. Generate a physically parameterized stellar cluster and preserve its shared
   birth-environment metadata.
2. Add cluster N-body evolution, binary handling and close-encounter detection.
3. Derive each member's protoplanetary disk from its stellar mass, metallicity,
   age and local birth environment.
4. Model external irradiation and disk truncation from nearby massive stars.
5. Run PSFE for member stars as independent disk-formation domains, with
   physically coupled boundary conditions from the cluster environment.
6. Use deterministic per-star seeds so a cluster can be resumed and individual
   systems regenerated without changing the rest of the population.

A batch of independent stars is not automatically a star cluster. Cluster
membership, shared environment and dynamical interactions must be represented
explicitly before calling the result a physical cluster.

## Performance policy

The former ~20-minute wall time is a profiling target, not something solved by
changing languages alone. Every stage must report elapsed time, step counts,
mesh size and conservation diagnostics. Optimizations must preserve convergence
and mass, angular-momentum and energy budgets. No fixed promise such as "one
minute per system" is made before benchmarks on representative client hardware.

## Build and test

Native tests:
```bash
cargo test --manifest-path rust/psfe-core/Cargo.toml
```

Browser-target compilation:
```bash
rustup target add wasm32-unknown-unknown
cargo check --manifest-path rust/psfe-core/Cargo.toml --target wasm32-unknown-unknown --features wasm
```

The first browser integration will expose the Rust/WASM module through a dedicated
Web Worker. The main thread will receive progress and final typed results without
blocking rendering.
