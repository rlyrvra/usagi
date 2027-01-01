//! core/input/tests/mapping.rs (v2.0)
//!
//! `mapping_for` across both sources: overrides, arbitrary remapped keys,
//! suppressed defaults, per-family glyphs, and the PadMap-disables-swap rule.
//! 7 tests. Phase 5 target: core/input/mapping.rs.

use crate::input::{
    ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_LEFT, ACTION_RIGHT, GamepadFamily, InputSource,
    binding_columns, mapping_for,
};
use crate::keymap::Keymap;
use crate::pad_map::PadMap;
use sola_raylib::prelude::*;

#[test]
fn mapping_for_keyboard_returns_override_or_first_default() {
    let mut keymap = Keymap::default();
    let pad_map = PadMap::default();
    let xbox = GamepadFamily::Xbox;
    assert_eq!(
        mapping_for(ACTION_LEFT, &keymap, &pad_map, InputSource::Keyboard, xbox),
        Some("Left"),
    );
    keymap.overrides[ACTION_LEFT as usize - 1] = Some(KeyboardKey::KEY_W);
    assert_eq!(
        mapping_for(ACTION_LEFT, &keymap, &pad_map, InputSource::Keyboard, xbox),
        Some("W"),
    );
    assert_eq!(
        mapping_for(99, &keymap, &pad_map, InputSource::Keyboard, xbox),
        None,
    );
}

/// Any key the pause menu accepts as an override must produce a real label.
/// Regression: `input::key_label` used to duplicate a tiny subset of
/// `keymap::key_label` and fell through to "?" for U, I, O.
#[test]
fn mapping_for_keyboard_labels_arbitrary_remapped_keys() {
    let mut keymap = Keymap::default();
    let pad_map = PadMap::default();
    let xbox = GamepadFamily::Xbox;
    keymap.overrides[ACTION_BTN1 as usize - 1] = Some(KeyboardKey::KEY_U);
    keymap.overrides[ACTION_BTN2 as usize - 1] = Some(KeyboardKey::KEY_I);
    keymap.overrides[ACTION_BTN3 as usize - 1] = Some(KeyboardKey::KEY_O);
    assert_eq!(
        mapping_for(ACTION_BTN1, &keymap, &pad_map, InputSource::Keyboard, xbox),
        Some("U"),
    );
    assert_eq!(
        mapping_for(ACTION_BTN2, &keymap, &pad_map, InputSource::Keyboard, xbox),
        Some("I"),
    );
    assert_eq!(
        mapping_for(ACTION_BTN3, &keymap, &pad_map, InputSource::Keyboard, xbox),
        Some("O"),
    );
}

/// RIGHT remapped to Left arrow: LEFT now exposes A, because the Left arrow
/// has been claimed by another action.
#[test]
fn mapping_for_keyboard_skips_defaults_used_as_overrides_elsewhere() {
    let mut keymap = Keymap::default();
    let pad_map = PadMap::default();
    let xbox = GamepadFamily::Xbox;
    keymap.overrides[ACTION_RIGHT as usize - 1] = Some(KeyboardKey::KEY_LEFT);
    assert_eq!(
        mapping_for(ACTION_LEFT, &keymap, &pad_map, InputSource::Keyboard, xbox),
        Some("A"),
    );
    assert_eq!(
        mapping_for(ACTION_RIGHT, &keymap, &pad_map, InputSource::Keyboard, xbox),
        Some("Left"),
    );
}

#[test]
fn mapping_for_gamepad_returns_first_button_or_axis_per_family() {
    let keymap = Keymap::default();
    let pad_map = PadMap::default();
    assert_eq!(
        mapping_for(
            ACTION_BTN1,
            &keymap,
            &pad_map,
            InputSource::Gamepad,
            GamepadFamily::Xbox
        ),
        Some("A"),
    );
    assert_eq!(
        mapping_for(
            ACTION_BTN1,
            &keymap,
            &pad_map,
            InputSource::Gamepad,
            GamepadFamily::PlayStation,
        ),
        Some("Cross"),
    );
    // Directional actions fall through to the dpad entry, family-agnostic.
    assert_eq!(
        mapping_for(
            ACTION_LEFT,
            &keymap,
            &pad_map,
            InputSource::Gamepad,
            GamepadFamily::PlayStation
        ),
        Some("Left"),
    );
}

