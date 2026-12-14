# PSFE — Stage 10D-5: shared global gas-flow budget

## Calibration diagnosis

The prior gas-coupling kernel limited each planet independently to a fraction of its local viscous flux. In a multi-planet disk, the inward viscous accretion stream passes through multiple orbital radii. Treating every local estimate as an independent supply can count the same transported gas more than once, allowing several planets to accrete near the full disk throughput simultaneously.

The Solar calibration exposed this: the 0.015-solar-mass disk produced about 298 Earth masses of captured envelope gas, with several outer bodies growing to 50–100 Earth masses of envelope.

## Change

Every coupling interval now computes all planetary gas demands together and constructs one shared flow budget:

- Each body's local demand remains limited by Kelvin–Helmholtz contraction, the lower Machida 3D/2D rate and its local viscous supply.
- The shared system budget is the maximum local viscous-flow allowance among the active planetary orbits, multiplied by the interval duration and configurable `globalFlowBudgetFraction` (default 1.0). The local allowance already includes the 0.8 viscous-flow fraction.
- If the sum of all planetary requests exceeds that budget, all requests are scaled by the same factor before the live-disk annulus allocator runs.
- The annulus allocator still enforces actual local gas inventory and proportional competition among bodies sharing an annulus.
- The shared-flow budget, total requested mass, rejected duplicate-flow demand and number of limited intervals are archived as diagnostics. The fraction is validated in `(0, 1]` and exposed through `FormationEngineOptions`.

This is a conservative first-order treatment of a shared inward accretion stream. It avoids independently assigning the same disk throughput to every planet, but it does not yet solve radial hydrodynamic flow through overlapping planetary gaps.

## Validation

Tests verify:
- Three planets at distinct radii compete for one shared flow budget.
- Total captured gas cannot exceed the cumulative shared budget.
- The live disk gas ledger remains closed.
- The full Solar calibration exercises the limiter and records rejected duplicate-flow demand.
- Deterministic end-to-end behavior remains covered by the existing test suite.

## Interpretation

The new Solar benchmark must be rerun after this change. No improvement is assumed in advance. The benchmark remains an engineering tolerance score rather than a percentage of scientific truth.

## Model boundary

This is not a 1D viscous gas-flow solver with planetary sink boundary conditions. The shared budget is a conservative throughput limiter layered over the existing finite-volume disk and local gas-accretion closures. A later refinement should couple planet gaps directly into the radial gas-flux equation.
