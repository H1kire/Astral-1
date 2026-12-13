# PSFE — Stage 9C: deterministic formation archive

Stage 9C packages the complete formation history and terminal system into a JSON-safe archive.

## Archive contents

- User/orchestrator-supplied deterministic seed.
- PSFE model version and archive schema version.
- Explicit endpoint age (normally 13 billion years for the current scenario).
- Finalized system, including the final stellar state, planets, encounter events, diagnostics and mass ledger.
- Complete stage snapshots supplied by the formation orchestrator, including their time histories and intermediate physical ledgers.

The archive does not discard intermediate data after finalization. Callers can persist the canonical JSON in IndexedDB or export it using their storage layer.

## Determinism and integrity

Object keys are serialized in sorted order while array order is preserved. Non-finite numbers, undefined values, unsupported object types and circular references are rejected. A 32-bit FNV-1a checksum detects accidental payload changes; it is not a cryptographic signature.

Identical archived inputs produce identical canonical JSON and checksum. The seed is recorded as provenance. Earlier stage functions remain deterministic for identical explicit inputs and stable body IDs; this archive does not retroactively make the seed an input to every existing stage solver. A future orchestration layer can thread the seed into all generated initial conditions.

## Approximation boundaries

This is a persistence/serialization contract, not a new physical solver. The archive stores the full supplied snapshots but does not invent missing history or automatically reconstruct stages whose outputs were not supplied.

## Verification

Tests cover full snapshot retention, seed/version/endpoint metadata, canonical serialization, deterministic checksums and rejection of invalid/circular data.
