# PSFE — Stage 7B: atmospheric acquisition and evolution

Stage 7B evolves a finite atmospheric inventory around the differentiated solid body from Stage 7A. It remains deterministic, SI-based, headless and separate from the renderer and live N-body engine.

## Physical processes represented

1. **Primary H/He capture.** A finite local disk-gas reservoir is consumed only during the supplied gas-disk lifetime. The capture fraction follows a Kelvin–Helmholtz timescale parameterization that scales with solid-core mass; an optional explicit timescale can calibrate opacity and envelope cooling. A configurable envelope-to-core ratio prevents unbounded growth.
2. **Secondary volatile supply.** A selected fraction of the supplied solid volatile reservoir is transferred to the atmosphere. The user/model supplies the water-vapour, CO₂ and N₂ split rather than the engine inventing a chemical composition.
3. **XUV escape.** Energy-limited escape uses a saturated stellar XUV luminosity followed by a power-law age decay. The removed atmospheric mass is capped by the current inventory.
4. **Impact stripping.** One supplied impact-energy event removes a bounded fraction based on the atmospheric gravitational binding-energy scale and a coupling efficiency.
5. **Atmospheric diagnostics.** The output includes equilibrium temperature, surface pressure, scale height, mean particle mass and species-specific Jeans parameters, plus a bounded evolution history.

## Conservation and determinism

The atmospheric mass ledger is:

`M_final = M_initial + M_captured + M_outgassed - M_escaped - M_impact-stripped`

The volatile reservoir is an explicit source term, while captured gas is limited by the finite disk reservoir and maximum envelope-to-core ratio. Identical inputs produce identical history and final output. Integration uses 32–4,096 steps (default 512).

## Approximation boundaries

This is not a radiation-hydrodynamic atmosphere solver. Kelvin–Helmholtz capture is parameterized, not derived from a resolved envelope opacity/structure model. Escape is energy-limited, with proportional mixed-atmosphere removal; recombination-limited, diffusion-limited, Jeans kinetic escape and hydrodynamic fractionation are not solved. Outgassing is an explicit bulk source, not a mantle-melting/tectonic chemistry model. Impact stripping is an energy-coupling estimate, not impact hydrodynamics. Equilibrium temperature assumes global redistribution and does not include greenhouse or cloud radiative transfer. Jeans parameters are diagnostics, not a claim that species escape is solved exactly.

Stage 7A supplies the differentiated solid radius, mass and volatile reservoir; Stage 7B supplies the atmospheric mass and composition state. The two modules are composable but do not depend on each other's implementation at runtime.

## Validation

Tests cover finite gas capture, volatile inventory, impact stripping, atmospheric mass conservation, deterministic history, escape response, pressure/scale-height diagnostics, Jeans parameters and strict input/integration bounds. Run `npm run check` for strict TypeScript checking, all Vitest suites and production build.
