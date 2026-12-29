//! Calibrated, game-scale stellar evolution tracks.
//!
//! This is a deterministic semi-analytic track model, not a replacement for
//! MESA/BPASS. It resolves the principal evolutionary branches and exposes
//! explicit uncertainty/caveat metadata rather than pretending to solve
//! stellar interiors with a full 1-D structure code.

use serde::{Deserialize, Serialize};

const G: f64 = 6.67430e-11;
const C: f64 = 299_792_458.0;
const SIGMA: f64 = 5.670374419e-8;
const M_SUN: f64 = 1.98847e30;
const R_SUN: f64 = 6.957e8;
const L_SUN: f64 = 3.828e26;
const YEAR: f64 = 365.25 * 86400.0;
const GYR: f64 = 1.0e9 * YEAR;
const I_NS: f64 = 1.0e38;
const R_NS: f64 = 12_000.0;

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum StellarTrackStage {
    PreMainSequence,
    MainSequence,
    Subgiant,
    RedGiantBranch,
    HorizontalBranch,
    RedClump,
    AsymptoticGiantBranch,
    BlueSupergiant,
    RedSupergiant,
    WolfRayet,
    CoreCollapse,
    WhiteDwarf,
    NeutronStar,
    Pulsar,
    Magnetar,
    CompactRemnantExcluded,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum StellarTrackRemnant {
    None,
    WhiteDwarf,
    NeutronStar,
    ExcludedCompactRemnant,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum StellarTrackEventKind {
    HeliumIgnition,
    ThermalPulse,
    WolfRayetOnset,
    CoreCollapseSupernova,
    WhiteDwarfFormation,
    NeutronStarFormation,
    PlanetaryEngulfment,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StellarTrackInput {
    pub id: String,
    pub initial_mass_kg: f64,
    pub age_seconds: f64,
    pub metallicity_solar: Option<f64>,
    /// Optional birth spin for the compact remnant. Null means unknown.
    pub neutron_star_birth_period_seconds: Option<f64>,
    /// Optional neutron-star surface dipole field in tesla. Null means unknown.
    pub neutron_star_surface_field_tesla: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StellarTrackEvent {
    pub kind: StellarTrackEventKind,
    pub age_seconds: f64,
    pub description: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StellarTrackSnapshot {
    pub id: String,
    pub initial_mass_kg: f64,
    pub current_mass_kg: f64,
    /// Маса планет, поглинутих зорею після розрахунку зоряного треку.
    #[serde(default)]
    pub engulfed_planet_mass_kg: f64,
    pub age_seconds: f64,
    pub metallicity_solar: f64,
    pub stage: StellarTrackStage,
    pub stage_progress: f64,
    pub remnant: StellarTrackRemnant,
    pub radius_m: Option<f64>,
    /// Максимальний радіус фотосфери від початку еволюції до поточного віку.
    #[serde(default)]
    pub maximum_radius_m: f64,
    /// Вік зорі, у якому було досягнуто максимального радіуса.
    #[serde(default)]
    pub maximum_radius_age_seconds: f64,
    /// Маса зорі в епоху досягнення максимального радіуса.
    #[serde(default)]
    pub stellar_mass_at_maximum_radius_kg: f64,
    /// Радіус зорі в епоху найбільшого впливу розширення орбіти на поглинання.
    #[serde(default)]
    pub maximum_engulfment_radius_m: f64,
    /// Вік зорі в епоху найбільшого ефективного радіуса поглинання.
    #[serde(default)]
    pub maximum_engulfment_age_seconds: f64,
    /// Маса зорі в епоху найбільшого ефективного радіуса поглинання.
    #[serde(default)]
    pub stellar_mass_at_maximum_engulfment_radius_kg: f64,
    pub luminosity_w: f64,
    pub effective_temperature_k: Option<f64>,
    pub surface_gravity_m_per_s2: Option<f64>,
    pub pre_main_sequence_lifetime_seconds: f64,
    pub zero_age_main_sequence_age_seconds: f64,
    pub main_sequence_lifetime_seconds: f64,
    pub estimated_lifetime_seconds: f64,
    pub mass_lost_kg: f64,
    pub pre_collapse_mass_kg: Option<f64>,
    pub wind_mass_loss_rate_kg_per_second: f64,
    pub wind_regime: String,
    pub core_collapse_energy_j: Option<f64>,
    pub neutron_star_birth_period_seconds: Option<f64>,
    pub neutron_star_current_period_seconds: Option<f64>,
    pub neutron_star_surface_field_tesla: Option<f64>,
    pub spin_down_luminosity_w: Option<f64>,
    /// Ізотропний натальний kick нейтронної зорі у м/с, детермінований ID.
    #[serde(default)]
    pub natal_kick_velocity_m_s: Option<[f64; 3]>,
    pub events: Vec<StellarTrackEvent>,
    pub caveats: Vec<String>,
}

#[derive(Clone, Copy)]
struct Phase {
    stage: StellarTrackStage,
    start: f64,
    end: f64,
    radius_factor: f64,
    luminosity_factor: f64,
    mass_loss_fraction: f64,
}

fn positive(v: f64, name: &str) -> Result<(), String> {
    if !v.is_finite() || v <= 0.0 { return Err(format!("{name} must be finite and positive.")); }
    Ok(())
}
fn clamp(v: f64, lo: f64, hi: f64) -> f64 { v.max(lo).min(hi) }
fn teff(l: f64, r: f64) -> f64 { (l / (4.0 * std::f64::consts::PI * r * r * SIGMA)).powf(0.25) }
/// Аналітичні ZAMS L/R-фіти Tout et al. (1996), повертають сонячні одиниці.
fn tout_zams_luminosity_radius(mass_solar: f64, metallicity_solar: f64) -> (f64, f64) {
    let zeta = metallicity_solar.max(1.0e-6).log10();
    let polynomial = |c: [f64; 5]| {
        c[0] + c[1] * zeta + c[2] * zeta.powi(2)
            + c[3] * zeta.powi(3) + c[4] * zeta.powi(4)
    };
    let m = mass_solar.max(1.0e-6);
    let a1 = polynomial([0.39704170, -0.32913574, 0.34776688, 0.37470851, 0.09011915]);
    let a2 = polynomial([8.52762600, -24.41225973, 56.43597107, 37.06152575, 5.45624060]);
    let a3 = polynomial([0.00025546, -0.00123461, -0.00023246, 0.00045519, 0.00016176]);
    let a4 = polynomial([5.43288900, -8.62157806, 13.44202049, 14.51584135, 3.39793084]);
    let a5 = polynomial([5.56357900, -10.32345224, 19.44322980, 18.97361347, 4.16903097]);
    let a6 = polynomial([0.78866060, -2.90870942, 6.54713531, 4.05606657, 0.53287322]);
    let a7 = polynomial([0.00586685, -0.01704237, 0.03872348, 0.02570041, 0.00383376]);
    let luminosity = (a1 * m.powf(5.5) + a2 * m.powi(11))
        / (a3 + m.powi(3) + a4 * m.powi(5) + a5 * m.powi(7)
            + a6 * m.powi(8) + a7 * m.powf(9.5));

    let a8 = polynomial([1.71535900, 0.62246212, -0.92557761, -1.16996966, -0.30631491]);
    let a9 = polynomial([6.59778800, -0.42450044, -12.13339427, -10.73509484, -2.51487077]);
    let a10 = polynomial([10.08855000, -7.11727086, -31.67119479, -24.24848322, -5.33608972]);
    let a11 = polynomial([1.01249500, 0.32699690, -0.00923418, -0.03876858, -0.00412750]);
    let a12 = polynomial([0.07490166, 0.02410413, 0.07233664, 0.03040467, 0.00197741]);
    let a13 = 0.01077422;
    let a14 = polynomial([3.08223400, 0.94472050, -2.15200882, -2.49219496, -0.63848738]);
    let a15 = polynomial([17.84778000, -7.45345690, -48.96066856, -40.05386135, -9.09331816]);
    let a16 = polynomial([0.00022582, -0.00186899, 0.00388783, 0.00142402, -0.00007671]);
    let radius = (a8 * m.powf(2.5) + a9 * m.powf(6.5) + a10 * m.powi(11)
        + a11 * m.powi(19) + a12 * m.powf(19.5))
        / (a13 + a14 * m.powi(2) + a15 * m.powf(8.5)
            + m.powf(18.5) + a16 * m.powf(19.5));
    (luminosity.max(1.0e-12), radius.max(1.0e-12))
}

fn ms_luminosity(m: f64, z: f64) -> f64 {
    let (zams_luminosity, _) = tout_zams_luminosity_radius(m, z);
    let zc = z.powf(-0.08);
    let tms_estimate = if m < 0.43 { 0.23 * m.powf(2.3) * zc }
        else if m < 2.0 { m.powf(4.0) * zc }
        else if m < 20.0 { 1.5 * m.powf(3.5) * zc }
        else { zams_luminosity * 1.15 };
    tms_estimate.max(zams_luminosity)
}
fn ms_radius(m: f64, z: f64) -> f64 {
    let (_, zams_radius) = tout_zams_luminosity_radius(m, z);
    let tms_estimate = if m < 1.0 { m.powf(0.8) }
        else if m < 10.0 { m.powf(0.57) }
        else { 1.33 * m.powf(0.55) };
    tms_estimate.max(zams_radius)
}

/// Розрахунок лінійно-драйвованого вітру OB-зір за Vink et al. (2001).
fn main_sequence_wind_rate_msun_per_year(
    mass_solar: f64,
    luminosity_solar: f64,
    radius_solar: f64,
    effective_temperature_k: f64,
    metallicity_solar: f64,
) -> f64 {
    let m = mass_solar.max(1.0e-6);
    let l = luminosity_solar.max(1.0e-12);
    let r = radius_solar.max(1.0e-12);
    let z = metallicity_solar.max(1.0e-6);
    if effective_temperature_k < 12_500.0 {
        // Слабкий Reimers-подібний фон для холодних/низькомасивних зір.
        return 4.0e-14 * l * r / m * z.powf(0.85);
    }
    let cool_log_rate = -6.688
        + 2.210 * (l / 1.0e5).log10()
        - 1.339 * (m / 30.0).log10()
        - 1.601 * (1.3_f64 / 2.0_f64).log10()
        + 1.07 * (effective_temperature_k / 20_000.0).log10()
        + 0.85 * z.log10();
    let hot_log_rate = -6.697
        + 2.194 * (l / 1.0e5).log10()
        - 1.313 * (m / 30.0).log10()
        - 1.226 * (2.6_f64 / 2.0_f64).log10()
        + 0.933 * (effective_temperature_k / 40_000.0).log10()
        - 10.92 * (effective_temperature_k / 40_000.0).log10().powi(2)
        + 0.85 * z.log10();
    let log_rate = if effective_temperature_k < 25_000.0 {
        cool_log_rate
    } else if effective_temperature_k < 27_500.0 {
        let blend = (effective_temperature_k - 25_000.0) / 2_500.0;
        cool_log_rate * (1.0 - blend) + hot_log_rate * blend
    } else {
        hot_log_rate
    };
    10.0_f64.powf(log_rate)
}

fn main_sequence_wind_mass_fraction(
    mass_solar: f64,
    t_ms_seconds: f64,
    l_zams_solar: f64,
    l_tms_solar: f64,
    r_zams_solar: f64,
    r_tms_solar: f64,
    metallicity_solar: f64,
) -> f64 {
    let luminosity = 0.5 * (l_zams_solar + l_tms_solar);
    let radius = 0.5 * (r_zams_solar + r_tms_solar);
    let temperature = 5772.0 * (luminosity / radius.powi(2)).powf(0.25);
    let rate = main_sequence_wind_rate_msun_per_year(
        mass_solar, luminosity, radius, temperature, metallicity_solar,
    );
    let integrated_fraction = rate * (t_ms_seconds / YEAR) / mass_solar.max(1.0e-6);
    (1.0 - (-integrated_fraction).exp()).clamp(0.0, 0.95)
}

fn wd_mass(m: f64) -> f64 { clamp(0.109 * m + 0.394, 0.48, 1.35) }
/// Час головної послідовності за калібруванням Hurley, Pols & Tout (2000), сек.
fn hpt_main_sequence_timescales_seconds(mass_solar: f64, metallicity_solar: f64) -> (f64, f64) {
    let zeta = metallicity_solar.max(1.0e-6).log10();
    let polynomial = |coefficients: [f64; 4]| {
        coefficients[0] + coefficients[1] * zeta
            + coefficients[2] * zeta.powi(2) + coefficients[3] * zeta.powi(3)
    };
    let a1 = polynomial([1593.890, 2053.038, 1231.226, 232.7785]);
    let a2 = polynomial([2706.708, 1483.131, 577.2723, 74.11230]);
    let a3 = polynomial([146.6143, -104.8442, -67.95374, -13.91127]);
    let a4 = polynomial([0.04141960, 0.04564888, 0.02958542, 0.005571483]);
    let a5 = 0.3426349;
    let a6 = polynomial([19.49814, 1.758178, -6.008212, -4.470533]);
    let a7 = 4.903830;
    let a8 = polynomial([0.05212154, 0.03166411, -0.002750074, -0.002271549]);
    let a9 = polynomial([1.312179, -0.3294936, 0.09231860, 0.02610989]);
    let a10 = 0.8073972;
    let m = mass_solar.max(1.0e-6);
    let t_bgb_myr = (a1 + a2 * m.powi(4) + a3 * m.powf(5.5) + m.powi(7))
        / (a4 * m.powi(2) + a5 * m.powi(7));
    let t_bgb = (t_bgb_myr * 1.0e6 * YEAR).max(1.0);
    let mu = (1.0 - 0.01 * (a6 / m.powf(a7)).max(a8 + a9 / m.powf(a10))).max(0.5);
    let x = (0.95 - 0.03 * (zeta + 0.30103)).min(0.99).max(0.95);
    let t_ms = (t_bgb * mu.max(x)).max(1.0);
    (t_ms, t_bgb)
}

fn hpt_main_sequence_lifetime_seconds(mass_solar: f64, metallicity_solar: f64) -> f64 {
    hpt_main_sequence_timescales_seconds(mass_solar, metallicity_solar).0
}

/// Approximate pre-main-sequence contraction time (Hayashi/Henyey tracks).
/// This reduced-order scaling is bounded because very-low-mass tracks become
/// fully convective and do not follow one universal power law.
fn pre_main_sequence_lifetime_seconds(mass_solar: f64) -> f64 {
    (30.0e6 * YEAR * mass_solar.max(0.08).powf(-2.5))
        .clamp(0.1e6 * YEAR, 1.5e9 * YEAR)
}

fn stable_seed_hash(value: &str) -> u64 {
    // FNV-1a забезпечує однакові параметри залишку для однакового ID зорі.
    value.as_bytes().iter().fold(0xcbf29ce484222325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x100000001b3)
    })
}

fn splitmix64(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9e3779b97f4a7c15);
    let mut z = value;
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58476d1ce4e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d049bb133111eb);
    z ^ (z >> 31)
}

fn uniform_open(value: u64) -> f64 {
    ((value >> 11) as f64 + 0.5) / ((1_u64 << 53) as f64)
}

fn deterministic_normal_pair(seed: u64) -> (f64, f64) {
    let u1 = uniform_open(splitmix64(seed));
    let u2 = uniform_open(splitmix64(seed ^ 0xd1b54a32d192ed03));
    let radius = (-2.0 * u1.ln()).sqrt();
    let angle = 2.0 * std::f64::consts::PI * u2;
    (radius * angle.cos(), radius * angle.sin())
}

/// Редукований ізотропний розподіл швидкості натального kick (Maxwellian, sigma=265 км/с).
fn neutron_star_natal_kick(id: &str) -> [f64; 3] {
    let seed = stable_seed_hash(id);
    let (x, y) = deterministic_normal_pair(seed);
    let (z, _) = deterministic_normal_pair(seed ^ 0xa0761d6478bd642f);
    [x * 265_000.0, y * 265_000.0, z * 265_000.0]
}

fn neutron_star_birth_properties(id: &str, progenitor_mass_solar: f64, metallicity_solar: f64) -> (f64, f64) {
    // Редукована популяційна модель; хеш ID забезпечує відтворюваність без глобального RNG.
    let hash = stable_seed_hash(id);
    let unit_a = (hash as f64) / (u64::MAX as f64);
    let mixed = hash.rotate_left(29) ^ progenitor_mass_solar.to_bits() ^ metallicity_solar.to_bits();
    let unit_b = (mixed as f64) / (u64::MAX as f64);
    let birth_period_seconds = 0.010 + 0.090 * unit_a;
    let log10_field_tesla = 7.5 + 2.5 * unit_b;
    (birth_period_seconds, 10.0_f64.powf(log10_field_tesla))
}
/// Критична початкова маса для дегенеративного спалаху гелію (Hurley, Pols & Tout 2000).
fn helium_flash_mass_solar(metallicity_solar: f64) -> f64 {
    let zeta = metallicity_solar.max(1.0e-6).log10();
    1.995 + 0.25 * zeta + 0.087 * zeta * zeta
}

/// Межа маси, вище якої гелій запалюється ще на Hertzsprung gap (HPT2000).
fn first_giant_branch_limit_solar(metallicity_solar: f64) -> f64 {
    let z = metallicity_solar.max(1.0e-6);
    13.048 * z.powf(0.06) / (1.0 + 0.0012 * (1.0 / z).powf(1.27))
}

fn wd_radius(m_solar: f64) -> f64 {
    let x = clamp(m_solar / 1.44, 1.0e-6, 0.999_999);
    0.0112 * R_SUN * ((1.0 / x).powf(2.0 / 3.0) - x.powf(2.0 / 3.0)).sqrt()
}

fn reimers_wind_rate_msun_per_year(mass_solar: f64, luminosity_solar: f64, radius_solar: f64, eta: f64) -> f64 {
    4.0e-13 * eta * luminosity_solar.max(0.0) * radius_solar.max(0.0)
        / mass_solar.max(0.01)
}

/// Phase-specific post-MS wind prescriptions. RGB/He-burning use Reimers;
/// AGB uses Blöcker; cool massive supergiants use Nieuwenhuijzen-de Jager;
/// hot BSG and WR phases use Vink and Nugis-Lamers respectively.
fn post_ms_wind_rate_msun_per_year(
    stage: StellarTrackStage,
    mass_solar: f64,
    luminosity_solar: f64,
    radius_solar: f64,
    effective_temperature_k: f64,
    metallicity_solar: f64,
) -> f64 {
    let mass = mass_solar.max(0.01);
    let luminosity = luminosity_solar.max(1.0e-8);
    let radius = radius_solar.max(1.0e-8);
    match stage {
        // Subgiants have a long but comparatively weak wind phase; keep this
        // background well below the calibrated RGB Reimers efficiency.
        StellarTrackStage::Subgiant => reimers_wind_rate_msun_per_year(mass, luminosity, radius, 0.005),
        StellarTrackStage::RedGiantBranch
        | StellarTrackStage::HorizontalBranch
        | StellarTrackStage::RedClump => reimers_wind_rate_msun_per_year(mass, luminosity, radius, 0.1),
        StellarTrackStage::AsymptoticGiantBranch => {
            // Blöcker (1995), with eta_B=0.2 and the Reimers base rate divided by eta_R.
            let reimers_base = reimers_wind_rate_msun_per_year(mass, luminosity, radius, 1.0);
            4.83e-9 * 0.2 * luminosity.powf(2.7) / mass.powf(2.1) * reimers_base
        }
        StellarTrackStage::BlueSupergiant => main_sequence_wind_rate_msun_per_year(
            mass, luminosity, radius, effective_temperature_k, metallicity_solar,
        ),
        StellarTrackStage::RedSupergiant => {
            // Nieuwenhuijzen & de Jager (1990), M_sun/year.
            9.63e-15 * luminosity.powf(1.42) * radius.powf(0.81) * mass.powf(0.16)
        }
        StellarTrackStage::WolfRayet => {
            // Nugis & Lamers (2000); helium-rich WR surface with Y≈0.98.
            2.8e-5 * (luminosity / 1.0e5).powf(1.29)
                * 0.98_f64.powf(1.7) * (0.0142 * metallicity_solar).sqrt()
        }
        StellarTrackStage::CoreCollapse => 0.0,
        _ => 0.0,
    }
}

/// Integrates the phase wind budget along the reduced-order L/R track. The
/// integrated physical budget is then represented by a smooth cumulative phase
/// profile so arbitrary-age snapshots remain deterministic and inexpensive.
fn integrate_post_ms_phase_wind_loss_solar(
    phase: &Phase,
    start_mass_solar: f64,
    luminosity_tms_solar: f64,
    radius_tms_solar: f64,
    metallicity_solar: f64,
) -> f64 {
    if start_mass_solar <= 0.01 || phase.end <= phase.start {
        return 0.0;
    }
    const STEPS: usize = 128;
    let dt_years = (phase.end - phase.start) / YEAR / STEPS as f64;
    let mut mass = start_mass_solar;
    for step in 0..STEPS {
        let x = (step as f64 + 0.5) / STEPS as f64;
        let smooth = x * x * (3.0 - 2.0 * x);
        let luminosity = luminosity_tms_solar
            * (1.0 + (phase.luminosity_factor - 1.0) * smooth);
        let radius = radius_tms_solar
            * (1.0 + (phase.radius_factor - 1.0) * smooth);
        let temperature = 5772.0 * (luminosity / radius.powi(2)).powf(0.25);
        let rate = post_ms_wind_rate_msun_per_year(
            phase.stage, mass, luminosity, radius, temperature, metallicity_solar,
        ).max(0.0);
        if !rate.is_finite() { return 0.0; }
        mass = (mass - rate * dt_years).max(0.01);
    }
    (start_mass_solar - mass).clamp(0.0, start_mass_solar * 0.95)
}

pub fn evolve_stellar_track(input: &StellarTrackInput) -> Result<StellarTrackSnapshot, String> {
    if input.id.trim().is_empty() { return Err("id must not be empty.".into()); }
    positive(input.initial_mass_kg, "initialMassKg")?;
    if !input.age_seconds.is_finite() || input.age_seconds < 0.0 { return Err("ageSeconds must be finite and non-negative.".into()); }
    let z = input.metallicity_solar.unwrap_or(1.0);
    positive(z, "metallicitySolar")?;
    if !(0.05..=3.0).contains(&z) { return Err("metallicitySolar must be between 0.05 and 3.".into()); }
    if let Some(p) = input.neutron_star_birth_period_seconds { positive(p, "neutronStarBirthPeriodSeconds")?; }
    if let Some(b) = input.neutron_star_surface_field_tesla { positive(b, "neutronStarSurfaceFieldTesla")?; }

    let m0 = input.initial_mass_kg / M_SUN;
    if !(0.08..=150.0).contains(&m0) { return Err("initialMassKg must correspond to a 0.08–150 solar-mass star.".into()); }
    let (tms, t_bgb) = hpt_main_sequence_timescales_seconds(m0, z);
    let t_pms = pre_main_sequence_lifetime_seconds(m0);
    let t_zams = t_pms;
    let t_end_ms = t_zams + tms;
    let (lzams_solar, rzams_solar) = tout_zams_luminosity_radius(m0, z);
    let lzams = lzams_solar * L_SUN;
    let rzams = rzams_solar * R_SUN;
    let lms_solar = ms_luminosity(m0, z);
    let rms_solar = ms_radius(m0, z);
    let lms = lms_solar * L_SUN;
    let rms = rms_solar * R_SUN;
    let ms_wind_fraction = main_sequence_wind_mass_fraction(
        m0, tms, lzams_solar, lms_solar, rzams_solar, rms_solar, z,
    );
    let mut events = Vec::new();
    let mut phases: Vec<Phase> = Vec::new();
    // Post-main-sequence phases begin only after the pre-MS contraction and MS lifetime.
    let mut t = t_end_ms;

    let helium_flash_limit = helium_flash_mass_solar(z);
    let first_giant_branch_limit = first_giant_branch_limit_solar(z);
    if m0 < 7.0 {
        let sub = (t_bgb - tms).max(0.0);
        let rgb = 0.080 * tms;
        let helium = 0.010 * tms;
        let agb = 0.001 * tms;
        phases.push(Phase { stage: StellarTrackStage::Subgiant, start: t, end: t + sub, radius_factor: 3.0, luminosity_factor: 4.0, mass_loss_fraction: 0.0 }); t += sub;
        phases.push(Phase { stage: StellarTrackStage::RedGiantBranch, start: t, end: t + rgb, radius_factor: 100.0, luminosity_factor: 220.0, mass_loss_fraction: 0.08 }); t += rgb;
        events.push(StellarTrackEvent { kind: StellarTrackEventKind::HeliumIgnition, age_seconds: t, description: "Helium ignition; degeneracy of the helium core is selected by the metallicity-dependent HPT critical mass.".into() });
        let helium_stage = if m0 < helium_flash_limit { StellarTrackStage::RedClump } else { StellarTrackStage::HorizontalBranch };
        phases.push(Phase { stage: helium_stage, start: t, end: t + helium, radius_factor: 12.0, luminosity_factor: 55.0, mass_loss_fraction: 0.01 }); t += helium;
        phases.push(Phase { stage: StellarTrackStage::AsymptoticGiantBranch, start: t, end: t + agb, radius_factor: 180.0, luminosity_factor: 1200.0, mass_loss_fraction: 0.35 }); t += agb;
        events.push(StellarTrackEvent { kind: StellarTrackEventKind::ThermalPulse, age_seconds: t - 0.5 * agb, description: "Thermally pulsing AGB envelope phase with strong, composition-dependent stellar winds.".into() });
        events.push(StellarTrackEvent { kind: StellarTrackEventKind::WhiteDwarfFormation, age_seconds: t, description: "Envelope ejection leaves a cooling carbon-oxygen or oxygen-neon white dwarf (composition depends on progenitor mass).".into() });
    } else if m0 < first_giant_branch_limit {
        // Проміжні маси проходять гілку гігантів до негайного/не-дегенеративного запалювання He.
        let sub = (t_bgb - tms).max(0.0);
        let rgb = 0.012 * tms;
        let helium = 0.006 * tms;
        let red = 0.010 * tms;
        phases.push(Phase { stage: StellarTrackStage::Subgiant, start: t, end: t + sub, radius_factor: 4.0, luminosity_factor: 5.0, mass_loss_fraction: 0.005 }); t += sub;
        phases.push(Phase { stage: StellarTrackStage::RedGiantBranch, start: t, end: t + rgb, radius_factor: 65.0, luminosity_factor: 90.0, mass_loss_fraction: 0.05 }); t += rgb;
        events.push(StellarTrackEvent { kind: StellarTrackEventKind::HeliumIgnition, age_seconds: t, description: "Non-degenerate core-helium ignition near the top of the first giant branch.".into() });
        phases.push(Phase { stage: StellarTrackStage::HorizontalBranch, start: t, end: t + helium, radius_factor: 10.0, luminosity_factor: 45.0, mass_loss_fraction: 0.015 }); t += helium;
        phases.push(Phase { stage: StellarTrackStage::RedSupergiant, start: t, end: t + red, radius_factor: 100.0, luminosity_factor: 4.0, mass_loss_fraction: 0.12 }); t += red;
        phases.push(Phase { stage: StellarTrackStage::CoreCollapse, start: t, end: t + 100.0 * 86400.0, radius_factor: 0.01, luminosity_factor: 1.0e7, mass_loss_fraction: 0.0 });
        events.push(StellarTrackEvent { kind: StellarTrackEventKind::CoreCollapseSupernova, age_seconds: t, description: "Core-collapse endpoint after intermediate-mass giant and core-helium-burning phases.".into() });
        if m0 < 25.0 {
            events.push(StellarTrackEvent { kind: StellarTrackEventKind::NeutronStarFormation, age_seconds: t + 0.001 * tms, description: "Neutron-star remnant with deterministic birth spin, magnetic field and natal-kick population properties.".into() });
        }
    } else {
        // Для мас вище M_FGB гелій запалюється ще на Hertzsprung gap; далі — надгігант і WR.
        let blue = (t_bgb - tms).max(0.0);
        let red = 0.018 * tms;
        let wr = (0.012 * tms * z.powf(-0.2)).max(0.004 * tms);
        phases.push(Phase { stage: StellarTrackStage::BlueSupergiant, start: t, end: t + blue, radius_factor: 4.5, luminosity_factor: 2.5, mass_loss_fraction: 0.04 }); t += blue;
        phases.push(Phase { stage: StellarTrackStage::RedSupergiant, start: t, end: t + red, radius_factor: 120.0, luminosity_factor: 4.0, mass_loss_fraction: 0.18 }); t += red;
        events.push(StellarTrackEvent { kind: StellarTrackEventKind::WolfRayetOnset, age_seconds: t, description: "Strong winds and/or envelope stripping expose hot helium-rich layers; Wolf-Rayet-like state.".into() });
        phases.push(Phase { stage: StellarTrackStage::WolfRayet, start: t, end: t + wr, radius_factor: 1.5, luminosity_factor: 5.0, mass_loss_fraction: 0.22 }); t += wr;
        phases.push(Phase { stage: StellarTrackStage::CoreCollapse, start: t, end: t + 100.0 * 86400.0, radius_factor: 0.01, luminosity_factor: 1.0e7, mass_loss_fraction: 0.0 });
        events.push(StellarTrackEvent { kind: StellarTrackEventKind::CoreCollapseSupernova, age_seconds: t, description: "Core-collapse supernova / collapse endpoint. Explosion energy is an order-of-magnitude canonical value, not a resolved explosion calculation.".into() });
        if m0 < 25.0 {
            events.push(StellarTrackEvent { kind: StellarTrackEventKind::NeutronStarFormation, age_seconds: t + 0.001 * tms, description: "Neutron-star remnant with deterministic birth spin, magnetic field and natal-kick population properties.".into() });
        }
    }
    // Replace fixed post-MS mass-loss fractions with integrated, phase-specific
    // wind budgets. The phase durations and L/R shapes remain game-scale fits.
    let post_ms_base_mass_solar = m0 * (1.0 - ms_wind_fraction);
    // Winds remove the envelope, not the degenerate core. Reserve a small
    // residual envelope for the final WD ejection / core-collapse event.
    let remnant_mass_solar = if m0 < 7.0 {
        wd_mass(m0).min(post_ms_base_mass_solar)
    } else if m0 < 25.0 {
        clamp(1.25 + 0.035 * (m0 - 8.0), 1.25, 2.2)
    } else {
        0.0
    };
    let envelope_ejection_reserve_solar = if m0 < 7.0 { 0.01 }
        else if m0 < 25.0 { 0.05 } else { 0.0 };
    let maximum_post_ms_wind_loss_solar = if remnant_mass_solar > 0.0 {
        (post_ms_base_mass_solar - remnant_mass_solar - envelope_ejection_reserve_solar)
            .max(0.0)
    } else {
        post_ms_base_mass_solar * 0.95
    };
    let mut remaining_post_ms_mass_solar = post_ms_base_mass_solar;
    let mut cumulative_post_ms_loss_fraction = 0.0_f64;
    for phase in &mut phases {
        let integrated_loss = integrate_post_ms_phase_wind_loss_solar(
            phase, remaining_post_ms_mass_solar, lms_solar, rms_solar, z,
        );
        let remaining_budget = (maximum_post_ms_wind_loss_solar
            - cumulative_post_ms_loss_fraction * post_ms_base_mass_solar).max(0.0);
        let applied_loss = integrated_loss.min(remaining_budget);
        phase.mass_loss_fraction = if post_ms_base_mass_solar > 0.0 {
            applied_loss / post_ms_base_mass_solar
        } else { 0.0 };
        cumulative_post_ms_loss_fraction += phase.mass_loss_fraction;
        remaining_post_ms_mass_solar = (remaining_post_ms_mass_solar - applied_loss).max(0.01);
    }
    let end_life = phases.last().map(|p| p.end).unwrap_or(tms);
    let current_phase = phases.iter().find(|p| input.age_seconds >= p.start && input.age_seconds < p.end);
    let mut progress = current_phase.map(|p| clamp((input.age_seconds - p.start) / (p.end - p.start), 0.0, 1.0)).unwrap_or(0.0);
    let mut maximum_radius_m = rms;
    let mut maximum_radius_age_seconds = 0.0;
    let mut stellar_mass_at_maximum_radius_kg = m0 * M_SUN;
    let mut maximum_engulfment_reach_kg_m = rms * m0 * M_SUN;
    let mut maximum_engulfment_radius_m = rms;
    let mut maximum_engulfment_age_seconds = 0.0;
    let mut stellar_mass_at_maximum_engulfment_radius_kg = m0 * M_SUN;
    let mut completed_mass_loss_fraction = 0.0_f64;
    for phase in &phases {
        if input.age_seconds < phase.start { break; }
        let sampled_end = input.age_seconds.min(phase.end);
        // Внутрішній максимум R*M може виникнути до кінця фази через втрату маси.
        // Тому перевіряємо всю доступну частину фази, а не лише її кінцеву точку.
        const SAMPLES_PER_PHASE: usize = 64;
        for sample in 0..=SAMPLES_PER_PHASE {
            let sample_fraction = sample as f64 / SAMPLES_PER_PHASE as f64;
            let sampled_age = phase.start + (sampled_end - phase.start) * sample_fraction;
            let phase_fraction = clamp(
                (sampled_age - phase.start) / (phase.end - phase.start), 0.0, 1.0,
            );
            let smooth_fraction = phase_fraction * phase_fraction * (3.0 - 2.0 * phase_fraction);
            let candidate_radius = rms * (1.0 + (phase.radius_factor - 1.0) * smooth_fraction);
            let candidate_mass_loss = (
                completed_mass_loss_fraction + phase.mass_loss_fraction * smooth_fraction
            ).clamp(0.0, 0.99);
            let candidate_mass = m0 * (1.0 - ms_wind_fraction)
                * (1.0 - candidate_mass_loss) * M_SUN;
            // Орбіта змінюється як 1/M зорі, тому для поглинання важливий добуток R*M.
            let candidate_reach_kg_m = candidate_radius * candidate_mass;
            if candidate_reach_kg_m > maximum_engulfment_reach_kg_m {
                maximum_engulfment_reach_kg_m = candidate_reach_kg_m;
                maximum_engulfment_radius_m = candidate_radius;
                maximum_engulfment_age_seconds = sampled_age;
                stellar_mass_at_maximum_engulfment_radius_kg = candidate_mass;
            }
            if candidate_radius > maximum_radius_m {
                maximum_radius_m = candidate_radius;
                maximum_radius_age_seconds = sampled_age;
                stellar_mass_at_maximum_radius_kg = candidate_mass;
            }
        }
        if input.age_seconds >= phase.end {
            completed_mass_loss_fraction += phase.mass_loss_fraction;
        } else {
            break;
        }
    }
    let mut mass = m0;
    let mut radius = rms;
    let mut luminosity = lms;
    let mut stage = StellarTrackStage::PreMainSequence;
    let mut remnant = StellarTrackRemnant::None;
    let mut wind_rate = 0.0;
    let mut wind_regime = "main-sequence-line-driven-or-coronal".to_string();
    let mut collapse_energy = None;
    let mut current_period = None;
    let mut spin_down = None;
    let mut natal_kick_velocity_m_s = None;
    let mut ns_field = None;
    let mut ns_birth_period = None;
    let mut pre_collapse_mass_kg = None;

    if let Some(p) = current_phase {
        stage = p.stage;
        let x = progress;
        let smooth = x * x * (3.0 - 2.0 * x);
        let target_radius = rms * p.radius_factor;
        let target_lum = lms * p.luminosity_factor;
        radius = rms * (1.0 + (p.radius_factor - 1.0) * smooth);
        luminosity = lms * (1.0 + (p.luminosity_factor - 1.0) * smooth);
        let completed_wind_fraction = phases.iter()
            .filter(|phase| input.age_seconds >= phase.end)
            .map(|phase| phase.mass_loss_fraction)
            .sum::<f64>();
        let wind_fraction = completed_wind_fraction + p.mass_loss_fraction * smooth;
        mass = m0 * (1.0 - ms_wind_fraction) * (1.0 - wind_fraction);
        let duration = p.end - p.start;
        // Втрати на головній послідовності застосовуються до маси перед пост-MS фазами.
        wind_rate = m0 * (1.0 - ms_wind_fraction) * M_SUN * p.mass_loss_fraction
            * 6.0 * x * (1.0 - x) / duration;
        if p.stage == StellarTrackStage::CoreCollapse {
            pre_collapse_mass_kg = Some(mass * M_SUN);
        }
        wind_regime = match p.stage {
            StellarTrackStage::AsymptoticGiantBranch => "dust-driven-superwind",
            StellarTrackStage::WolfRayet => "wolf-rayet-line-driven-wind",
            StellarTrackStage::RedSupergiant => "cool-supergiant-wind",
            _ => "stellar-wind",
        }.into();
        let _ = (target_radius, target_lum, duration);
    } else if input.age_seconds >= end_life {
        if m0 < 7.0 {
            remnant = StellarTrackRemnant::WhiteDwarf;
            stage = StellarTrackStage::WhiteDwarf;
            mass = wd_mass(m0);
            radius = wd_radius(mass);
            let cooling = (input.age_seconds - end_life).max(0.0);
            luminosity = 0.02 * L_SUN * (1.0 + cooling / (100.0e6 * YEAR)).powf(-1.18);
            wind_regime = "white-dwarf-cooling".into();
        } else if m0 < 25.0 {
            remnant = StellarTrackRemnant::NeutronStar;
            mass = clamp(1.25 + 0.035 * (m0 - 8.0), 1.25, 2.2);
            radius = R_NS;
            let cooling = (input.age_seconds - end_life).max(0.0);
            luminosity = 1.0e-3 * L_SUN * (1.0 + cooling / (1.0e6 * YEAR)).powf(-1.2);
            collapse_energy = Some(1.0e44);
            pre_collapse_mass_kg = Some(m0 * (1.0 - ms_wind_fraction)
                * (1.0 - phases.iter().map(|phase| phase.mass_loss_fraction).sum::<f64>()) * M_SUN);
            natal_kick_velocity_m_s = Some(neutron_star_natal_kick(&input.id));
            let generated = neutron_star_birth_properties(&input.id, m0, z);
            ns_birth_period = Some(input.neutron_star_birth_period_seconds.unwrap_or(generated.0));
            ns_field = Some(input.neutron_star_surface_field_tesla.unwrap_or(generated.1));
            if let (Some(p0), Some(b)) = (ns_birth_period, ns_field) {
                let k = b * b * radius.powi(6) / (4.0 * std::f64::consts::PI.powi(2) * I_NS * C.powi(3));
                let period = (p0 * p0 + 2.0 * k * cooling).sqrt();
                current_period = Some(period);
                spin_down = Some(4.0 * std::f64::consts::PI.powi(2) * I_NS * (period - p0).max(0.0) / (period.powi(3) * cooling.max(1.0)));
                stage = if b >= 1.0e9 { StellarTrackStage::Magnetar }
                    else if period <= 10.0 { StellarTrackStage::Pulsar }
                    else { StellarTrackStage::NeutronStar };
            } else {
                stage = StellarTrackStage::NeutronStar;
            }
            wind_regime = "compact-remnant-negligible-wind".into();
        } else {
            // Black-hole formation is deliberately outside the current game scope.
            remnant = StellarTrackRemnant::ExcludedCompactRemnant;
            stage = StellarTrackStage::CompactRemnantExcluded;
            mass = m0 * (1.0 - ms_wind_fraction)
                * (1.0 - phases.iter().map(|phase| phase.mass_loss_fraction).sum::<f64>());
            radius = 0.0;
            luminosity = 1.0e-12 * L_SUN;
            wind_regime = "excluded-from-current-scope".into();
        }
    }

    if current_phase.is_none() && input.age_seconds < t_pms {
        let fraction = (input.age_seconds / t_pms).clamp(0.0, 1.0);
        let contraction_progress = fraction.sqrt();
        progress = fraction;
        let initial_radius_factor = if m0 < 1.5 { 3.0 } else { 2.0 };
        let initial_luminosity_factor = if m0 < 1.5 { 2.5 } else { 1.8 };
        stage = StellarTrackStage::PreMainSequence;
        radius = rzams * (initial_radius_factor - (initial_radius_factor - 1.0) * contraction_progress);
        luminosity = lzams * (initial_luminosity_factor - (initial_luminosity_factor - 1.0) * contraction_progress);
        // `mass` is stored in solar masses until final conversion below.
        mass = m0;
        wind_rate = 0.0;
        wind_regime = "pre-main-sequence-accretion-and-contraction-not-resolved".into();
    } else if current_phase.is_none() && input.age_seconds < t_end_ms {
        let fraction = ((input.age_seconds - t_zams) / tms).clamp(0.0, 1.0);
        let smooth = fraction * fraction * (3.0 - 2.0 * fraction);
        progress = fraction;
        // Неперервна інтерполяція від ZAMS до TMS та інтегрований зоряний вітер.
        stage = StellarTrackStage::MainSequence;
        let structural_progress = fraction.sqrt();
        luminosity = lzams + (lms - lzams) * structural_progress;
        radius = rzams + (rms - rzams) * structural_progress;
        mass = m0 * (1.0 - ms_wind_fraction * smooth);
        wind_rate = m0 * M_SUN * ms_wind_fraction
            * 6.0 * fraction * (1.0 - fraction) / tms;
        wind_regime = if m0 >= 3.5 {
            "vink-ob-line-driven-main-sequence-wind"
        } else {
            "weak-main-sequence-coronal-wind"
        }.into();
    }
    let final_mass = mass * M_SUN;
    let radius_m = if radius > 0.0 { Some(radius) } else { None };
    let teff = radius_m.map(|r| teff(luminosity, r));
    let gravity = radius_m.map(|r| G * final_mass / (r * r));
    let elapsed_wind = if input.age_seconds > tms { (input.age_seconds - tms).min((end_life - tms).max(0.0)) } else { 0.0 };
    let mass_lost = (input.initial_mass_kg - final_mass).max(0.0);
    let estimated_lifetime = if m0 < 7.0 { end_life } else { phases.last().map(|p| p.start).unwrap_or(end_life) };

    if !final_mass.is_finite() || final_mass <= 0.0 || !luminosity.is_finite() || luminosity <= 0.0
        || radius_m.is_some_and(|r| !r.is_finite() || r <= 0.0) {
        return Err("Stellar track produced a non-finite or invalid physical state.".into());
    }
    let _ = elapsed_wind;
    Ok(StellarTrackSnapshot {
        id: input.id.clone(), initial_mass_kg: input.initial_mass_kg, current_mass_kg: final_mass,
        engulfed_planet_mass_kg: 0.0,
        age_seconds: input.age_seconds, metallicity_solar: z, stage, stage_progress: progress,
        remnant, radius_m, maximum_radius_m, maximum_radius_age_seconds,
        stellar_mass_at_maximum_radius_kg,
        maximum_engulfment_radius_m, maximum_engulfment_age_seconds,
        stellar_mass_at_maximum_engulfment_radius_kg,
        luminosity_w: luminosity, effective_temperature_k: teff,
        surface_gravity_m_per_s2: gravity,
        pre_main_sequence_lifetime_seconds: t_pms,
        zero_age_main_sequence_age_seconds: t_zams,
        main_sequence_lifetime_seconds: tms,
        estimated_lifetime_seconds: estimated_lifetime, mass_lost_kg: mass_lost,
        pre_collapse_mass_kg,
        wind_mass_loss_rate_kg_per_second: wind_rate, wind_regime,
        core_collapse_energy_j: collapse_energy, neutron_star_birth_period_seconds: ns_birth_period,
        neutron_star_current_period_seconds: current_period, neutron_star_surface_field_tesla: ns_field,
        spin_down_luminosity_w: spin_down, natal_kick_velocity_m_s, events,
        caveats: vec![
            "Semi-analytic game-scale tracks; not a 1-D stellar structure solver or a MESA/BPASS interpolation grid.".into(),
            "Phase durations, radii, luminosities and wind rates are calibrated-order parameterizations and should be refined against published tracks across mass and metallicity.".into(),
            "Horizontal-branch versus red-clump naming is selected by progenitor mass; detailed morphology depends on age, helium abundance, mass loss and metallicity.".into(),
            "Natal kicks use a deterministic isotropic Maxwellian population prescription (1D sigma 265 km/s); individual kick vectors are stochastic approximations, not progenitor-specific hydrodynamic predictions.".into(),
            "Neutron-star birth spin and magnetic field use a deterministic ID-seeded population prescription unless explicit values are supplied; individual birth properties remain uncertain.".into(),
            "Main-sequence lifetimes and critical helium/giant-branch transitions use Hurley–Pols–Tout (2000); ZAMS luminosity/radius use Tout et al. (1996); MS/BSG OB winds use Vink et al.; RGB/He-burning winds use Reimers (eta_R=0.1), AGB uses Blöcker (eta_B=0.2), RSG uses Nieuwenhuijzen-de Jager, and WR uses Nugis-Lamers. Post-MS phase durations and L/R trajectories remain reduced-order PSFE fits, not MESA tracks.".into(),
            "Planetary atmosphere escape is exposed as an irradiation/wind risk input to downstream screening; this track does not claim a resolved hydrodynamic escape simulation.".into(),
            "Black-hole and galactic-centre objects are intentionally excluded from this implementation.".into(),
        ],
    })
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StellarDiskIrradiationSample {
    pub age_seconds: f64,
    pub stage: StellarTrackStage,
    pub protostellar_accretion_active: bool,
    pub pre_main_sequence_active: bool,
    pub stellar_mass_kg: f64,
    pub accreted_mass_kg: f64,
    pub photospheric_luminosity_w: f64,
    pub accretion_luminosity_w: f64,
    pub disk_irradiating_luminosity_w: f64,
    pub accretion_rate_kg_per_second: f64,
    pub radius_m: Option<f64>,
    pub effective_temperature_k: Option<f64>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct StellarDiskIrradiationHistory {
    pub star_id: String,
    pub disk_lifetime_seconds: f64,
    pub formation_time_origin: String,
    pub prestellar_collapse_duration_seconds: f64,
    pub protostellar_accretion_duration_seconds: f64,
    pub pre_main_sequence_duration_seconds: f64,
    pub initial_seed_mass_kg: f64,
    pub final_assembled_mass_kg: f64,
    pub average_stellar_mass_kg: f64,
    pub average_photospheric_luminosity_w: f64,
    pub average_accretion_luminosity_w: f64,
    pub average_disk_coupled_accretion_luminosity_w: f64,
    pub accretion_disk_coupling_fraction: f64,
    pub average_luminosity_w: f64,
    pub initial_luminosity_w: f64,
    pub final_luminosity_w: f64,
    pub integration_method: String,
    pub samples: Vec<StellarDiskIrradiationSample>,
    pub caveats: Vec<String>,
}

/// Sample the pre-main-sequence/main-sequence track over the disk lifetime.
/// Simpson integration provides a time-averaged irradiation boundary for the
/// existing disk solver, which currently accepts a stationary stellar source.
pub fn build_stellar_disk_irradiation_history(
    star_id: &str,
    initial_mass_kg: f64,
    metallicity_solar: f64,
    disk_lifetime_seconds: f64,
    sample_intervals: usize,
) -> Result<StellarDiskIrradiationHistory, String> {
    if star_id.trim().is_empty() {
        return Err("starId must not be empty.".into());
    }
    positive(initial_mass_kg, "initialMassKg")?;
    positive(metallicity_solar, "metallicitySolar")?;
    positive(disk_lifetime_seconds, "diskLifetimeSeconds")?;
    if sample_intervals < 2 || sample_intervals > 256 || sample_intervals % 2 != 0 {
        return Err("sampleIntervals must be even and in [2, 256].".into());
    }

    let mass_solar = initial_mass_kg / M_SUN;
    let accretion_duration = (0.5e6 * YEAR * mass_solar.max(0.08).powf(-0.5))
        .clamp(0.05e6 * YEAR, 2.0e6 * YEAR);
    let pms_duration = pre_main_sequence_lifetime_seconds(mass_solar);
    let prestellar_collapse_duration = (0.1e6 * YEAR * mass_solar.max(0.08).powf(-0.25))
        .clamp(0.03e6 * YEAR, 0.5e6 * YEAR);
    let mut samples = Vec::with_capacity(sample_intervals + 1);
    let mut weighted_photospheric = 0.0;
    let mut weighted_stellar_mass = 0.0;
    let accretion_disk_coupling_fraction = 0.10;
    let mut weighted_accretion = 0.0;
    let mut weighted_coupled_accretion = 0.0;
    let mut weighted_total = 0.0;
    for index in 0..=sample_intervals {
        let age = disk_lifetime_seconds * index as f64 / sample_intervals as f64;
        let track = evolve_stellar_track(&StellarTrackInput {
            id: star_id.into(),
            initial_mass_kg,
            age_seconds: age,
            metallicity_solar: Some(metallicity_solar),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        })?;
        let accretion_fraction = (age / accretion_duration).clamp(0.0, 1.0);
        let smooth_accretion = accretion_fraction * accretion_fraction
            * (3.0 - 2.0 * accretion_fraction);
        let accretion_rate = if age < accretion_duration {
            0.9 * initial_mass_kg * 6.0 * accretion_fraction
                * (1.0 - accretion_fraction) / accretion_duration
        } else { 0.0 };
        let instantaneous_accretor_mass = initial_mass_kg
            * (0.1 + 0.9 * smooth_accretion);
        let accretion_luminosity = match track.radius_m {
            Some(radius) if radius > 0.0 => G * instantaneous_accretor_mass
                * accretion_rate / radius,
            _ => 0.0,
        };
        let coupled_accretion_luminosity = accretion_luminosity * accretion_disk_coupling_fraction;
        let total_luminosity = track.luminosity_w + coupled_accretion_luminosity;
        let weight = if index == 0 || index == sample_intervals {
            1.0
        } else if index % 2 == 0 {
            2.0
        } else {
            4.0
        };
        weighted_photospheric += weight * track.luminosity_w;
        weighted_stellar_mass += weight * instantaneous_accretor_mass;
        weighted_accretion += weight * accretion_luminosity;
        weighted_coupled_accretion += weight * coupled_accretion_luminosity;
        weighted_total += weight * total_luminosity;
        samples.push(StellarDiskIrradiationSample {
            age_seconds: age,
            stage: track.stage,
            protostellar_accretion_active: age < accretion_duration,
            pre_main_sequence_active: track.stage == StellarTrackStage::PreMainSequence,
            stellar_mass_kg: instantaneous_accretor_mass,
            accreted_mass_kg: (instantaneous_accretor_mass - 0.1 * initial_mass_kg).max(0.0),
            photospheric_luminosity_w: track.luminosity_w,
            accretion_luminosity_w: accretion_luminosity,
            disk_irradiating_luminosity_w: total_luminosity,
            accretion_rate_kg_per_second: accretion_rate,
            radius_m: track.radius_m,
            effective_temperature_k: track.effective_temperature_k,
        });
    }
    let simpson_denominator = 3.0 * sample_intervals as f64;
    let average_photospheric = weighted_photospheric / simpson_denominator;
    let average_stellar_mass = weighted_stellar_mass / simpson_denominator;
    let average_accretion = weighted_accretion / simpson_denominator;
    let average_coupled_accretion = weighted_coupled_accretion / simpson_denominator;
    let average_luminosity = weighted_total / simpson_denominator;
    if [average_photospheric, average_accretion, average_coupled_accretion, average_luminosity]
        .iter().any(|value| !value.is_finite() || *value <= 0.0) {
        return Err("Stellar disk irradiation integration produced invalid luminosity.".into());
    }
    Ok(StellarDiskIrradiationHistory {
        star_id: star_id.into(),
        disk_lifetime_seconds,
        formation_time_origin: "onset-of-protostellar-collapse".into(),
        prestellar_collapse_duration_seconds: prestellar_collapse_duration,
        protostellar_accretion_duration_seconds: accretion_duration,
        pre_main_sequence_duration_seconds: pms_duration,
        initial_seed_mass_kg: 0.1 * initial_mass_kg,
        final_assembled_mass_kg: initial_mass_kg,
        average_stellar_mass_kg: average_stellar_mass,
        average_photospheric_luminosity_w: average_photospheric,
        average_accretion_luminosity_w: average_accretion,
        average_disk_coupled_accretion_luminosity_w: average_coupled_accretion,
        accretion_disk_coupling_fraction,
        average_luminosity_w: average_luminosity,
        initial_luminosity_w: samples.first().unwrap().disk_irradiating_luminosity_w,
        final_luminosity_w: samples.last().unwrap().disk_irradiating_luminosity_w,
        integration_method: format!("composite-simpson-rule-{sample_intervals}-intervals"),
        samples,
        caveats: vec![
            "The disk receives time-averaged photospheric luminosity plus 10% geometric coupling of protostellar accretion luminosity; the remaining accretion radiation is not assumed to intercept the disk. The current radial/2D solvers still use a stationary irradiation boundary.".into(),
            "The stellar mass grows from a 10% seed to the requested assembled mass using a smooth accretion prescription; the disk solver still uses a stationary central gravitational mass, so the time-varying stellar potential is not yet coupled to orbital dynamics.".into(),
            "Prestellar collapse and protostellar accretion overlap the early disk epoch; the accretion history is a smooth population-level prescription, not a resolved radiation-hydrodynamic accretion solution.".into(),
            "The pre-main-sequence luminosity/radius history is a reduced-order contraction track, not a resolved Hayashi/Henyey stellar-structure solution.".into(),
            "Accretion luminosity assumes material reaches the stellar surface; magnetic truncation, boundary-layer geometry and episodic bursts are not individually resolved.".into(),
        ],
    })
}

#[cfg(test)]
mod stellar_disk_irradiation_tests {
    use super::*;

    #[test]
    fn solar_mass_disk_irradiation_includes_pre_main_sequence_luminosity() {
        let history = build_stellar_disk_irradiation_history(
            "solar-pms-disk", M_SUN, 1.0, 3.0e6 * YEAR, 32,
        ).unwrap();
        assert_eq!(history.samples.len(), 33);
        assert_eq!(history.samples[0].stage, StellarTrackStage::PreMainSequence);
        assert!(history.samples[0].protostellar_accretion_active);
        assert!(history.samples[0].pre_main_sequence_active);
        assert!(history.pre_main_sequence_duration_seconds > history.protostellar_accretion_duration_seconds);
        assert!((history.samples[0].stellar_mass_kg - 0.1 * M_SUN).abs() < M_SUN * 1.0e-12);
        assert!((history.samples.last().unwrap().stellar_mass_kg - M_SUN).abs() < M_SUN * 1.0e-12);
        assert!(history.average_stellar_mass_kg > history.initial_seed_mass_kg);
        assert!(history.average_stellar_mass_kg < history.final_assembled_mass_kg);
        assert!(history.average_luminosity_w > 0.0);
        assert!(history.initial_luminosity_w > history.final_luminosity_w);
        assert!(history.average_accretion_luminosity_w > 0.0);
        assert!(history.average_disk_coupled_accretion_luminosity_w > 0.0);
        assert!((history.average_luminosity_w - history.average_photospheric_luminosity_w
            - history.average_disk_coupled_accretion_luminosity_w).abs()
            < history.average_luminosity_w * 1.0e-12);
    }

    #[test]
    fn massive_star_can_reach_main_sequence_during_disk_epoch() {
        let history = build_stellar_disk_irradiation_history(
            "massive-pms-disk", 15.0 * M_SUN, 1.0, 2.0e6 * YEAR, 32,
        ).unwrap();
        assert!(history.samples.iter().any(|sample| sample.stage == StellarTrackStage::MainSequence
            || sample.stage == StellarTrackStage::BlueSupergiant));
    }

    #[test]
    fn irradiation_history_rejects_odd_sampling_intervals() {
        assert!(build_stellar_disk_irradiation_history(
            "invalid-sampling", M_SUN, 1.0, YEAR, 31,
        ).is_err());
    }
}

/// Calculate the first-order response of an initially bound planetary orbit to
/// isotropic stellar mass loss. Core-collapse assumes a circular orbit at the
/// instant of mass ejection and no natal kick.
pub fn stellar_mass_loss_orbit_response(track: &StellarTrackSnapshot) -> serde_json::Value {
    match track.remnant {
        StellarTrackRemnant::NeutronStar => {
            let pre_collapse = track.pre_collapse_mass_kg.unwrap_or(track.initial_mass_kg);
            let q = track.current_mass_kg / pre_collapse;
            let wind_factor = track.initial_mass_kg / pre_collapse;
            if q <= 0.5 {
                serde_json::json!({
                    "regime":"impulsive-core-collapse",
                    "bound":false,
                    "eccentricity":(1.0-q)/q,
                    "semiMajorAxisFactor":null,
                    "adiabaticWindExpansionFactor":wind_factor,
                    "retainedMassFractionAtCollapse":q,
                    "assumption":"initially-circular-orbit-isotropic-ejection-no-natal-kick"
                })
            } else {
                let impulse_factor = q / (2.0*q - 1.0);
                serde_json::json!({
                    "regime":"impulsive-core-collapse",
                    "bound":true,
                    "eccentricity":(1.0-q)/q,
                    "semiMajorAxisFactor":wind_factor*impulse_factor,
                    "adiabaticWindExpansionFactor":wind_factor,
                    "impulsiveExpansionFactor":impulse_factor,
                    "retainedMassFractionAtCollapse":q,
                    "assumption":"initially-circular-orbit-isotropic-ejection-no-natal-kick"
                })
            }
        }
        StellarTrackRemnant::ExcludedCompactRemnant => serde_json::json!({
            "regime":"compact-remnant-excluded",
            "bound":null,
            "eccentricity":null,
            "semiMajorAxisFactor":null,
            "assumption":"orbital-response-not-modelled-for-excluded-remnant"
        }),
        StellarTrackRemnant::WhiteDwarf | StellarTrackRemnant::None => {
            let factor = track.initial_mass_kg / track.current_mass_kg;
            serde_json::json!({
                "regime":"adiabatic-isotropic-mass-loss",
                "bound":true,
                "eccentricity":null,
                "semiMajorAxisFactor":factor,
                "assumption":"mass-loss-timescale-longer-than-orbital-period"
            })
        }
    }
}



/// Переносить масу поглинутих тіл у кінцевий зоряний резервуар з урахуванням
/// частки цієї маси, що зберігається після подальшої втрати зоряної оболонки.
pub fn apply_engulfment_mass_to_track(
    track: &mut StellarTrackSnapshot,
    engulfed_mass_kg: f64,
) -> Result<f64, String> {
    if !engulfed_mass_kg.is_finite() || engulfed_mass_kg < 0.0 {
        return Err("engulfedMassKg must be finite and non-negative.".into());
    }
    if engulfed_mass_kg == 0.0 {
        return Ok(0.0);
    }
    let mass_at_accretion_epoch = track.stellar_mass_at_maximum_engulfment_radius_kg
        .max(track.current_mass_kg)
        .max(1.0);
    let retained_fraction = (track.current_mass_kg / mass_at_accretion_epoch).clamp(0.0, 1.0);
    let retained_mass = engulfed_mass_kg * retained_fraction;
    track.engulfed_planet_mass_kg += engulfed_mass_kg;
    // Engulfment occurs at the historical expanded-envelope epoch, before a
    // later compact-remnant transition. The full parcel therefore contributes
    // to the progenitor mass at that epoch and to pre-collapse mass; only the
    // retained remnant fraction survives subsequent winds and core collapse.
    track.stellar_mass_at_maximum_engulfment_radius_kg += engulfed_mass_kg;
    if let Some(pre_collapse_mass) = track.pre_collapse_mass_kg.as_mut() {
        *pre_collapse_mass += engulfed_mass_kg;
    }
    track.current_mass_kg += retained_mass;
    track.mass_lost_kg = (track.initial_mass_kg + track.engulfed_planet_mass_kg
        - track.current_mass_kg).max(0.0);
    track.events.push(StellarTrackEvent {
        kind: StellarTrackEventKind::PlanetaryEngulfment,
        age_seconds: track.maximum_engulfment_age_seconds,
        description: format!(
            "Planetary engulfment transferred {:.6e} kg; {:.6e} kg retained in the final stellar object.",
            engulfed_mass_kg, retained_mass
        ),
    });
    track.events.sort_by(|a, b| a.age_seconds.total_cmp(&b.age_seconds));

    if track.remnant == StellarTrackRemnant::WhiteDwarf {
        let mass_solar = track.current_mass_kg / M_SUN;
        track.radius_m = Some(wd_radius(mass_solar));
    } else if track.remnant == StellarTrackRemnant::NeutronStar {
        // Для нейтронної зорі залишаємо радіус канонічним; EOS масивного залишку тут не розв'язується.
        track.radius_m = Some(R_NS);
    } else if track.radius_m.is_some() {
        let ratio = track.current_mass_kg / (track.current_mass_kg - retained_mass).max(1.0);
        track.radius_m = track.radius_m.map(|radius| radius * ratio.powf(0.8));
        track.luminosity_w *= ratio.powf(3.5);
    }
    if let Some(radius) = track.radius_m {
        track.effective_temperature_k = Some(teff(track.luminosity_w, radius));
        track.surface_gravity_m_per_s2 = Some(G * track.current_mass_kg / radius.powi(2));
    }
    track.caveats.push(format!(
        "Engulfment transferred {:.6e} kg; {:.6e} kg retained after subsequent stellar mass loss (retention fraction {:.6}).",
        engulfed_mass_kg, retained_mass, retained_fraction
    ));
    Ok(retained_mass)
}

/// Розраховує орбітальну реакцію конкретної планети на втрату маси та натальний kick.
pub fn stellar_kick_orbit_response(
    track: &StellarTrackSnapshot,
    planet_id: &str,
    semi_major_axis_m: f64,
    eccentricity: f64,
    inclination_rad: f64,
    stellar_mass_at_orbit_epoch_kg: f64,
) -> Result<serde_json::Value, String> {
    positive(semi_major_axis_m, "semiMajorAxisM")?;
    positive(stellar_mass_at_orbit_epoch_kg, "stellarMassAtOrbitEpochKg")?;
    if !eccentricity.is_finite() || !(0.0..1.0).contains(&eccentricity) {
        return Err("eccentricity must be finite and in [0, 1).".into());
    }
    if !inclination_rad.is_finite() || !(0.0..=std::f64::consts::PI).contains(&inclination_rad) {
        return Err("inclinationRad must be finite and in [0, pi].".into());
    }
    if track.remnant == StellarTrackRemnant::ExcludedCompactRemnant {
        return Ok(serde_json::json!({
            "regime": "excluded-compact-remnant-orbit-unresolved",
            "bound": null, "semiMajorAxisFactor": null, "semiMajorAxisM": null,
            "eccentricity": null, "inclinationRad": null,
            "assumption": "compact-remnant outcome is intentionally outside the current PSFE scope"
        }));
    }
    if track.remnant != StellarTrackRemnant::NeutronStar {
        let factor = stellar_mass_at_orbit_epoch_kg / track.current_mass_kg.max(1.0);
        return Ok(serde_json::json!({
            "regime": "adiabatic-stellar-wind", "bound": true,
            "semiMajorAxisFactor": factor, "semiMajorAxisM": semi_major_axis_m * factor,
            "eccentricity": eccentricity, "inclinationRad": inclination_rad,
            "stellarMassAtOrbitEpochKg": stellar_mass_at_orbit_epoch_kg,
            "finalStellarMassKg": track.current_mass_kg,
            "assumption": "isotropic slow wind mass loss; orbital eccentricity and inclination conserved"
        }));
    }
    let kick = track.natal_kick_velocity_m_s
        .ok_or_else(|| "Neutron-star track is missing its generated natal kick.".to_string())?;
    let pre_collapse_mass = track.pre_collapse_mass_kg
        .ok_or_else(|| "Neutron-star track is missing pre-collapse mass.".to_string())?;
    // Mass lost before the planetary orbit epoch is handled adiabatically;
    // the supernova mass loss and natal kick are an instantaneous impulse.
    let wind_expansion = stellar_mass_at_orbit_epoch_kg / pre_collapse_mass;
    let a = semi_major_axis_m * wind_expansion;
    let mu_pre = G * pre_collapse_mass;
    let p = a * (1.0 - eccentricity * eccentricity);

    // Uniform mean anomaly represents uniform sampling in orbital time.
    // Convert it to true anomaly by solving Kepler's equation, rather than
    // drawing true anomaly uniformly (which over-samples periapsis).
    let phase_hash = stable_seed_hash(&format!("{}::{}::orbital-phase", track.id, planet_id));
    let mean_anomaly = 2.0 * std::f64::consts::PI * uniform_open(splitmix64(phase_hash));
    let mut eccentric_anomaly = mean_anomaly;
    for _ in 0..12 {
        let residual = eccentric_anomaly - eccentricity * eccentric_anomaly.sin() - mean_anomaly;
        let derivative = 1.0 - eccentricity * eccentric_anomaly.cos();
        let correction = residual / derivative.max(1.0e-12);
        eccentric_anomaly -= correction;
        if correction.abs() < 1.0e-13 { break; }
    }
    let true_anomaly = 2.0 * (((1.0 + eccentricity).sqrt()
        * (eccentric_anomaly * 0.5).sin())
        .atan2((1.0 - eccentricity).sqrt() * (eccentric_anomaly * 0.5).cos()));

    // The argument of periapsis and ascending node are not part of the current
    // scalar orbital-element contract. Give them deterministic, isotropic
    // orientations so the kick is applied in a 3-D inertial frame rather than
    // incorrectly treating its XYZ components as radial/tangential/normal.
    // The ascending node is shared by planets in one system; argument of
    // periapsis is independently deterministic because it is not yet carried
    // by the scalar orbital-element contract.
    let node_seed = stable_seed_hash(&format!("{}::system-orbital-node", track.id));
    let node = 2.0 * std::f64::consts::PI * uniform_open(splitmix64(node_seed));
    let periapsis_seed = stable_seed_hash(&format!("{}::{}::argument-of-periapsis", track.id, planet_id));
    let argument_periapsis = 2.0 * std::f64::consts::PI * uniform_open(splitmix64(periapsis_seed));
    let (sin_node, cos_node) = node.sin_cos();
    let (sin_i, cos_i) = inclination_rad.sin_cos();
    let (sin_omega, cos_omega) = argument_periapsis.sin_cos();
    let basis_p = [
        cos_node * cos_omega - sin_node * sin_omega * cos_i,
        sin_node * cos_omega + cos_node * sin_omega * cos_i,
        sin_omega * sin_i,
    ];
    let basis_q = [
        -cos_node * sin_omega - sin_node * cos_omega * cos_i,
        -sin_node * sin_omega + cos_node * cos_omega * cos_i,
        cos_omega * sin_i,
    ];
    let basis_h = [sin_node * sin_i, -cos_node * sin_i, cos_i];
    let radius = p / (1.0 + eccentricity * true_anomaly.cos());
    let speed_scale = (mu_pre / p).sqrt();
    let radial = radius * true_anomaly.cos();
    let transverse = radius * true_anomaly.sin();
    let position = [
        radial * basis_p[0] + transverse * basis_q[0],
        radial * basis_p[1] + transverse * basis_q[1],
        radial * basis_p[2] + transverse * basis_q[2],
    ];
    let velocity = [
        speed_scale * (-true_anomaly.sin() * basis_p[0]
            + (eccentricity + true_anomaly.cos()) * basis_q[0]),
        speed_scale * (-true_anomaly.sin() * basis_p[1]
            + (eccentricity + true_anomaly.cos()) * basis_q[1]),
        speed_scale * (-true_anomaly.sin() * basis_p[2]
            + (eccentricity + true_anomaly.cos()) * basis_q[2]),
    ];
    let kick_projection = [
        kick[0] * basis_p[0] + kick[1] * basis_p[1] + kick[2] * basis_p[2],
        kick[0] * basis_q[0] + kick[1] * basis_q[1] + kick[2] * basis_q[2],
        kick[0] * basis_h[0] + kick[1] * basis_h[1] + kick[2] * basis_h[2],
    ];
    let post_velocity = [
        velocity[0] - kick[0], velocity[1] - kick[1], velocity[2] - kick[2],
    ];
    let mu_post = G * track.current_mass_kg;
    let speed_squared = post_velocity.iter().map(|v| v * v).sum::<f64>();
    let position_squared = position.iter().map(|v| v * v).sum::<f64>();
    let specific_energy = 0.5 * speed_squared - mu_post / position_squared.sqrt();
    let h_vec = [
        position[1] * post_velocity[2] - position[2] * post_velocity[1],
        position[2] * post_velocity[0] - position[0] * post_velocity[2],
        position[0] * post_velocity[1] - position[1] * post_velocity[0],
    ];
    let h_squared = h_vec.iter().map(|v| v * v).sum::<f64>();
    let bound = specific_energy < 0.0;
    let (semi_major_axis, orbital_eccentricity) = if bound {
        let new_a = -mu_post / (2.0 * specific_energy);
        let e_squared = (1.0 + 2.0 * specific_energy * h_squared / mu_post.powi(2)).max(0.0);
        (Some(new_a), e_squared.sqrt())
    } else {
        (None, (1.0 + 2.0 * specific_energy * h_squared / mu_post.powi(2)).max(0.0).sqrt())
    };
    let post_inclination = if h_squared > 0.0 {
        Some((h_vec[2] / h_squared.sqrt()).clamp(-1.0, 1.0).acos())
    } else { None };
    Ok(serde_json::json!({
        "regime": "impulsive-core-collapse-with-3d-natal-kick",
        "bound": bound,
        "semiMajorAxisFactor": semi_major_axis.map(|value| value / semi_major_axis_m),
        "semiMajorAxisM": semi_major_axis,
        "eccentricity": orbital_eccentricity,
        "inclinationRad": post_inclination,
        "natalKickVelocityMS": kick,
        "natalKickComponentsInOrbitalFrameMS": kick_projection,
        "adiabaticWindExpansionFactor": wind_expansion,
        "stellarMassAtOrbitEpochKg": stellar_mass_at_orbit_epoch_kg,
        "preCollapseMassKg": pre_collapse_mass,
        "postCollapseMassKg": track.current_mass_kg,
        "meanAnomalyRad": mean_anomaly,
        "trueAnomalyRad": true_anomaly,
        "orbitalPhaseSampling": "uniform-mean-anomaly",
        "orbitalNodeRad": node,
        "argumentOfPeriapsisRad": argument_periapsis,
        "assumedPreKickInclinationRad": inclination_rad,
        "assumption": "Keplerian osculating elements at a deterministic time-uniform orbital phase; isotropic 3-D kick in the stellar inertial frame; planets treated as test particles"
    }))
}

/// Estimate the present stellar irradiation at a planet and flag geometric engulfment.
/// Planetary atmosphere escape is an energy-limited upper-bound screen, not a hydrodynamic solve.
pub fn assess_planetary_environment(track: &StellarTrackSnapshot, semi_major_axis_m: f64) -> Result<serde_json::Value, String> {
    positive(semi_major_axis_m, "semiMajorAxisM")?;
    let flux = track.luminosity_w / (4.0 * std::f64::consts::PI * semi_major_axis_m.powi(2));
    let earth_flux = L_SUN / (4.0 * std::f64::consts::PI * 1.495978707e11_f64.powi(2));
    let ratio = flux / earth_flux;
    let engulfed = track.radius_m.is_some_and(|r| semi_major_axis_m <= 1.2 * r);
    let orbital_response = stellar_mass_loss_orbit_response(track);
    let xuv_fraction = match track.stage {
        StellarTrackStage::MainSequence => 1.0e-3,
        StellarTrackStage::Subgiant | StellarTrackStage::RedGiantBranch | StellarTrackStage::HorizontalBranch | StellarTrackStage::RedClump | StellarTrackStage::AsymptoticGiantBranch => 1.0e-4,
        StellarTrackStage::BlueSupergiant | StellarTrackStage::RedSupergiant | StellarTrackStage::WolfRayet | StellarTrackStage::CoreCollapse => 1.0e-2,
        _ => 1.0e-5,
    };
    Ok(serde_json::json!({
        "stellarStage": track.stage,
        "semiMajorAxisM": semi_major_axis_m,
        "bolometricFluxWPerM2": flux,
        "earthFluxRatio": ratio,
        "estimatedXuvFluxWPerM2": flux * xuv_fraction,
        "stellarWindRegime": track.wind_regime,
        "stellarWindMassLossRateKgPerSecond": track.wind_mass_loss_rate_kg_per_second,
        "engulfmentStatus": if engulfed { "inside-expanded-stellar-envelope" } else { "outside-expanded-stellar-envelope" },
        "irradiationStatus": if ratio >= 1000.0 { "extreme-irradiation" } else if ratio >= 10.0 { "elevated-irradiation" } else { "ordinary-irradiation" },
        "orbitalResponse": orbital_response,
        "stellarWindDynamicPressurePa": track.wind_mass_loss_rate_kg_per_second * 4.0e5 / (4.0 * std::f64::consts::PI * semi_major_axis_m.powi(2)),
        "atmosphericEscape": "screening-only-no-atmospheric-mass-is-removed",
        "caveat": "Energy-limited escape requires an atmosphere inventory, absorption radius, heating efficiency and integrated XUV history; this record is an irradiation/wind screen only."
    }))
}

/// Extend the stellar environment screen with an energy-limited upper-bound estimate
/// when the planet record contains a resolved atmosphere inventory.
pub fn assess_planetary_body_environment(track: &StellarTrackSnapshot, planet: &serde_json::Value) -> Result<serde_json::Value, String> {
    let orbit = planet.get("orbital").and_then(|v| v.get("semiMajorAxisM"))
        .or_else(|| planet.get("semiMajorAxisM"))
        .and_then(serde_json::Value::as_f64)
        .ok_or_else(|| "Planet record is missing orbital.semiMajorAxisM.".to_string())?;
    let mut result = assess_planetary_environment(track, orbit)?;
    let mass = planet.get("massKg").and_then(serde_json::Value::as_f64);
    let radius = planet.get("physicalRadiusM").and_then(serde_json::Value::as_f64);
    let atmosphere = planet.get("atmosphere");
    let atmospheric_mass = atmosphere.and_then(|v| v.get("atmosphericMassKg"))
        .and_then(serde_json::Value::as_f64);
    let gas_envelope_mass = atmosphere.and_then(|v| v.get("gasEnvelopeMassKg"))
        .and_then(serde_json::Value::as_f64);
    if let (Some(pm), Some(pr), Some(am)) = (mass, radius, atmospheric_mass) {
        if pm.is_finite() && pm > 0.0 && pr.is_finite() && pr > 0.0 && am.is_finite() && am >= 0.0 {
            let flux = result.get("estimatedXuvFluxWPerM2").and_then(serde_json::Value::as_f64).unwrap_or(0.0);
            let efficiency = 0.15;
            let xuv_radius = 1.1 * pr;
            let rate = efficiency * std::f64::consts::PI * xuv_radius.powi(3) * flux / (G * pm);
            let saturation = atmosphere.and_then(|v| v.get("xuvSaturationDurationSeconds"))
                .and_then(serde_json::Value::as_f64).filter(|v| v.is_finite() && *v > 0.0)
                .unwrap_or(100.0e6 * YEAR);
            let exposed_time = track.age_seconds.min(saturation).max(0.0);
            let potential_loss = (rate * exposed_time).min(am);
            result["atmosphericEscape"] = serde_json::json!({
                "model":"energy-limited-upper-bound-screen",
                "heatingEfficiency":efficiency,
                "xuvAbsorptionRadiusM":xuv_radius,
                "estimatedEscapeRateKgPerSecond":rate,
                "integratedExposureSeconds":exposed_time,
                "potentialMassLossKg":potential_loss,
                "initialAtmosphericMassKg":am,
                "remainingAtmosphericMassAfterScreeningKg":(am-potential_loss).max(0.0),
                "fractionAtRisk":if am>0.0 {potential_loss/am} else {0.0},
                "gasEnvelopeMassKg":gas_envelope_mass,
                "note":"Upper-bound screening only; not applied to the canonical planet mass ledger."
            });
        } else {
            result["atmosphericEscape"] = serde_json::json!("not-evaluated-invalid-atmosphere-inventory");
        }
    } else {
        result["atmosphericEscape"] = serde_json::json!("not-evaluated-atmosphere-inventory-unavailable");
    }
    Ok(result)
}



#[cfg(test)]
mod stellar_historical_radius_tests {
    use super::*;

    #[test]
    fn white_dwarf_track_retains_historical_giant_radius_and_mass() {
        let track = evolve_stellar_track(&StellarTrackInput {
            id: "solar-historical-radius".into(),
            initial_mass_kg: M_SUN,
            age_seconds: 13.0e9 * YEAR,
            metallicity_solar: Some(1.0),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        assert_eq!(track.stage, StellarTrackStage::WhiteDwarf);
        assert!(track.maximum_radius_m > 100.0 * 6.957e8);
        assert!(track.maximum_radius_age_seconds < track.age_seconds);
        assert!(
            track.stellar_mass_at_maximum_radius_kg > track.current_mass_kg,
            "historical giant mass {:.6} M_sun is not above WD mass {:.6} M_sun",
            track.stellar_mass_at_maximum_radius_kg / M_SUN,
            track.current_mass_kg / M_SUN,
        );
        assert!(track.maximum_engulfment_radius_m > 100.0 * 6.957e8);
        assert!(track.maximum_engulfment_age_seconds < track.age_seconds);
        assert!(track.stellar_mass_at_maximum_engulfment_radius_kg > track.current_mass_kg);
    }
}

#[cfg(test)]
mod stellar_luminosity_scale_tests {
    use super::*;

    #[test]
    fn solar_track_luminosity_is_converted_to_watts_exactly_once() {
        let track = evolve_stellar_track(&StellarTrackInput {
            id: "solar-luminosity-scale".into(),
            initial_mass_kg: M_SUN,
            age_seconds: 5.0e9 * YEAR,
            metallicity_solar: Some(1.0),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        let solar_ratio = track.luminosity_w / L_SUN;
        assert!((0.9..=1.1).contains(&solar_ratio), "solar luminosity ratio={solar_ratio}");
        let temperature = track.effective_temperature_k.unwrap();
        assert!((5_500.0..=6_000.0).contains(&temperature),
            "solar effective temperature={temperature}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn input(m: f64, age_gyr: f64) -> StellarTrackInput {
        StellarTrackInput { id: "track-test".into(), initial_mass_kg: m*M_SUN, age_seconds: age_gyr*GYR,
            metallicity_solar: Some(1.0), neutron_star_birth_period_seconds: None, neutron_star_surface_field_tesla: None }
    }
    #[test] fn solar_mass_track_resolves_rgb_clump_agb_and_white_dwarf() {
        let mut i=input(1.0,0.0);
        let (tms, t_bgb) = hpt_main_sequence_timescales_seconds(1.0,1.0);
        let pms = pre_main_sequence_lifetime_seconds(1.0);
        i.age_seconds=pms+t_bgb+0.040*tms;
        assert_eq!(evolve_stellar_track(&i).unwrap().stage,StellarTrackStage::RedGiantBranch);
        i.age_seconds=pms+t_bgb+0.080*tms+0.005*tms;
        assert_eq!(evolve_stellar_track(&i).unwrap().stage,StellarTrackStage::RedClump);
        i.age_seconds=pms+t_bgb+0.080*tms+0.010*tms+0.0005*tms;
        assert_eq!(evolve_stellar_track(&i).unwrap().stage,StellarTrackStage::AsymptoticGiantBranch);
        i.age_seconds=13.0*GYR;
        assert_eq!(evolve_stellar_track(&i).unwrap().stage,StellarTrackStage::WhiteDwarf);
    }
    #[test] fn massive_track_resolves_supergiant_wolf_rayet_and_neutron_star() {
        let mut i=input(15.0,0.0);
        let (tms, t_bgb) = hpt_main_sequence_timescales_seconds(15.0,1.0);
        let pms = pre_main_sequence_lifetime_seconds(15.0);
        let blue = t_bgb - tms;
        i.age_seconds=pms+tms+0.006*blue;
        assert_eq!(evolve_stellar_track(&i).unwrap().stage,StellarTrackStage::BlueSupergiant);
        i.age_seconds=pms+t_bgb+0.018*tms+0.006*tms;
        assert_eq!(evolve_stellar_track(&i).unwrap().stage,StellarTrackStage::WolfRayet);
        i.age_seconds=13.0*GYR;
        assert!(matches!(evolve_stellar_track(&i).unwrap().stage, StellarTrackStage::NeutronStar | StellarTrackStage::Pulsar | StellarTrackStage::Magnetar));
    }
    #[test]
    fn neutron_star_birth_properties_are_generated_deterministically_for_pipeline_defaults() {
        let first = evolve_stellar_track(&input(15.0, 13.0)).unwrap();
        let second = evolve_stellar_track(&input(15.0, 13.0)).unwrap();
        assert!(first.neutron_star_birth_period_seconds.is_some());
        assert!(first.neutron_star_surface_field_tesla.is_some());
        assert_eq!(first.neutron_star_birth_period_seconds, second.neutron_star_birth_period_seconds);
        assert_eq!(first.neutron_star_surface_field_tesla, second.neutron_star_surface_field_tesla);
        assert!((0.010..=0.100).contains(&first.neutron_star_birth_period_seconds.unwrap()));
        assert!((10.0_f64.powf(7.5)..=1.0e10).contains(&first.neutron_star_surface_field_tesla.unwrap()));
    }
    #[test] fn pulsar_and_magnetar_accept_explicit_spin_and_field() {
        let mut i=input(15.0,13.0); i.neutron_star_birth_period_seconds=Some(0.02); i.neutron_star_surface_field_tesla=Some(1.0e10);
        let result=evolve_stellar_track(&i).unwrap();
        assert_eq!(result.stage,StellarTrackStage::Magnetar);
        assert!(result.neutron_star_current_period_seconds.unwrap()>=0.02);
        i.neutron_star_surface_field_tesla=Some(1.0e8);
        assert!(matches!(evolve_stellar_track(&i).unwrap().stage,StellarTrackStage::Pulsar|StellarTrackStage::NeutronStar));
    }

    #[test] fn core_collapse_mass_loss_can_unbind_planetary_orbits() {
        let result = evolve_stellar_track(&input(15.0,13.0)).unwrap();
        let response = stellar_mass_loss_orbit_response(&result);
        assert_eq!(response["regime"], "impulsive-core-collapse");
        assert_eq!(response["bound"], false);
        assert!(response["eccentricity"].as_f64().unwrap() > 1.0);
        assert!(result.pre_collapse_mass_kg.unwrap() > result.current_mass_kg);
    }
    #[test] fn high_mass_collapse_is_explicitly_excluded_not_modelled_as_black_hole() {
        let r=evolve_stellar_track(&input(40.0,13.0)).unwrap();
        assert_eq!(r.stage,StellarTrackStage::CompactRemnantExcluded);
        assert_eq!(r.remnant,StellarTrackRemnant::ExcludedCompactRemnant);
        assert!(r.radius_m.is_none());
    }
    #[test] fn environment_screen_reports_flux_and_engulfment_without_mutating_planet() {
        let mut i=input(1.0,13.0);
        let mut t=evolve_stellar_track(&i).unwrap();
        t.radius_m=Some(2.0*1.495978707e11);
        let r=assess_planetary_environment(&t,1.0*1.495978707e11).unwrap();
        assert_eq!(r["engulfmentStatus"],"inside-expanded-stellar-envelope");
        assert!(r["earthFluxRatio"].as_f64().unwrap()>0.0);
        assert!(r["orbitalResponse"]["semiMajorAxisFactor"].as_f64().unwrap()>1.0);
        i.age_seconds=0.0;
    }
}


#[cfg(test)]
mod natal_kick_orbit_tests {
    use super::*;

    #[test]
    fn neutron_star_kick_is_generated_and_reproducible() {
        let input = StellarTrackInput {
            id: "kick-test-star".into(),
            initial_mass_kg: 15.0 * M_SUN,
            age_seconds: 13.0 * GYR,
            metallicity_solar: Some(1.0),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        };
        let first = evolve_stellar_track(&input).unwrap();
        let second = evolve_stellar_track(&input).unwrap();
        assert_eq!(first.natal_kick_velocity_m_s, second.natal_kick_velocity_m_s);
        let kick = first.natal_kick_velocity_m_s.unwrap();
        assert!(kick.iter().any(|component| component.abs() > 0.0));
        assert!(kick.iter().all(|component| component.is_finite()));
    }

    #[test]
    fn planet_specific_supernova_orbit_response_is_reproducible_and_complete() {
        let track = evolve_stellar_track(&StellarTrackInput {
            id: "kick-orbit-star".into(),
            initial_mass_kg: 15.0 * M_SUN,
            age_seconds: 13.0 * GYR,
            metallicity_solar: Some(1.0),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        let first = stellar_kick_orbit_response(&track, "planet-a", 1.0e12, 0.1, 0.2, 15.0 * M_SUN).unwrap();
        let second = stellar_kick_orbit_response(&track, "planet-a", 1.0e12, 0.1, 0.2, 15.0 * M_SUN).unwrap();
        assert_eq!(first, second);
        assert_eq!(first["regime"], "impulsive-core-collapse-with-3d-natal-kick");
        assert!(first["natalKickVelocityMS"].is_array());
        assert_eq!(first["orbitalPhaseSampling"], "uniform-mean-anomaly");
        assert!(first["trueAnomalyRad"].as_f64().unwrap().is_finite());
        assert!(first["natalKickComponentsInOrbitalFrameMS"].is_array());
        assert!(first["bound"].is_boolean());
        if first["bound"] == true {
            assert!(first["semiMajorAxisM"].as_f64().unwrap().is_finite());
            assert!(first["eccentricity"].as_f64().unwrap() < 1.0);
        } else {
            assert!(first["semiMajorAxisM"].is_null());
        }
    }
}



#[cfg(test)]
mod engulfment_mass_feedback_tests {
    use super::*;

    #[test]
    fn engulfed_mass_is_conserved_through_later_stellar_mass_loss() {
        let mut track = evolve_stellar_track(&StellarTrackInput {
            id: "engulfment-feedback-test".into(),
            initial_mass_kg: M_SUN,
            age_seconds: 13.0 * GYR,
            metallicity_solar: Some(1.0),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        let engulfed = 0.01 * M_SUN;
        let retained = apply_engulfment_mass_to_track(&mut track, engulfed).unwrap();
        assert!(retained > 0.0 && retained <= engulfed);
        let residual = track.initial_mass_kg + track.engulfed_planet_mass_kg
            - track.current_mass_kg - track.mass_lost_kg;
        assert!(residual.abs() <= track.initial_mass_kg * 1.0e-12);
        assert!(track.radius_m.unwrap() > 0.0);
        assert!(track.surface_gravity_m_per_s2.unwrap() > 0.0);
    }

    #[test]
    fn engulfment_before_core_collapse_updates_progenitor_and_remnant_mass_ledgers() {
        let mut track = evolve_stellar_track(&StellarTrackInput {
            id: "neutron-star-engulfment-feedback".into(),
            initial_mass_kg: 15.0 * M_SUN,
            age_seconds: 13.0 * GYR,
            metallicity_solar: Some(1.0),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        assert_eq!(track.remnant, StellarTrackRemnant::NeutronStar);
        let pre_collapse_before = track.pre_collapse_mass_kg.unwrap();
        let event_mass_before = track.stellar_mass_at_maximum_engulfment_radius_kg;
        let remnant_mass_before = track.current_mass_kg;
        let engulfed = 0.02 * M_SUN;
        let retained = apply_engulfment_mass_to_track(&mut track, engulfed).unwrap();
        assert!((track.pre_collapse_mass_kg.unwrap() - pre_collapse_before - engulfed).abs()
            <= pre_collapse_before * 1.0e-12);
        assert!((track.stellar_mass_at_maximum_engulfment_radius_kg - event_mass_before - engulfed).abs()
            <= event_mass_before * 1.0e-12);
        assert!((track.current_mass_kg - remnant_mass_before - retained).abs()
            <= remnant_mass_before * 1.0e-12);
        assert!(track.events.iter().any(|event| event.kind == StellarTrackEventKind::PlanetaryEngulfment));
        let response = stellar_kick_orbit_response(
            &track, "surviving-outer-planet", 1.0e12, 0.05, 0.0, 15.0 * M_SUN,
        ).unwrap();
        assert!((response["preCollapseMassKg"].as_f64().unwrap()
            - (pre_collapse_before + engulfed)).abs() <= pre_collapse_before * 1.0e-12);
        let residual = track.initial_mass_kg + track.engulfed_planet_mass_kg
            - track.current_mass_kg - track.mass_lost_kg;
        assert!(residual.abs() <= track.initial_mass_kg * 1.0e-12);
    }
}


#[cfg(test)]
mod metallicity_dependent_phase_tests {
    use super::*;

    #[test]
    fn helium_flash_transition_depends_on_metallicity() {
        let tms_solar = hpt_main_sequence_lifetime_seconds(2.0, 1.0);
        let tms_metal_rich = hpt_main_sequence_lifetime_seconds(2.0, 3.0);
        let (_, t_bgb_solar) = hpt_main_sequence_timescales_seconds(2.0, 1.0);
        let (_, t_bgb_metal_rich) = hpt_main_sequence_timescales_seconds(2.0, 3.0);
        let age_solar = pre_main_sequence_lifetime_seconds(2.0) + t_bgb_solar + 0.080 * tms_solar + 1.0e-6 * tms_solar;
        let age_metal_rich = pre_main_sequence_lifetime_seconds(2.0) + t_bgb_metal_rich + 0.080 * tms_metal_rich + 1.0e-6 * tms_metal_rich;
        let solar = evolve_stellar_track(&StellarTrackInput {
            id: "he-flash-solar".into(), initial_mass_kg: 2.0 * M_SUN, age_seconds: age_solar,
            metallicity_solar: Some(1.0), neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        let metal_rich = evolve_stellar_track(&StellarTrackInput {
            id: "he-flash-rich".into(), initial_mass_kg: 2.0 * M_SUN, age_seconds: age_metal_rich,
            metallicity_solar: Some(3.0), neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        assert_eq!(solar.stage, StellarTrackStage::HorizontalBranch);
        assert_eq!(metal_rich.stage, StellarTrackStage::RedClump);
    }

    #[test]
    fn first_giant_branch_limit_selects_intermediate_and_high_mass_paths() {
        let intermediate_tms = hpt_main_sequence_lifetime_seconds(12.0, 1.0);
        let high_mass_tms = hpt_main_sequence_lifetime_seconds(14.0, 1.0);
        let (_, intermediate_t_bgb) = hpt_main_sequence_timescales_seconds(12.0, 1.0);
        let (_, high_mass_t_bgb) = hpt_main_sequence_timescales_seconds(14.0, 1.0);
        let intermediate_age = pre_main_sequence_lifetime_seconds(12.0) + intermediate_t_bgb + 0.001 * intermediate_tms;
        let high_mass_age = pre_main_sequence_lifetime_seconds(14.0) + high_mass_tms + 0.001 * (high_mass_t_bgb - high_mass_tms);
        let intermediate = evolve_stellar_track(&StellarTrackInput {
            id: "intermediate-mass".into(), initial_mass_kg: 12.0 * M_SUN, age_seconds: intermediate_age,
            metallicity_solar: Some(1.0), neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        let high_mass = evolve_stellar_track(&StellarTrackInput {
            id: "high-mass".into(), initial_mass_kg: 14.0 * M_SUN, age_seconds: high_mass_age,
            metallicity_solar: Some(1.0), neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        assert_eq!(intermediate.stage, StellarTrackStage::RedGiantBranch);
        assert_eq!(high_mass.stage, StellarTrackStage::BlueSupergiant);
    }
}



#[cfg(test)]
mod hpt_lifetime_calibration_tests {
    use super::*;

    #[test]
    fn solar_and_two_solar_mass_lifetimes_match_hpt_reference_scale() {
        let solar_gyr = hpt_main_sequence_lifetime_seconds(1.0, 1.0) / GYR;
        let two_solar_gyr = hpt_main_sequence_lifetime_seconds(2.0, 1.0) / GYR;
        assert!((10.8..=11.2).contains(&solar_gyr), "1 Msun lifetime={solar_gyr} Gyr");
        assert!((1.10..=1.23).contains(&two_solar_gyr), "2 Msun lifetime={two_solar_gyr} Gyr");
    }

    #[test]
    fn hpt_lifetime_responds_to_metallicity_and_mass() {
        let low_z = hpt_main_sequence_lifetime_seconds(1.0, 0.1);
        let solar_z = hpt_main_sequence_lifetime_seconds(1.0, 1.0);
        let high_z = hpt_main_sequence_lifetime_seconds(1.0, 3.0);
        let massive = hpt_main_sequence_lifetime_seconds(10.0, 1.0);
        assert!(low_z < solar_z && solar_z < high_z);
        assert!(massive < solar_z);
    }
}


#[cfg(test)]
mod tout_zams_calibration_tests {
    use super::*;

    #[test]
    fn solar_zams_values_match_tout_1996_reference_fit() {
        let (luminosity, radius) = tout_zams_luminosity_radius(1.0, 1.0);
        assert!((0.69..=0.71).contains(&luminosity), "ZAMS L={luminosity} Lsun");
        assert!((0.88..=0.90).contains(&radius), "ZAMS R={radius} Rsun");
    }

    #[test]
    fn massive_zams_fit_avoids_old_linear_luminosity_overestimate() {
        let (luminosity, radius) = tout_zams_luminosity_radius(40.0, 1.0);
        assert!((2.0e5..=2.6e5).contains(&luminosity), "40 Msun ZAMS L={luminosity} Lsun");
        assert!((8.5..=10.0).contains(&radius), "40 Msun ZAMS R={radius} Rsun");
    }

    #[test]
    fn main_sequence_luminosity_interpolates_from_zams_to_tms() {
        let (zams_luminosity, _) = tout_zams_luminosity_radius(1.0, 1.0);
        let early = evolve_stellar_track(&StellarTrackInput {
            id: "zams-anchor".into(), initial_mass_kg: M_SUN,
            age_seconds: pre_main_sequence_lifetime_seconds(1.0),
            metallicity_solar: Some(1.0), neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        let late = evolve_stellar_track(&StellarTrackInput {
            id: "tms-anchor".into(), initial_mass_kg: M_SUN,
            age_seconds: pre_main_sequence_lifetime_seconds(1.0)
                + hpt_main_sequence_lifetime_seconds(1.0, 1.0) * 0.999999,
            metallicity_solar: Some(1.0), neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        assert!((early.luminosity_w / L_SUN - zams_luminosity).abs() < 1.0e-9);
        assert!(late.luminosity_w > early.luminosity_w);
    }
}


#[cfg(test)]
mod carbon_ignition_boundary_tests {
    use super::*;

    #[test]
    fn seven_to_eight_solar_mass_progenitors_follow_core_collapse_branch() {
        let result = evolve_stellar_track(&StellarTrackInput {
            id: "carbon-ignition-boundary".into(),
            initial_mass_kg: 7.5 * M_SUN,
            age_seconds: 13.0 * GYR,
            metallicity_solar: Some(1.0),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        assert!(matches!(result.remnant,
            StellarTrackRemnant::NeutronStar | StellarTrackRemnant::ExcludedCompactRemnant));
    }
}


#[cfg(test)]
mod pre_main_sequence_tests {
    use super::*;

    fn input(mass_solar: f64, age_seconds: f64) -> StellarTrackInput {
        StellarTrackInput {
            id: format!("pms-{mass_solar}"),
            initial_mass_kg: mass_solar * M_SUN,
            age_seconds,
            metallicity_solar: Some(1.0),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }
    }

    #[test]
    fn solar_mass_star_contracts_before_zero_age_main_sequence() {
        let pms_duration = pre_main_sequence_lifetime_seconds(1.0);
        let young = evolve_stellar_track(&input(1.0, 0.5 * pms_duration)).unwrap();
        let zams = evolve_stellar_track(&input(1.0, pms_duration)).unwrap();
        assert_eq!(young.stage, StellarTrackStage::PreMainSequence);
        assert_eq!(zams.stage, StellarTrackStage::MainSequence);
        assert!(young.radius_m.unwrap() > zams.radius_m.unwrap());
        assert!(young.luminosity_w > zams.luminosity_w);
        assert_eq!(young.zero_age_main_sequence_age_seconds, pms_duration);
    }

    #[test]
    fn pre_main_sequence_duration_scales_down_for_massive_stars() {
        assert!(pre_main_sequence_lifetime_seconds(0.2)
            > pre_main_sequence_lifetime_seconds(1.0));
        assert!(pre_main_sequence_lifetime_seconds(10.0)
            < pre_main_sequence_lifetime_seconds(1.0));
    }

    #[test]
    fn post_main_sequence_does_not_begin_before_full_ms_lifetime() {
        let pms = pre_main_sequence_lifetime_seconds(1.0);
        let tms = hpt_main_sequence_lifetime_seconds(1.0, 1.0);
        let late_ms = evolve_stellar_track(&input(1.0, pms + 0.99 * tms)).unwrap();
        let post_ms = evolve_stellar_track(&input(1.0, pms + tms + 1.0)).unwrap();
        assert_eq!(late_ms.stage, StellarTrackStage::MainSequence);
        assert_ne!(post_ms.stage, StellarTrackStage::MainSequence);
    }
}

#[cfg(test)]
mod main_sequence_wind_tests {
    use super::*;

    fn track(mass: f64, metallicity: f64, age_fraction: f64) -> StellarTrackSnapshot {
        let t_ms = hpt_main_sequence_lifetime_seconds(mass, metallicity);
        evolve_stellar_track(&StellarTrackInput {
            id: format!("ms-wind-{mass}-{metallicity}"),
            initial_mass_kg: mass * M_SUN,
            age_seconds: t_ms * age_fraction,
            metallicity_solar: Some(metallicity),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap()
    }

    #[test]
    fn massive_main_sequence_stars_lose_mass_through_vink_winds() {
        let star = track(40.0, 1.0, 0.5);
        assert!(star.current_mass_kg < 40.0 * M_SUN);
        assert!(star.wind_mass_loss_rate_kg_per_second > 0.0);
        assert!(star.wind_regime.contains("vink"));
    }

    #[test]
    fn low_mass_main_sequence_winds_remain_small_but_are_integrated() {
        let star = track(1.0, 1.0, 0.5);
        assert!(star.current_mass_kg < M_SUN);
        assert!(star.current_mass_kg > 0.999 * M_SUN);
        assert!(star.wind_mass_loss_rate_kg_per_second > 0.0);
    }

    #[test]
    fn lower_metallicity_reduces_ob_star_wind_mass_loss() {
        let low_z = track(40.0, 0.1, 1.0);
        let solar_z = track(40.0, 1.0, 1.0);
        assert!(low_z.current_mass_kg > solar_z.current_mass_kg);
    }
}


#[cfg(test)]
mod post_ms_wind_calibration_tests {
    use super::*;

    fn phase(stage: StellarTrackStage, duration_years: f64, radius_factor: f64, luminosity_factor: f64) -> Phase {
        Phase {
            stage,
            start: 0.0,
            end: duration_years * YEAR,
            radius_factor,
            luminosity_factor,
            mass_loss_fraction: 0.0,
        }
    }

    #[test]
    fn rgb_reimers_and_agb_blocker_budgets_are_integrated_from_track_properties() {
        let rgb = phase(StellarTrackStage::RedGiantBranch, 0.08 * 9.3e9, 100.0, 220.0);
        let rgb_loss = integrate_post_ms_phase_wind_loss_solar(&rgb, 1.0, 1.0, 1.0, 1.0);
        assert!(rgb_loss > 0.20 && rgb_loss < 0.40);

        let agb = phase(StellarTrackStage::AsymptoticGiantBranch, 0.001 * 9.3e9, 180.0, 1200.0);
        let agb_loss = integrate_post_ms_phase_wind_loss_solar(
            &agb, (1.0 - rgb_loss).max(0.01), 1.0, 1.0, 1.0,
        );
        assert!(agb_loss > 0.02 && agb_loss < 0.20);
    }

    #[test]
    fn phase_specific_wind_rates_follow_their_calibrated_scalings() {
        let rgb = post_ms_wind_rate_msun_per_year(
            StellarTrackStage::RedGiantBranch, 1.0, 100.0, 100.0, 4000.0, 1.0,
        );
        let expected_reimers = 4.0e-13 * 0.1 * 100.0 * 100.0;
        assert!((rgb / expected_reimers - 1.0).abs() < 1.0e-12);
        let subgiant = post_ms_wind_rate_msun_per_year(
            StellarTrackStage::Subgiant, 1.0, 100.0, 100.0, 4000.0, 1.0,
        );
        assert!((subgiant / rgb - 0.05).abs() < 1.0e-12);

        let agb = post_ms_wind_rate_msun_per_year(
            StellarTrackStage::AsymptoticGiantBranch, 1.0, 1200.0, 180.0, 3500.0, 1.0,
        );
        let expected_blocker = 4.83e-9 * 0.2 * 1200.0_f64.powf(2.7)
            * (4.0e-13 * 1200.0 * 180.0);
        assert!((agb / expected_blocker - 1.0).abs() < 1.0e-12);

        let wr_low_z = post_ms_wind_rate_msun_per_year(
            StellarTrackStage::WolfRayet, 10.0, 1.0e5, 2.0, 50_000.0, 0.5,
        );
        let wr_high_z = post_ms_wind_rate_msun_per_year(
            StellarTrackStage::WolfRayet, 10.0, 1.0e5, 2.0, 50_000.0, 2.0,
        );
        assert!(wr_high_z > wr_low_z);
    }

    #[test]
    fn arbitrary_age_snapshots_report_the_calibrated_rgb_and_agb_winds() {
        let mass = 1.0;
        let (t_ms, t_bgb) = hpt_main_sequence_timescales_seconds(mass, 1.0);
        let t_pms = pre_main_sequence_lifetime_seconds(mass);
        let subgiant = (t_bgb - t_ms).max(0.0);
        let rgb_duration = 0.080 * t_ms;
        let helium_duration = 0.010 * t_ms;
        let rgb = evolve_stellar_track(&StellarTrackInput {
            id: "solar-rgb-wind-calibration".into(),
            initial_mass_kg: M_SUN,
            age_seconds: t_pms + t_ms + subgiant + 0.5 * rgb_duration,
            metallicity_solar: Some(1.0),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        assert_eq!(rgb.stage, StellarTrackStage::RedGiantBranch);
        assert!(rgb.wind_mass_loss_rate_kg_per_second > 0.0);
        assert!(rgb.mass_lost_kg > 0.05 * M_SUN);

        let agb = evolve_stellar_track(&StellarTrackInput {
            id: "solar-agb-wind-calibration".into(),
            initial_mass_kg: M_SUN,
            age_seconds: t_pms + t_ms + subgiant + rgb_duration
                + helium_duration + 0.0005 * t_ms,
            metallicity_solar: Some(1.0),
            neutron_star_birth_period_seconds: None,
            neutron_star_surface_field_tesla: None,
        }).unwrap();
        assert_eq!(agb.stage, StellarTrackStage::AsymptoticGiantBranch);
        assert!(agb.wind_mass_loss_rate_kg_per_second > 0.0);
        assert_eq!(agb.wind_regime, "dust-driven-superwind");
        assert!(agb.mass_lost_kg > rgb.mass_lost_kg);
    }
}

#[cfg(test)]
mod adiabatic_orbit_epoch_tests {
    use super::*;

    #[test]
    fn white_dwarf_orbit_expansion_uses_mass_at_planetary_formation_epoch() {
        let track = evolve_stellar_track(&StellarTrackInput {
            id: "wd-orbit-epoch".into(), initial_mass_kg: M_SUN,
            age_seconds: 13.0 * GYR, metallicity_solar: Some(1.0),
            neutron_star_birth_period_seconds: None, neutron_star_surface_field_tesla: None,
        }).unwrap();
        let response = stellar_kick_orbit_response(
            &track, "planet-a", 1.0e11, 0.1, 0.0, M_SUN,
        ).unwrap();
        let expected = M_SUN / track.current_mass_kg;
        assert_eq!(response["regime"], "adiabatic-stellar-wind");
        assert!((response["semiMajorAxisFactor"].as_f64().unwrap() - expected).abs() < 1.0e-12);
        assert_eq!(response["eccentricity"], 0.1);
        assert_eq!(response["bound"], true);
    }
}

