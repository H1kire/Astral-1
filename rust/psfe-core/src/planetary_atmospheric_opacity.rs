use crate::planetary_atmosphere::AtmosphericConstituent;
use serde::{Deserialize, Serialize};

/// Effective broadband mass-extinction coefficients for a game-ready grey model.
/// These are tunable model parameters, not laboratory spectroscopic cross-sections.
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct ConstituentGreyOpacity {
    pub shortwave_m2_per_kg: f64,
    pub longwave_m2_per_kg: f64,
}

impl AtmosphericConstituent {
    /// Provisional effective coefficients in m²/kg. They encode broad relative
    /// behaviour only; production calibration should replace them with data
    /// appropriate to the stellar spectrum, pressure and temperature.
    pub fn provisional_grey_opacity(self) -> ConstituentGreyOpacity {
        let (shortwave, longwave) = match self {
            Self::Hydrogen => (1.0e-4, 2.0e-4),
            Self::Helium => (1.0e-5, 1.0e-5),
            Self::WaterVapour => (2.0e-2, 1.0e-1),
            Self::CarbonDioxide => (5.0e-3, 8.0e-2),
            Self::Nitrogen => (2.0e-5, 2.0e-5),
            Self::Oxygen => (5.0e-5, 2.0e-4),
            Self::CarbonMonoxide => (1.0e-3, 2.0e-2),
            Self::Methane => (1.0e-2, 5.0e-2),
            Self::Ammonia => (1.0e-2, 7.0e-2),
            Self::SulfurDioxide => (2.0e-2, 8.0e-2),
            Self::Argon => (1.0e-5, 1.0e-5),
            Self::Neon => (1.0e-5, 1.0e-5),
            Self::Ozone => (1.0e-1, 2.0e-2),
            Self::HydrogenSulfide => (1.0e-2, 6.0e-2),
            Self::OrganicHazes => (2.0e-1, 5.0e-1),
            Self::MineralAerosols => (5.0e-1, 5.0e-2),
        };
        ConstituentGreyOpacity {
            shortwave_m2_per_kg: shortwave,
            longwave_m2_per_kg: longwave,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompositionOpacityLayerInput {
    pub id: String,
    pub top_pressure_pa: f64,
    pub bottom_pressure_pa: f64,
    pub gravity_m_s2: f64,
    pub composition: Vec<crate::planetary_atmosphere::AtmosphericConstituentFraction>,
    /// Condensed cloud/aerosol mass fraction relative to this layer's total mass.
    pub cloud_condensate_mass_fraction: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompositionOpacityInput {
    pub body_id: String,
    /// Optional multiplier for the provisional shortwave coefficients.
    pub shortwave_opacity_scale: f64,
    /// Optional multiplier for the provisional longwave coefficients.
    pub longwave_opacity_scale: f64,
    /// Cloud effective mass-extinction coefficient, m²/kg of condensate.
    pub cloud_shortwave_opacity_m2_per_kg: f64,
    pub cloud_longwave_opacity_m2_per_kg: f64,
    /// Layers ordered from top to bottom.
    pub layers: Vec<CompositionOpacityLayerInput>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SpeciesOpacityContribution {
    pub constituent: AtmosphericConstituent,
    pub mass_fraction: f64,
    pub shortwave_mass_opacity_m2_per_kg: f64,
    pub longwave_mass_opacity_m2_per_kg: f64,
    pub shortwave_optical_depth: f64,
    pub longwave_optical_depth: f64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompositionOpacityLayerSnapshot {
    pub id: String,
    pub atmospheric_column_mass_kg_m2: f64,
    pub gas_shortwave_optical_depth: f64,
    pub gas_longwave_optical_depth: f64,
    pub cloud_shortwave_optical_depth: f64,
    pub cloud_longwave_optical_depth: f64,
    pub total_shortwave_optical_depth: f64,
    pub total_longwave_optical_depth: f64,
    pub species_contributions: Vec<SpeciesOpacityContribution>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct CompositionOpacitySnapshot {
    pub body_id: String,
    pub layers: Vec<CompositionOpacityLayerSnapshot>,
    pub caveats: Vec<String>,
}

fn positive(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value <= 0.0 {
        return Err(format!("{name} must be finite and positive."));
    }
    Ok(())
}

fn nonnegative(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || value < 0.0 {
        return Err(format!("{name} must be finite and non-negative."));
    }
    Ok(())
}

fn fraction(value: f64, name: &str) -> Result<(), String> {
    if !value.is_finite() || !(0.0..=1.0).contains(&value) {
        return Err(format!("{name} must be between 0 and 1."));
    }
    Ok(())
}

/// Derive grey optical depths from layer pressure mass, gravity and composition.
/// The pressure-coordinate column mass is Δp/g; each species contributes in
/// proportion to its mass fraction and its provisional broadband coefficient.
pub fn derive_atmospheric_composition_opacity(
    input: &CompositionOpacityInput,
) -> Result<CompositionOpacitySnapshot, String> {
    if input.body_id.trim().is_empty() {
        return Err("bodyId must not be empty.".into());
    }
    positive(input.shortwave_opacity_scale, "shortwaveOpacityScale")?;
    positive(input.longwave_opacity_scale, "longwaveOpacityScale")?;
    nonnegative(input.cloud_shortwave_opacity_m2_per_kg, "cloudShortwaveOpacityM2PerKg")?;
    nonnegative(input.cloud_longwave_opacity_m2_per_kg, "cloudLongwaveOpacityM2PerKg")?;
    if input.layers.is_empty() {
        return Err("At least one composition-opacity layer is required.".into());
    }

    let mut ids = std::collections::BTreeSet::new();
    let mut previous_bottom_pressure: Option<f64> = None;
    let mut output = Vec::with_capacity(input.layers.len());
    for layer in &input.layers {
        if layer.id.trim().is_empty() || !ids.insert(layer.id.clone()) {
            return Err("Opacity layer IDs must be non-empty and unique.".into());
        }
        positive(layer.top_pressure_pa, "topPressurePa")?;
        positive(layer.bottom_pressure_pa, "bottomPressurePa")?;
        positive(layer.gravity_m_s2, "gravityMS2")?;
        if layer.bottom_pressure_pa <= layer.top_pressure_pa {
            return Err("Each opacity layer bottom pressure must exceed its top pressure.".into());
        }
        if let Some(previous_bottom) = previous_bottom_pressure {
            if (layer.top_pressure_pa - previous_bottom).abs()
                > 1.0e-5 * previous_bottom.max(1.0)
            {
                return Err("Opacity layers must be contiguous and ordered from top to bottom.".into());
            }
        }
        previous_bottom_pressure = Some(layer.bottom_pressure_pa);
        fraction(layer.cloud_condensate_mass_fraction, "cloudCondensateMassFraction")?;
        if layer.composition.is_empty() {
            return Err("Opacity layer composition must not be empty.".into());
        }

        let mut seen = std::collections::BTreeSet::new();
        let mut fraction_sum = 0.0;
        for item in &layer.composition {
            if !seen.insert(item.constituent) {
                return Err("Opacity layer contains duplicate atmospheric constituents.".into());
            }
            fraction(item.mass_fraction, "constituentMassFraction")?;
            fraction_sum += item.mass_fraction;
        }
        if (fraction_sum - 1.0).abs() > 1.0e-6 {
            return Err("Atmospheric constituent mass fractions must sum to one.".into());
        }

        let column_mass = (layer.bottom_pressure_pa - layer.top_pressure_pa) / layer.gravity_m_s2;
        let mut gas_shortwave = 0.0;
        let mut gas_longwave = 0.0;
        let mut contributions = Vec::with_capacity(layer.composition.len());
        for item in &layer.composition {
            let coefficients = item.constituent.provisional_grey_opacity();
            let sw_tau = column_mass
                * item.mass_fraction
                * coefficients.shortwave_m2_per_kg
                * input.shortwave_opacity_scale;
            let lw_tau = column_mass
                * item.mass_fraction
                * coefficients.longwave_m2_per_kg
                * input.longwave_opacity_scale;
            gas_shortwave += sw_tau;
            gas_longwave += lw_tau;
            contributions.push(SpeciesOpacityContribution {
                constituent: item.constituent,
                mass_fraction: item.mass_fraction,
                shortwave_mass_opacity_m2_per_kg: coefficients.shortwave_m2_per_kg
                    * input.shortwave_opacity_scale,
                longwave_mass_opacity_m2_per_kg: coefficients.longwave_m2_per_kg
                    * input.longwave_opacity_scale,
                shortwave_optical_depth: sw_tau,
                longwave_optical_depth: lw_tau,
            });
        }
        let cloud_column_mass = column_mass * layer.cloud_condensate_mass_fraction;
        let cloud_shortwave = cloud_column_mass * input.cloud_shortwave_opacity_m2_per_kg;
        let cloud_longwave = cloud_column_mass * input.cloud_longwave_opacity_m2_per_kg;
        output.push(CompositionOpacityLayerSnapshot {
            id: layer.id.clone(),
            atmospheric_column_mass_kg_m2: column_mass,
            gas_shortwave_optical_depth: gas_shortwave,
            gas_longwave_optical_depth: gas_longwave,
            cloud_shortwave_optical_depth: cloud_shortwave,
            cloud_longwave_optical_depth: cloud_longwave,
            total_shortwave_optical_depth: gas_shortwave + cloud_shortwave,
            total_longwave_optical_depth: gas_longwave + cloud_longwave,
            species_contributions: contributions,
        });
    }

    Ok(CompositionOpacitySnapshot {
        body_id: input.body_id.clone(),
        layers: output,
        caveats: vec![
            "Species coefficients are provisional grey broadband game parameters, not measured spectroscopic cross-sections or line-by-line opacity tables.".into(),
            "Opacity depends on pressure-column mass Δp/g and mass fractions; pressure broadening, temperature dependence, spectral windows and stellar-spectrum weighting are not resolved.".into(),
            "Cloud opacity uses caller-supplied effective coefficients and bulk condensate mass fraction; particle-size distributions, shape, refractive index and multiple scattering are omitted.".into(),
            "The output optical depths can be passed to the grey radiative-transfer model; this module does not itself evolve temperatures or solve radiative-convective equilibrium.".into(),
        ],
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planetary_atmosphere::{AtmosphericConstituent, AtmosphericConstituentFraction};

    fn layer(id: &str, top: f64, bottom: f64, species: AtmosphericConstituent) -> CompositionOpacityLayerInput {
        CompositionOpacityLayerInput {
            id: id.into(),
            top_pressure_pa: top,
            bottom_pressure_pa: bottom,
            gravity_m_s2: 9.81,
            composition: vec![AtmosphericConstituentFraction {
                constituent: species,
                mass_fraction: 1.0,
            }],
            cloud_condensate_mass_fraction: 0.0,
        }
    }

    fn sample() -> CompositionOpacityInput {
        CompositionOpacityInput {
            body_id: "opacity-world".into(),
            shortwave_opacity_scale: 1.0,
            longwave_opacity_scale: 1.0,
            cloud_shortwave_opacity_m2_per_kg: 5.0,
            cloud_longwave_opacity_m2_per_kg: 10.0,
            layers: vec![
                layer("upper", 100.0, 10_000.0, AtmosphericConstituent::Nitrogen),
                layer("lower", 10_000.0, 100_000.0, AtmosphericConstituent::CarbonDioxide),
            ],
        }
    }

    #[test]
    fn column_mass_comes_from_pressure_thickness_and_gravity() {
        let result = derive_atmospheric_composition_opacity(&sample()).unwrap();
        let expected = (10_000.0 - 100.0) / 9.81;
        assert!((result.layers[0].atmospheric_column_mass_kg_m2 - expected).abs() < 1.0e-10);
    }

    #[test]
    fn greenhouse_species_have_more_longwave_opacity_than_inert_nitrogen() {
        let result = derive_atmospheric_composition_opacity(&sample()).unwrap();
        let nitrogen = result.layers[0].total_longwave_optical_depth;
        let carbon_dioxide = result.layers[1].total_longwave_optical_depth;
        assert!(carbon_dioxide > nitrogen);
    }

    #[test]
    fn cloud_condensate_adds_optical_depth() {
        let mut input = sample();
        let clear = derive_atmospheric_composition_opacity(&input).unwrap();
        input.layers[0].cloud_condensate_mass_fraction = 0.01;
        let cloudy = derive_atmospheric_composition_opacity(&input).unwrap();
        assert!(cloudy.layers[0].total_shortwave_optical_depth
            > clear.layers[0].total_shortwave_optical_depth);
        assert!(cloudy.layers[0].total_longwave_optical_depth
            > clear.layers[0].total_longwave_optical_depth);
    }

    #[test]
    fn opacity_scales_are_applied_linearly() {
        let mut input = sample();
        let base = derive_atmospheric_composition_opacity(&input).unwrap();
        input.shortwave_opacity_scale = 2.0;
        input.longwave_opacity_scale = 3.0;
        let scaled = derive_atmospheric_composition_opacity(&input).unwrap();
        assert!((scaled.layers[1].gas_shortwave_optical_depth
            - 2.0 * base.layers[1].gas_shortwave_optical_depth).abs() < 1.0e-12);
        assert!((scaled.layers[1].gas_longwave_optical_depth
            - 3.0 * base.layers[1].gas_longwave_optical_depth).abs() < 1.0e-12);
    }

    #[test]
    fn rejects_bad_fractions_duplicate_species_and_wrong_order() {
        let mut input = sample();
        input.layers[0].composition[0].mass_fraction = 0.8;
        assert!(derive_atmospheric_composition_opacity(&input).is_err());
        let mut input = sample();
        let duplicate_species = input.layers[0].composition[0].clone();
        input.layers[0].composition.push(duplicate_species);
        assert!(derive_atmospheric_composition_opacity(&input).is_err());
        let mut input = sample();
        input.layers.swap(0, 1);
        assert!(derive_atmospheric_composition_opacity(&input).is_err());
    }
}
