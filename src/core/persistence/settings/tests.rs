//! core/persistence/settings/tests.rs (v2.0)
//!
//! Defaults, best-effort load, unknown-key tolerance, the legacy `volume`
//! migration, and rotation normalize/step. 10 tests, moved verbatim from the
//! inline module.
use super::*;

#[test]
fn default_volumes_are_full() {
    let s = Settings::default();
    assert_eq!(s.music_volume, 1.0);
    assert_eq!(s.sfx_volume, 1.0);
}

#[test]
fn load_returns_default_for_missing_game_id() {
    let gid = GameId::resolve(Some("com.usagiengine.test-missing-settings"), None, None);
    let s = load(&gid);
    assert_eq!(s.music_volume, DEFAULT_MUSIC_VOLUME);
    assert_eq!(s.sfx_volume, DEFAULT_SFX_VOLUME);
}

#[test]
fn unknown_keys_are_ignored() {
    let body = r#"{ "music_volume": 0.25, "sfx_volume": 0.5, "future_field": "hello" }"#;
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    let parsed = parse(&value);
    assert_eq!(parsed.music_volume, 0.25);
    assert_eq!(parsed.sfx_volume, 0.5);
    assert!(!parsed.fullscreen);
}

#[test]
fn fullscreen_round_trips_through_json_shape() {
    let body = r#"{ "music_volume": 0.5, "sfx_volume": 0.5, "fullscreen": true }"#;
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    let parsed = parse(&value);
    assert!(parsed.fullscreen);
}

#[test]
fn legacy_volume_key_populates_both_channels() {
    // Settings written by Usagi <= v0.4.0 only had a single `volume`
    // key. On load, both channels should pick that up so users
    // don't get reset to defaults on upgrade.
    let body = r#"{ "volume": 0.3, "fullscreen": true }"#;
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    let parsed = parse(&value);
    assert!((parsed.music_volume - 0.3).abs() < 1e-6);
    assert!((parsed.sfx_volume - 0.3).abs() < 1e-6);
    assert!(parsed.fullscreen);
}

#[test]
fn legacy_volume_overridden_by_new_keys_when_present() {
    let body = r#"{ "volume": 0.3, "music_volume": 0.6, "sfx_volume": 1.0 }"#;
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    let parsed = parse(&value);
    assert!((parsed.music_volume - 0.6).abs() < 1e-6);
    assert!((parsed.sfx_volume - 1.0).abs() < 1e-6);
}

#[test]
fn rotation_round_trips_and_normalizes() {
    let body = r#"{ "rotation": 90 }"#;
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(parse(&value).rotation, 90);
    // Off-grid or out-of-range values snap to a valid increment.
    assert_eq!(normalize_rotation(-90), 270);
    assert_eq!(normalize_rotation(450), 90);
    assert_eq!(normalize_rotation(200), 180);
}

#[test]
fn step_rotation_wraps_both_directions() {
    assert_eq!(step_rotation(0, 1), 90);
    assert_eq!(step_rotation(270, 1), 0);
    assert_eq!(step_rotation(0, -1), 270);
}

#[test]
fn missing_rotation_key_defaults_to_zero() {
    let body = r#"{ "fullscreen": false }"#;
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    assert_eq!(parse(&value).rotation, DEFAULT_ROTATION);
}

#[test]
fn missing_volume_keys_fall_back_to_defaults() {
    let body = r#"{ "fullscreen": false }"#;
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    let parsed = parse(&value);
    assert_eq!(parsed.music_volume, DEFAULT_MUSIC_VOLUME);
    assert_eq!(parsed.sfx_volume, DEFAULT_SFX_VOLUME);
}
