//! Client-side PSFE core. Native builds support validation; the optional
//! `wasm` feature exposes a JSON boundary for browser Web Workers.

pub mod cluster;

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
}
