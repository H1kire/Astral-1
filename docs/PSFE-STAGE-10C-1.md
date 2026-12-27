# PSFE — Stage 10C-1: conservative planetary gas sinks

## Purpose

This increment adds a conservative way for already-formed embryos to remove gas from the live, evolving protoplanetary disk. It is the foundation for replacing the previous one-time gas snapshot with time-resolved disk/planet coupling.

## Behaviour

- A caller submits gas-capture requests identified by body ID and orbital radius.
- Each request is mapped to one of the disk's 128 finite-volume annuli.
- Requests that land in the same annulus compete for that annulus' actual remaining gas.
- If total demand exceeds the local reservoir, accepted mass is scaled proportionally across the competing bodies.
- The removed gas is subtracted from the live gas surface density; it is not merely recorded in a separate bookkeeping structure.
- The cumulative planetary gas sink is included in the disk gas mass-conservation ledger and exposed in snapshots and summaries.
- Dust is not removed by this API; entrained solids and circumplanetary recycling require separate models.

## Scope boundary

This increment does not yet run the envelope solver inside every disk timestep. It supplies a tested, conservative sink operation that the next coupling increment can call between disk-evolution intervals. The existing single-snapshot post-processing path remains in place until that time-resolved driver is integrated and validated.

## Verification

Tests cover finite-reservoir capping, proportional competition inside a shared annulus, live-profile depletion, conservation-ledger accounting, duplicate IDs and out-of-disk requests.
