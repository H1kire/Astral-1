# PSFE — Stage 10D-4: physically bounded pressure traps

## Diagnosis

The prescribed pressure-bump amplitude is added to ln(P), not directly to P. Therefore the peak pressure ratio is exp(A). Earlier Solar-calibration values of A=4.0–4.5 represented pressure enhancements of roughly 55–90 times the background pressure. Such strong imposed structures artificially concentrated solids and distorted the pebble-accretion distribution.

## Calibration change

The Solar calibration now uses moderate log-pressure amplitudes:

| Radius | Amplitude A | Peak pressure ratio exp(A) |
|---:|---:|---:|
| 0.39 AU | 0.85 | 2.34 |
| 0.72 AU | 0.60 | 1.82 |
| 1.00 AU | 0.60 | 1.82 |
| 1.52 AU | 0.50 | 1.65 |
| 2.50 AU | 0.40 | 1.49 |
| 5.20 AU | 0.60 | 1.82 |
| 9.50 AU | 0.40 | 1.49 |
| 19.20 AU | 0.30 | 1.35 |
| 30.10 AU | 0.30 | 1.35 |

The radial centers and widths are retained. The amplitudes are bounded to represent moderate disk substructure capable of affecting drift without imposing order-of-magnitude pressure enhancements.

The preset model version is updated to psfe-10d.4. The formation engine still creates planets from the disk and does not inject Solar System reference bodies.

## Verification

- A preset regression test checks the number and maximum amplitude of prescribed traps.
- The full end-to-end PSFE run measures the impact on embryo masses, pebble capture, gas capture, orbital elements and the Solar System benchmark.
- The benchmark remains a tolerance score, not a percentage of scientific truth.

## Limitation

The pressure bumps are still prescribed initial structures. Their physical origin, formation, migration and time evolution are not yet simulated. This stage only removes an obviously excessive log-pressure amplitude from the calibration preset.
