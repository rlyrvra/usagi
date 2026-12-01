//! core/persistence/keymap/tests.rs (v2.0)
//!
//! Override lookup, override-claims-key detection, label round-trip,
//! reserved-key exclusion, and JSON parse tolerance. 8 tests.

use super::*;

#[test]
fn default_is_all_none() {
    let k = Keymap::default();
    for slot in k.overrides.iter() {
        assert!(slot.is_none());
    }
}

#[test]
fn override_for_returns_set_key_and_none_otherwise() {
    let mut k = Keymap::default();
    k.overrides[0] = Some(KeyboardKey::KEY_W);
    assert_eq!(k.override_for(1), Some(KeyboardKey::KEY_W));
    assert_eq!(k.override_for(2), None);
    assert_eq!(k.override_for(0), None);
    assert_eq!(k.override_for(99), None);
}

#[test]
fn is_used_as_override_finds_keys_in_any_slot() {
    let mut k = Keymap::default();
    assert!(!k.is_used_as_override(KeyboardKey::KEY_W));
    k.overrides[3] = Some(KeyboardKey::KEY_W);
    assert!(k.is_used_as_override(KeyboardKey::KEY_W));
    assert!(!k.is_used_as_override(KeyboardKey::KEY_A));
}

#[test]
fn supported_keys_round_trip_through_label() {
    let sample = [
        KeyboardKey::KEY_A,
        KeyboardKey::KEY_Z,
        KeyboardKey::KEY_ZERO,
        KeyboardKey::KEY_NINE,
        KeyboardKey::KEY_LEFT,
        KeyboardKey::KEY_SPACE,
        KeyboardKey::KEY_TAB,
        KeyboardKey::KEY_GRAVE,
        KeyboardKey::KEY_PAGE_UP,
    ];
    for k in sample {
        let label = key_label(k).expect("supported key has label");
        let back = key_from_label(label).expect("label round-trips");
        assert_eq!(back, k);
    }
}

#[test]
fn reserved_keys_are_unsupported() {
    for k in [
        KeyboardKey::KEY_ESCAPE,
        KeyboardKey::KEY_ENTER,
        KeyboardKey::KEY_DELETE,
        KeyboardKey::KEY_BACKSPACE,
        KeyboardKey::KEY_F1,
        KeyboardKey::KEY_LEFT_SHIFT,
        KeyboardKey::KEY_LEFT_CONTROL,
        KeyboardKey::KEY_LEFT_ALT,
    ] {
        assert!(
            key_label(k).is_none(),
            "{k:?} must not be in the supported capture set"
        );
    }
}

#[test]
fn parse_picks_up_named_overrides_only() {
    let body = r#"{
        "overrides": {
            "LEFT": "W",
            "BTN1": "Z",
            "PAUSE": "Tab",
            "BTN3": "F13",
            "btn2": "X"
        }
    }"#;
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    let k = parse(&value);
    assert_eq!(k.overrides[0], Some(KeyboardKey::KEY_W));
    assert_eq!(k.overrides[4], Some(KeyboardKey::KEY_Z));
    assert_eq!(k.overrides[6], None);
    assert_eq!(k.overrides[5], Some(KeyboardKey::KEY_X));
}

#[test]
fn parse_returns_default_for_missing_overrides_section() {
    let value: serde_json::Value = serde_json::from_str("{}").unwrap();
    let k = parse(&value);
    assert_eq!(k, Keymap::default());
}

#[test]
fn load_returns_default_for_missing_game_id() {
    let gid = GameId::resolve(Some("com.usagiengine.test-missing-keymap"), None, None);
    let k = load(&gid);
    assert_eq!(k, Keymap::default());
}
