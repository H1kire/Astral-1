# PSFE — Stage 7C: planetary thermal evolution

Stage 7C advances the bulk thermal state of a formed solid planet over a bounded time interval. It is deterministic, SI-based and independent of the renderer and live N-body engine.

## Thermal model

The interior is represented as one effective thermal reservoir:

`dT/dt = -(T - T_eq)/tau + P_rad(t)/(M c_p)`

- `M c_p` is the bulk heat capacity.
- `T_eq` is the supplied equilibrium-temperature floor from the stellar irradiation state.
- `tau` is a calibrated thermal-relaxation timescale.
- `P_rad(t)` is an exponentially decaying effective radiogenic power with a supplied half-life.

The linear relaxation term is integrated exponentially. Radiogenic input is integrated using its exact mean over each step. The output includes thermal history, radiogenic energy added, energy radiated, stored thermal-energy change and an energy-ledger residual.

## Coupling

Use Stage 7A's `centralTemperatureK` as the initial bulk-temperature estimate, and Stage 7B's `equilibriumTemperatureK` as the irradiation forcing. This is a loose coupling by explicit values; neither module imports or mutates the other.

## Approximation boundaries

This is not a full interior heat-transport solver. It does not resolve separate core/mantle temperatures, convection, conductive boundary layers, isotope-by-isotope abundances, tidal heating, latent heat, impact heating, differentiation energy or pressure-dependent phase transitions. The relaxation time and effective radiogenic power are calibration inputs. The model should be interpreted as a controlled long-term thermal estimate, not a detailed geological forecast.

## Validation

Tests cover cooling, radiogenic heating, deterministic history, bounded integration and the energy ledger. Run `npm run check` for strict TypeScript checking, all Vitest suites and production build.
