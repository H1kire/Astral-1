# PSFE — Stage 10D-4: physically bounded pressure traps

## Diagnosis

The prescribed pressure-bump amplitude is added to ln(P), not directly to P. Therefore the peak pressure ratio is exp(A). Earlier Solar-calibration values of A=4.0–4.5 represented pressure enhancements of roughly 55–90 times the background pressure. Such strong imposed structures artificially concentrated solids and distorted the pebble-accretion distribution.

## Calibration change

The Solar calibration now uses moderate log-pressure amplitudes:

| Radius | Amplitude A | Peak pressure ratio exp(A) |
|---:|---:|---:|
| 0.39 AU | 1.50 | 4.48 |
| 0.72 AU | 1.50 | 4.48 |
| 1.00 AU | 1.20 | 3.32 |
| 1.52 AU | 1.20 | 3.32 |
| 2.50 AU | 0.90 | 2.46 |
| 5.20 AU | 0.60 | 1.82 |
| 9.50 AU | 1.00 | 2.72 |
| 19.20 AU | 0.80 | 2.23 |
| 30.10 AU | 0.70 | 2.01 |

The radial centers and widths are retained. The amplitudes are bounded to represent bounded disk substructure capable of affecting drift without imposing order-of-magnitude pressure enhancements.

The preset model version is updated to psfe-10d.4. The formation engine still creates planets from the disk and does not inject Solar System reference bodies.

## Verification

- A preset regression test checks the number and maximum amplitude of prescribed traps.
- The full end-to-end PSFE run measures the impact on embryo masses, pebble capture, gas capture, orbital elements and the Solar System benchmark.
- The benchmark remains a tolerance score, not a percentage of scientific truth.

## Limitation

The pressure bumps are still prescribed initial structures. Their physical origin, formation, migration and time evolution are not yet simulated. This stage only removes an obviously excessive log-pressure amplitude from the calibration preset.
