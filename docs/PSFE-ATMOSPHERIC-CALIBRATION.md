# PSFE atmospheric calibration

## Scope

Atmospheres are calibrated as static generation-time planetary properties and exported in planet surface-environment data and satellite passports. The game does not run atmospheric or geological evolution during play.

## Column and boundary conditions

- Solid-surface bodies: surface pressure is derived hydrostatically from retained atmospheric mass, surface gravity and spherical area: \(P_s=M_{atm}g/(4\pi R^2)\).
- Bodies without a solid lower boundary (gas/ice giants and mini-Neptunes): the profile is anchored at a 1-bar reference level. Total envelope mass is not misrepresented as pressure on a solid surface.
- Residual columns below 1 Pa remain in the mass/pressure ledger but are treated as unresolved trace atmospheres and do not receive synthetic thermal layers.

## Composition and radiative closure

The calibration accepts the atmospheric constituent set used by PSFE (H2, He, H2O, CO2, N2, O2, CO, CH4, NH3, SO2, Ar, Ne, O3, H2S, organic hazes and mineral aerosols). The reduced-order column combines:

1. composition-weighted grey mass opacity;
2. pressure broadening;
3. spherical-particle cloud extinction using condensate fraction, effective particle radius and density;
4. dense-gas collision-induced absorption for CO2 and H2/He mixtures;
5. hydrostatic ideal-gas layers and dry-adiabatic adjustment.

For accessible solid surfaces, the calibrated greenhouse estimate is \(T_s=T_{eq}(1+0.75\tau)^{1/4}\). The vertical profile is resolved into 4–64 layers; the standard satellite passport uses 16.

## Calibration anchors

- Earth-like 1-bar N2-dominated column: approximately 280–300 K.
- Venus-like dense CO2 column: approximately 650–800 K.
- Gas giant: 1-bar reference profile, no fictitious solid-surface temperature.
- Trace atmosphere below 1 Pa: no resolved thermal layers.

## Validation

The atmospheric calibration unit tests cover Earth, Venus, gas-giant H/He, trace/airless cases, composition-dependent opacity and cloud extinction. Ten-cloud acceptance verifies that calibrated snapshots are present in planet surface environments and retained satellite passports.

## Fidelity limits

This is a calibrated grey, hydrostatic, dry-convective model—not wavelength-resolved line-by-line radiative transfer. Moist convection, photochemistry, circulation, seasonal climate, cloud microphysics and long-term atmospheric escape are not resolved. The model is intended for physically informed static procedural generation, not climate prediction.
