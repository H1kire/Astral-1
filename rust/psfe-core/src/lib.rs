//! Client-side PSFE core. Native builds support validation; the optional
//! `wasm` feature exposes a JSON boundary for browser Web Workers.

pub mod cluster;
pub mod small_bodies;

#[cfg(feature = "wasm")]
mod wasm_api {
    use wasm_bindgen::prelude::*;

    /// Generate deterministic stellar-cluster initial conditions from JSON.
    /// This function runs inside the caller's WebAssembly instance; it makes
    /// no network requests and has no server dependency.
    #[wasm_bindgen]
    pub fn generate_cluster_json(config_json: &str) -> Result<String, JsValue> {
        let config: crate::cluster::ClusterConfig = serde_json::from_str(config_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid cluster config: {error}")))?;
        let cluster = crate::cluster::generate_cluster(&config)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&cluster)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize cluster: {error}")))
    }

    /// Build mass-conserving statistical asteroid/comet reservoirs from JSON.
    #[wasm_bindgen]
    pub fn build_small_body_reservoirs_json(input_json: &str) -> Result<String, JsValue> {
        let input: crate::small_bodies::ReservoirInput = serde_json::from_str(input_json)
            .map_err(|error| JsValue::from_str(&format!("Invalid small-body input: {error}")))?;
        let result = crate::small_bodies::build_reservoirs(&input)
            .map_err(|error| JsValue::from_str(&error))?;
        serde_json::to_string(&result)
            .map_err(|error| JsValue::from_str(&format!("Could not serialize small-body reservoirs: {error}")))
    }
}
