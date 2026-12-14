# PSFE Stage 10D-14 — derive gas supply from the live radial mass flux

## Finding

The shared-throughput limiter reconstructed a viscous supply estimate as 0.8 × 3πνΣ at each embryo, then used the largest planetary estimate as a global stream. The disk solver already computes the finite-volume gas mass flux at every radial edge and uses that exact flux to transport cell mass and accrete gas onto the star. Reconstructing a second flow estimate could disagree with the actual disk evolution.

## Changes

- Exposed the signed gas mass flux at every radial cell edge in the disk evolution snapshot.
- Planetary gas supply is now limited by the measured inward flux through the embryo's current annulus.
- Shared-throughput uses the maximum measured inward flux among active planetary annuli as one common flow budget; it no longer invents a separate 3πνΣ stream.
- Added a peak-flow diagnostic to the gas-coupling archive.
- Expanded the calibration matrix to test shared-flow fractions 0.25, 0.5 and 1.0 at the 0.0200 solar-mass reference disk.
- Added regression coverage that independently advances a reference disk and checks the exact flow-limited budget against its radial flux.

## Physical interpretation

The finite-volume radial flux is the transport term used by the disk PDE, so its units and sign are consistent with the mass ledger. Positive values represent inward gas transport. The shared-throughput cap remains a reduced one-stream approximation: it uses the largest active-orbit inward flux as the system-wide budget, while local-annulus mode continues to draw from each cell's finite inventory.

## Calibration

The updated matrix reports the resulting planet count, benchmark score, captured gas mass, global budget and peak inward mass-flow rate. The measured results for this commit are recorded by the CI calibration run.
