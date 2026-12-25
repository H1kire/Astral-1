# PSFE Rust/WebAssembly architecture

## Canonical physics implementation

The Planetary System Formation Engine (PSFE) physics implementation is Rust-only.
All authoritative formation, stellar, disk, accretion, migration, collision,
planetary-evolution, circumplanetary and satellite calculations live in
`rust/psfe-core/`.

The TypeScript code under `src/formation/` is browser integration only:
- typed request/result DTOs for the WASM boundary;
- Web Worker entry points;
- JSON serialization and validation at the browser boundary;
- loading and invoking the generated `wasm-bindgen` package.

These files do not implement an alternate TypeScript formation solver. They
must remain TypeScript because they integrate Rust/WASM with the browser.
Do not reintroduce a second physics implementation in TypeScript.

## Runtime flow

```text
Astral-1 browser UI
       |
       v
typed TypeScript WASM adapter
       |
       v
dedicated Web Worker
       |
       v
generated wasm-bindgen package
       |
       v
rust/psfe-core
       |
       v
serialized Rust result / diagnostics
```

The generated package is built by CI with:

```sh
cd rust/psfe-core
wasm-pack build --target web --release \
  --out-dir ../../src/formation/wasm/pkg \
  --out-name psfe_core -- --features wasm
```

The generated `src/formation/wasm/pkg` directory is a build artifact; the
Rust source of truth remains `rust/psfe-core`.

## Main Rust capabilities

The crate includes deterministic stellar birth and population generation,
protoplanetary disk and hydrodynamics models, dust and planetesimal growth,
solid and gas accretion, migration, N-body dynamics, collisions and impact
lifecycle, stellar and planetary evolution, circumplanetary gas/dust/solid
evolution, satellite formation and dynamics, tidal evolution and final system
assembly.

The browser boundary exposes the integrated formation pipeline and specialist
JSON endpoints through `wasm-bindgen`. The full stellar-population generator
is also available for batch generation in a dedicated worker.

## Validation

The project uses two complementary validation layers:

1. Rust unit and integration tests validate physical invariants, conservation
   ledgers, deterministic seeds, model behavior and complete-system outcomes.
2. TypeScript tests validate browser-boundary normalization and worker-facing
   DTO behavior. They do not validate or reimplement formation physics.

The GitHub Actions workflows are:
- `.github/workflows/ci.yml`: TypeScript application build/tests, Rust unit
  tests and the WebAssembly target build.
- `.github/workflows/psfe-rust-acceptance.yml`: independent Rust end-to-end
  formation, stellar-birth, population and physical acceptance tests.

## Development rules

- Rust is the only source of PSFE physics.
- Keep TypeScript adapters thin and limited to browser integration.
- Do not add Python, a server runtime or a duplicate TypeScript solver.
- Keep Rust native and WASM behavior aligned through shared Rust code.
- A star with zero surviving planets or a planet with zero satellites is a
  valid completed physical outcome when the relevant evolution stages finish.
- Do not impose arbitrary star, planet or satellite count caps in place of
  physical model outcomes.
- Run the relevant Rust tests and browser build after changing the boundary.