/// Switch convention: A (east) is primary, B (south) is cancel. BTN3 (north)
/// is unaffected.
#[test]
fn nintendo_swaps_btn1_and_btn2_face_buttons() {
    let keymap = Keymap::default();
    let pad_map = PadMap::default();
    assert_eq!(
        mapping_for(
            ACTION_BTN1,
            &keymap,
            &pad_map,
            InputSource::Gamepad,
            GamepadFamily::Nintendo,
        ),
        Some("A"),
    );
    assert_eq!(
        mapping_for(
            ACTION_BTN2,
            &keymap,
            &pad_map,
            InputSource::Gamepad,
            GamepadFamily::Nintendo,
        ),
        Some("B"),
    );
    assert_eq!(
        mapping_for(
            ACTION_BTN3,
            &keymap,
            &pad_map,
            InputSource::Gamepad,
            GamepadFamily::Nintendo,
        ),
        Some("X"),
    );
}

/// Override-replaces: BTN1 bound to R1 reports R1 even on Switch, where the
/// south/east swap would otherwise reassign it to face-right.
#[test]
fn pad_map_override_replaces_gamepad_label_and_disables_nintendo_swap() {
    let keymap = Keymap::default();
    let mut pad_map = PadMap::default();
    pad_map.overrides[0] = Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1);
    assert_eq!(
        mapping_for(
            ACTION_BTN1,
            &keymap,
            &pad_map,
            InputSource::Gamepad,
            GamepadFamily::Xbox,
        ),
        Some("RB"),
    );
    assert_eq!(
        mapping_for(
            ACTION_BTN1,
            &keymap,
            &pad_map,
            InputSource::Gamepad,
            GamepadFamily::Nintendo,
        ),
        Some("R"),
    );
}

/// BTN1 remapped to face-right. BTN2's only default is face-right, so that
/// default is suppressed and BTN2's gamepad column goes empty.
#[test]
fn pad_map_override_suppresses_default_when_used_elsewhere() {
    let keymap = Keymap::default();
    let mut pad_map = PadMap::default();
    pad_map.overrides[0] = Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT);
    let cols = binding_columns(&keymap, &pad_map, GamepadFamily::Xbox);
    let (_, _, btn1_gp) = &cols[ACTION_BTN1 as usize - 1];
    let (_, _, btn2_gp) = &cols[ACTION_BTN2 as usize - 1];
    assert_eq!(btn1_gp, "B", "BTN1 column shows its single override");
    assert!(
        btn2_gp.is_empty(),
        "BTN2 must be empty after its only default button is claimed: {btn2_gp}",
    );
}

// ── v1.1: touch as a source ────────────────────────────────────────────────

#[test]
fn touch_source_reports_no_glyph_for_mapping() {
    let xbox = GamepadFamily::Xbox;
    let keymap = Keymap::default();
    let pad_map = PadMap::default();
    // The overlay draws its own labels, so mapping_for carries none.
    assert_eq!(
        mapping_for(ACTION_LEFT, &keymap, &pad_map, InputSource::Touch, xbox),
        None
    );
    assert_eq!(
        mapping_for(ACTION_BTN1, &keymap, &pad_map, InputSource::Touch, xbox),
        None
    );
}

#[test]
fn touch_source_name_is_exposed() {
    assert_eq!(InputSource::Touch.as_str(), "touch");
    assert_eq!(InputSource::Keyboard.as_str(), "keyboard");
    assert_eq!(InputSource::Gamepad.as_str(), "gamepad");
}
