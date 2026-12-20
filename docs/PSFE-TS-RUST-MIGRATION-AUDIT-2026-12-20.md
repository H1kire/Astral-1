# PSFE TypeScript → Rust migration audit
Audit date: 2026-12-21
Branch: `тест`
Audited head before this batch: `19525f8105cb0f37b4da95f478e10ed65401c618`

## New ports in this batch

- `atmosphere-evolution.ts` → `planetary_atmosphere.rs`: ported the deterministic finite-reservoir atmospheric evolution prescription, species inventories, Kelvin–Helmholtz H/He capture, optional per-step gas supply cap, volatile outgassing, XUV energy-limited escape, optional one-shot impact stripping, pressure/scale-height/Jeans diagnostics, history and mass ledger. JSON WASM exports and a browser worker adapter are included.
- `planet-classification.ts` → `planet_classification.rs`: ported the existing nine broad classes, thresholds, composition handling, confidence, rationale and caveats. JSON WASM export and worker operation are included.

## Important scope boundary

These are standalone Rust/WASM stages. This batch does **not** yet port or replace the complete `planetary-postprocessing.ts` orchestration. The TypeScript postprocessor still coordinates gas allocation, interior structure, atmosphere, thermal evolution, material inventory, structure assembly and classification. Full end-to-end postprocessing wiring and TypeScript/Rust fixture parity remain outstanding. Existing TypeScript remains the reference and production orchestration.

## Verification requirements

CI must compile native Rust tests, wasm-bindgen exports and TypeScript. Rust tests cover atmospheric mass closure, finite gas/envelope limits, explicit zero-energy impact presence, invalid composition, classifier regimes and validation. Passing these tests is not by itself proof of full TS parity.
