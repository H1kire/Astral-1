//! Versioned deterministic random-number primitives shared by PSFE modules.
//!
//! Changing this algorithm changes generated systems and therefore requires a
//! new algorithm identifier plus updated reference fixtures.

use std::f64::consts::PI;

/// Stable identifier persisted in generation metadata and parity fixtures.
pub const RNG_ALGORITHM_ID: &str = "splitmix64-fnv1a64-box-muller-v1";

/// SplitMix64 stream with a fixed, platform-independent integer transition.
#[derive(Debug, Clone)]
pub struct SplitMix64 {
    state: u64,
}

fn hash_seed_bytes(bytes: &[u8]) -> u64 {
    let mut hash = 0xcbf29ce484222325_u64;
    for byte in bytes {
        hash ^= *byte as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

impl SplitMix64 {
    pub fn new(seed: u64) -> Self {
        Self { state: seed }
    }

    /// Derive a stable 64-bit seed from UTF-8 bytes using FNV-1a.
    /// This is a deterministic namespace hash, not a cryptographic hash.
    pub fn from_text_seed(seed: &str) -> Self {
        Self::new(hash_seed_bytes(seed.as_bytes()))
    }

    /// Create an independent deterministic stream for one pipeline subsystem.
    /// Domain separation prevents adding draws in one stage from shifting
    /// random sequences used by unrelated stages.
    pub fn for_stream(master_seed: &str, stream_id: &str) -> Self {
        let mut bytes = Vec::with_capacity(master_seed.len() + stream_id.len() + 1);
        bytes.extend_from_slice(master_seed.as_bytes());
        bytes.push(0xff);
        bytes.extend_from_slice(stream_id.as_bytes());
        Self::new(hash_seed_bytes(&bytes))
    }

    pub fn next_u64(&mut self) -> u64 {
        self.state = self.state.wrapping_add(0x9E3779B97F4A7C15);
        let mut value = self.state;
        value = (value ^ (value >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
        value = (value ^ (value >> 27)).wrapping_mul(0x94D049BB133111EB);
        value ^ (value >> 31)
    }

    /// Uniform variate strictly inside (0, 1), suitable for inverse CDFs.
    pub fn uniform_open01(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64 + 0.5) / ((1_u64 << 53) as f64)
    }

    /// Standard normal variate using the fixed Box-Muller cosine branch.
    pub fn normal_standard(&mut self) -> f64 {
        let first = self.uniform_open01();
        let second = self.uniform_open01();
        (-2.0 * first.ln()).sqrt() * (2.0 * PI * second).cos()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn splitmix64_matches_versioned_golden_vector() {
        let mut rng = SplitMix64::new(0);
        assert_eq!(rng.next_u64(), 16_294_208_416_658_607_535);
        assert_eq!(rng.next_u64(), 7_960_286_522_194_355_700);
        assert_eq!(rng.next_u64(), 487_617_019_471_545_679);
        assert_eq!(rng.next_u64(), 17_909_611_376_780_542_444);
    }

    #[test]
    fn text_seed_is_stable_and_order_sensitive() {
        let mut first = SplitMix64::from_text_seed("psfe-seed-alpha");
        let mut second = SplitMix64::from_text_seed("psfe-seed-alpha");
        let mut different = SplitMix64::from_text_seed("psfe-seed-beta");
        assert_eq!(first.next_u64(), second.next_u64());
        assert_ne!(first.next_u64(), different.next_u64());
    }

    #[test]
    fn subsystem_streams_are_repeatable_and_domain_separated() {
        let mut first = SplitMix64::for_stream("system-seed", "dust-growth");
        let mut repeated = SplitMix64::for_stream("system-seed", "dust-growth");
        let mut other_stage = SplitMix64::for_stream("system-seed", "planetary-accretion");
        assert_eq!(first.next_u64(), repeated.next_u64());
        assert_ne!(first.next_u64(), other_stage.next_u64());
    }

    #[test]
    fn variates_stay_finite_and_uniform_is_open_interval() {
        let mut rng = SplitMix64::new(0xA57A_1A1);
        for _ in 0..10_000 {
            let uniform = rng.uniform_open01();
            let normal = rng.normal_standard();
            assert!(uniform > 0.0 && uniform < 1.0);
            assert!(normal.is_finite());
        }
    }
}
