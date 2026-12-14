# PSFE — Stage 10C-4: hydrodynamically informed envelope accretion limits

## Purpose

Replace the single local viscous-supply-times-gap-depth multiplier with a three-limit gas-accretion prescription. This better separates local gas capture physics from the global mass flux that can cross a planet-opened gap.

## Per-interval accretion limits

For each embryo, the coupling kernel evaluates:

1. Kelvin–Helmholtz envelope demand over the current coupling interval.
2. The lower of the Machida et al. (2010) 3D and 2D gas-accretion branches, using the local gap-depleted gas surface density:
   - 3D: 0.83 Ω Σ_gap H² (R_H/H)^(9/2)
   - 2D: 0.14 Ω Σ_gap H²
3. A disk-flow ceiling of 0.8 × 3πνΣ, where ν = αH²Ω.

The accepted request is the minimum of these limits and is then removed from the live disk through the conservative Stage 10C-1 allocator. The Kanagawa-style factor Σ_gap/Σ = 1/(1 + 0.04K) remains a local gap-depth estimate. It is used inside the Machida capture branches, but it is not multiplied a second time into the global disk-flow ceiling.

The Solar calibration scenario raises the envelope/core numerical ceiling to 100. This is only a safety bound; it does not force a planet to reach that ratio. Actual growth remains limited by KH demand, the Machida rates, the finite live disk inventory and the disk-flow ceiling.

## Diagnostics

Per-body results now retain the final:
- gap surface-density reduction factor;
- Machida 3D and 2D accretion-rate limits;
- global viscous disk-flow limit;
- selected accretion rate.

The end-to-end calibration reports formed planet masses, radii, orbital distances, total captured gas and the Solar System benchmark.

## Conservation and determinism

Gas is still removed from the live 128-annulus disk. All planets submit requests simultaneously, and same-annulus requests continue to share the available gas proportionally. The existing disk/planet mass ledger remains authoritative.

## Approximation boundaries

- The Machida branches are analytic fits to local shearing-box hydrodynamic simulations, not a full 3D hydrodynamic calculation.
- The Kanagawa gap-depth relation estimates the local density at the gap bottom; the model does not resolve gap shape or gas streams in 2D/3D.
- The 80% disk-flux cap is a literature-motivated prescription, not a universal constant for every disk and multi-planet configuration.
- The model does not yet track a separate horseshoe-region gas reservoir or the detailed depletion/replenishment of that region.
- The KH demand remains a parameterized envelope-contraction closure.
- Multi-planet global flow competition, circumplanetary disks, radiative transfer and envelope recycling remain unresolved.

## References

- Ndugu, Bitsch & Morbidelli et al. (2021), *Probing the impact of varied migration and gas accretion rates for the formation of giant planets in the pebble accretion scenario*, MNRAS 501, 2017–2028. https://doi.org/10.1093/mnras/staa3629
- Kanagawa, Tanaka & Szuszkiewicz (2018), gap-depth prescription, as summarized in the cited gas-accretion literature.
- Machida et al. (2010), 3D/2D gas-accretion branches from local hydrodynamic simulations.

## Verification

Unit tests check that the selected accretion rate never exceeds either Machida branch or the global disk-flow limit. The full PSFE Solar calibration then measures the effect on the formed system without injecting reference planets.
