use serde::{Deserialize, Serialize};
use wasm_bindgen::prelude::*;

pub const ASTR_ABI_VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
pub struct EffectSettings {
    pub starfield_enabled: bool,
    pub starfield_density: f32,
    pub starfield_brightness: f32,
    pub exposure: f32,
}

impl Default for EffectSettings {
    fn default() -> Self {
        Self { starfield_enabled: true, starfield_density: 1.0, starfield_brightness: 0.8, exposure: 1.0 }
    }
}

impl EffectSettings {
    pub fn normalized(mut self) -> Self {
        self.starfield_density = finite_clamp(self.starfield_density, 0.0, 4.0, 1.0);
        self.starfield_brightness = finite_clamp(self.starfield_brightness, 0.0, 3.0, 0.8);
        self.exposure = finite_clamp(self.exposure, 0.05, 8.0, 1.0);
        self
    }
}

fn finite_clamp(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() { value.clamp(min, max) } else { fallback }
}

#[wasm_bindgen]
pub fn abi_version() -> u32 { ASTR_ABI_VERSION }

#[wasm_bindgen]
pub fn default_effect_settings() -> JsValue {
    serde_wasm_bindgen::to_value(&EffectSettings::default()).expect("default settings serialization")
}

#[wasm_bindgen]
pub fn normalize_effect_settings(settings: JsValue) -> Result<JsValue, JsValue> {
    let parsed: EffectSettings = serde_wasm_bindgen::from_value(settings)
        .map_err(|error| JsValue::from_str(&format!("Invalid ASTR effect settings: {error}")))?;
    serde_wasm_bindgen::to_value(&parsed.normalized())
        .map_err(|error| JsValue::from_str(&format!("Could not serialize ASTR effect settings: {error}")))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn settings_are_clamped_and_non_finite_values_use_defaults() {
        let settings = EffectSettings { starfield_enabled: true, starfield_density: f32::INFINITY, starfield_brightness: 9.0, exposure: -1.0 }.normalized();
        assert_eq!(settings.starfield_density, 1.0);
        assert_eq!(settings.starfield_brightness, 3.0);
        assert_eq!(settings.exposure, 0.05);
    }
}
