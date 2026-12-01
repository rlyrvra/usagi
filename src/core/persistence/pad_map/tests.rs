//! core/persistence/pad_map/tests.rs (v2.0)
//!
//! Directional exclusion, override-claims-button detection, canonical
//! round-trip, reserved-button exclusion, and JSON parse tolerance.
//! 8 tests.

use super::*;

#[test]
fn default_is_all_none() {
    let m = PadMap::default();
    for slot in m.overrides.iter() {
        assert!(slot.is_none());
    }
}

#[test]
fn override_for_returns_none_for_directional_actions() {
    let mut m = PadMap::default();
    m.overrides[0] = Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT);
    assert_eq!(m.override_for(crate::input::ACTION_LEFT), None);
    assert_eq!(m.override_for(crate::input::ACTION_UP), None);
    assert_eq!(
        m.override_for(ACTION_BTN1),
        Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT),
    );
    assert_eq!(m.override_for(0), None);
    assert_eq!(m.override_for(99), None);
}

#[test]
fn is_used_as_override_finds_buttons_in_any_slot() {
    let mut m = PadMap::default();
    let face_right = GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT;
    assert!(!m.is_used_as_override(face_right));
    m.overrides[2] = Some(face_right);
    assert!(m.is_used_as_override(face_right));
    assert!(!m.is_used_as_override(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP));
}

#[test]
fn bindable_buttons_round_trip_through_canonical() {
    for b in BINDABLE_BUTTONS {
        let label = button_canonical(*b).expect("bindable has canonical name");
        let back = button_from_canonical(label).expect("canonical round-trips");
        assert_eq!(back, *b);
    }
}

#[test]
fn reserved_buttons_have_no_canonical_label_and_are_not_in_bindable_set() {
    for b in [
        GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_UP,
        GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_DOWN,
        GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_LEFT,
        GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_RIGHT,
        GamepadButton::GAMEPAD_BUTTON_MIDDLE_LEFT,
        GamepadButton::GAMEPAD_BUTTON_MIDDLE,
        GamepadButton::GAMEPAD_BUTTON_MIDDLE_RIGHT,
        GamepadButton::GAMEPAD_BUTTON_LEFT_THUMB,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_THUMB,
    ] {
        assert!(!BINDABLE_BUTTONS.contains(&b), "{b:?} must not be bindable");
        assert!(button_canonical(b).is_none());
    }
}

#[test]
fn parse_picks_up_named_overrides_only() {
    let body = r#"{
        "overrides": {
            "btn1": "FaceRight",
            "BTN2": "R1",
            "BTN3": "L9",
            "BTN4": "FaceUp",
            "LEFT": "FaceDown"
        }
    }"#;
    let value: serde_json::Value = serde_json::from_str(body).unwrap();
    let m = parse(&value);
    assert_eq!(
        m.overrides[0],
        Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT)
    );
    assert_eq!(
        m.overrides[1],
        Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1)
    );
    assert_eq!(m.overrides[2], None);
    assert_eq!(
        m.overrides[3],
        Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP)
    );
}

#[test]
fn parse_returns_default_for_missing_overrides_section() {
    let value: serde_json::Value = serde_json::from_str("{}").unwrap();
    let m = parse(&value);
    assert_eq!(m, PadMap::default());
}

#[test]
fn load_returns_default_for_missing_game_id() {
    let gid = GameId::resolve(Some("com.usagiengine.test-missing-pad-map"), None, None);
    let m = load(&gid);
    assert_eq!(m, PadMap::default());
}
