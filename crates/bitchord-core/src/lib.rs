//! Pure Rust core engine for BitChord Desktop.
//!
//! Strictly isolated from GUI, DOM, and OS windowing crates (`tauri`, `window-vibrancy`, `windows`).

pub mod addons;
pub mod apple_music;
pub mod audio;
pub mod discord;
pub mod engine;
pub mod error;
pub mod innertube;
pub mod listen_together;
pub mod local_library;
pub mod lyrics;
pub mod models;
pub mod palette;
pub mod spotify;
pub mod storage;

pub use engine::{AddonFallbackReason, EngineEvent, PlaybackNotice, PlayerEngine};
pub use error::{CoreError, CoreResult};

/// Crate version exposed for CLI/UI diagnostics.
pub const CORE_VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::addons::{normalize_base_url, parse_lenient_flag};
    use crate::audio::{AudioRingBuffer, CrossfadeConfig};
    use crate::models::{AddonCapabilityFlags, AddonConfig};
    use crate::storage::Database;

    #[test]
    fn test_normalize_base_url() {
        assert_eq!(
            normalize_base_url("https://addon.example.com/manifest.json").unwrap(),
            "https://addon.example.com"
        );
        assert_eq!(
            normalize_base_url("https://addon.example.com/secret-token/MANIFEST.JSON/").unwrap(),
            "https://addon.example.com/secret-token"
        );
        assert_eq!(
            normalize_base_url("https://addon.example.com/p/abc/").unwrap(),
            "https://addon.example.com/p/abc"
        );
        assert!(normalize_base_url("ftp://addon.example.com/manifest.json").is_err());
    }

    #[test]
    fn test_lenient_capability_flags() {
        assert!(parse_lenient_flag(Some(&json!(true)), false));
        assert!(!parse_lenient_flag(Some(&json!(false)), true));
        assert!(parse_lenient_flag(Some(&json!(1)), false));
        assert!(!parse_lenient_flag(Some(&json!(0)), true));
        assert!(parse_lenient_flag(Some(&json!("1")), false));
        assert!(!parse_lenient_flag(Some(&json!("0")), true));
        assert!(parse_lenient_flag(Some(&json!("yes")), false));
        assert!(!parse_lenient_flag(Some(&json!("off")), true));
        assert!(parse_lenient_flag(None, true));
        assert!(!parse_lenient_flag(None, false));
    }

    #[test]
    fn test_sqlite_schema_and_addon_crud() {
        let db = Database::open_in_memory().expect("open in-memory db");
        assert!(db.list_addons().unwrap().is_empty());

        let addon_a = AddonConfig {
            id: "com.test.a".to_string(),
            name: "Addon A".to_string(),
            base_url: "https://a.example.com".to_string(),
            version: "1.0.0".to_string(),
            description: "First".to_string(),
            enabled: true,
            priority: 0,
            capabilities: AddonCapabilityFlags {
                allow_downloads: false,
                check_valid_lossless: true,
                bitchord_auth: false,
            },
            quality_options_json: "[]".to_string(),
            picked_quality: None,
        };
        let addon_b = AddonConfig {
            id: "com.test.b".to_string(),
            name: "Addon B".to_string(),
            base_url: "https://b.example.com".to_string(),
            version: "1.0.0".to_string(),
            description: "Second".to_string(),
            enabled: true,
            priority: 1,
            capabilities: AddonCapabilityFlags::default(),
            quality_options_json: "[]".to_string(),
            picked_quality: None,
        };

        db.upsert_addon(&addon_a).unwrap();
        db.upsert_addon(&addon_b).unwrap();
        assert_eq!(db.list_addons().unwrap().len(), 2);

        db.set_addon_enabled("com.test.a", false).unwrap();
        db.reorder_addons(&["com.test.b".to_string(), "com.test.a".to_string()])
            .unwrap();

        let listed = db.list_addons().unwrap();
        assert_eq!(listed[0].id, "com.test.b");
        assert_eq!(listed[1].id, "com.test.a");
        assert!(!listed[1].enabled);

        assert!(db.remove_addon("com.test.a").unwrap());
        assert_eq!(db.list_addons().unwrap().len(), 1);
    }

    #[test]
    fn test_equal_power_crossfade_invariant() {
        for step in 0..=10 {
            let t = step as f32 / 10.0;
            let (out_gain, in_gain) = CrossfadeConfig::equal_power_gains(t);
            let power = out_gain * out_gain + in_gain * in_gain;
            assert!((power - 1.0).abs() < 1e-5, "power={power} at t={t}");
        }
    }

    #[test]
    fn test_lock_free_ring_buffer_roundtrip() {
        let mut rb = AudioRingBuffer::new(2048);
        let input = [0.25_f32, -0.5, 0.75, -1.0];
        let pushed = rb.push_slice(&input);
        assert_eq!(pushed, 4);
        assert_eq!(rb.occupied_len(), 4);

        let mut output = [0.0_f32; 4];
        let popped = rb.pop_slice(&mut output);
        assert_eq!(popped, 4);
        assert_eq!(output, input);
        assert_eq!(rb.occupied_len(), 0);
    }
}
