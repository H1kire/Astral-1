# PSFE — Stage 1: Protoplanetary disk physical foundation

This stage adds an isolated, deterministic, renderer-independent disk model. It does not modify the live Astral-1 N-body integrator or body catalogue.

## Inputs and units

All dimensional inputs and outputs use SI units. Inputs include stellar mass, luminosity and radius; total disk mass; inner, outer and characteristic radii; surface-density exponent; gas-to-dust ratio; logarithmic metallicity; alpha viscosity; stellar accretion rate; irradiation factor; mean molecular weight; and representative dust Stokes number.

## Implemented structure

- Tapered surface-density profile normalized independently for gas and dust.
- Vertically isothermal Gaussian approximation; gas scale height follows H = c_s / Ω.
- Dust settling uses H_d = H sqrt(α / (α + St)).
- Irradiation and viscous heating are combined in fourth-power temperature space.
- Midplane gas and dust densities, pressure, sound speed and angular frequency.
- Gas orbital speed includes radial pressure support and is generally slightly sub-Keplerian.
- Water snow line located by deterministic bisection; condensed solid composition changes across it.
- Toomre Q flags regions that may be gravitationally unstable.
- A logarithmic radial grid is exposed for later evolution modules.

## Equations and approximations

The radial surface-density shape is Σ(r) = Σ₀ (r / R_c)^(-p) exp[-(r / R_c)^(2-p)]. Normalization is obtained by numerically integrating 2π r Σ(r) over finite disk boundaries. Temperature contributions obey T⁴ = T_irr⁴ + T_visc⁴. Vertical density is Gaussian, ρ₀ = Σ / (sqrt(2π) H), and midplane pressure is P₀ = ρ₀ c_s².

The pressure-support term uses v_gas² = v_K² [1 + (d ln P / d ln r)(c_s / v_K)²]. Toomre's parameter is Q = c_s Ω / (π G Σ_g). Q < 1 is a warning condition, not an automatic fragmentation event in this stage.

This is a controlled 1D radial / vertically averaged foundation, not a full radiation-hydrodynamic disk simulation. Chemistry is currently a compact bulk mixture with a single water condensation front. Multiple volatile snow lines, grain-size distributions, radial transport, dust growth, disk self-gravity evolution and time dependence belong to later stages.

## Verification

npm run check performs strict TypeScript validation, Vitest and a production Vite build. Dedicated tests cover mass partitioning, metallicity, surface-density profile, thermal balance, vertical structure, pressure support, snow-line composition, Toomre Q and invalid input rejection.
