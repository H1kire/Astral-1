# PSFE Stage 10D-24 — practical Solar System calibration tolerance

## Decision

The Solar System benchmark is a calibration reference, not a requirement to reconstruct every present-day orbital element exactly. A physically coherent formation result may differ from the Solar System while remaining a useful analog.

## Changes

- The allowed relative deviation for planetary mass remains 10%.
- The allowed relative deviation for planetary semimajor axis is now 10% (previously 3%).
- Planetary mean-radius tolerance remains 10%.
- A metric at the edge of its declared tolerance earns 90/100 rather than zero; exact agreement earns 100.
- The benchmark passes when every required metric is within its declared tolerance and the eight-major-planet count is met.
- The benchmark identifier advances to `solar-system-major-planets-j2000-v2`.
- The PSFE model version advances to `psfe-10d.24`.

Eccentricity and inclination retain absolute tolerances because relative percentages become misleading for values close to zero. Stellar parameters retain their existing dedicated tolerances.

## Scientific guardrails

This is an acceptance-policy change only. It does not alter disk physics, accretion, migration, or orbital dynamics, and it must not be presented as a physical-model improvement. Mass and orbital errors remain visible in the report. Mass conservation, angular-momentum accounting, and dynamical stability remain independent validation requirements.

A system with extra formed bodies still does not pass the eight-major-planet Solar analog benchmark; those bodies must be physically classified and reported rather than silently discarded.

## Validation

Regression tests cover:
- a 5% planetary-mass deviation;
- a 9.5% semimajor-axis deviation;
- rejection of 10.5% deviations;
- exact-reference scoring and missing/extra-body reporting.

The next physical-development block should address the excessive surviving embryo population and post-disk dynamical clearing, without tuning the disk to hand-place Solar System orbits.
