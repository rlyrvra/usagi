//! core/input/tests/binding.rs (v2.1)
//!
//! Input Test table columns: coverage, keyboard override substitution,
//! dpad/stick dedupe, Nintendo face swap, and the PS1 four-face layout.
//! 5 tests. Phase 5 target: core/input/binding.rs.

use crate::input::{
    ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4, ACTION_DOWN, ACTION_LEFT, ACTION_NAMES,
    ACTION_RIGHT, ACTION_UP, BINDINGS, GamepadFamily, binding_columns, effective_face_buttons,
};
use crate::keymap::Keymap;
use crate::pad_map::PadMap;
use sola_raylib::prelude::*;
use std::collections::BTreeSet;

#[test]
fn binding_columns_cover_every_action_with_filled_keyboard_and_gamepad() {
    let keymap = Keymap::default();
    let pad_map = PadMap::default();
    let cols = binding_columns(&keymap, &pad_map, GamepadFamily::Xbox);
    assert_eq!(cols.len(), BINDINGS.len());
    for (i, (name, kb, gp)) in cols.iter().enumerate() {
        assert_eq!(*name, ACTION_NAMES[i]);
        assert!(
            !kb.is_empty(),
            "action {name} (#{n}) keyboard column was empty",
            name = name,
            n = i + 1
        );
        assert!(
            !kb.contains("?"),
            "action {name} keyboard column has unknown source: {kb:?}",
            name = name,
            kb = kb
        );
        assert!(
            !gp.is_empty(),
            "action {name} (#{n}) gamepad column was empty",
            name = name,
            n = i + 1
        );
    }
}

#[test]
fn binding_columns_swaps_keyboard_portion_for_override() {
    let mut keymap = Keymap::default();
    keymap.overrides[ACTION_LEFT as usize - 1] = Some(KeyboardKey::KEY_W);
    let pad_map = PadMap::default();
    let cols = binding_columns(&keymap, &pad_map, GamepadFamily::Xbox);
    let (_, kb, gp) = &cols[ACTION_LEFT as usize - 1];
    assert_eq!(kb, "W");
    assert!(!gp.contains('W'));
    assert!(
        gp.contains("Left"),
        "gamepad column must survive keyboard override: {gp}"
    );
}

/// Dpad button and stick axis resolve to the same direction word, so the
/// column must show one entry per direction, not two identical ones.
#[test]
fn binding_columns_dedupes_dpad_and_stick_for_directionals() {
    let keymap = Keymap::default();
    let pad_map = PadMap::default();
    let cols = binding_columns(&keymap, &pad_map, GamepadFamily::Xbox);
    for action in [ACTION_LEFT, ACTION_RIGHT, ACTION_UP, ACTION_DOWN] {
        let (_, _, gp) = &cols[action as usize - 1];
        let tokens: Vec<&str> = gp.split(", ").collect();
        let dedup: BTreeSet<_> = tokens.iter().copied().collect();
        assert_eq!(
            tokens.len(),
            dedup.len(),
            "directional gamepad column should be deduped: action {action}, raw {gp:?}",
        );
    }
}

#[test]
fn binding_columns_reflects_nintendo_face_swap() {
    let keymap = Keymap::default();
    let pad_map = PadMap::default();
    let cols = binding_columns(&keymap, &pad_map, GamepadFamily::Nintendo);
    assert!(
        cols[ACTION_BTN1 as usize - 1].2.starts_with("A"),
        "BTN1 should lead with Nintendo's A: {:?}",
        cols[ACTION_BTN1 as usize - 1].2,
    );
    assert!(
        cols[ACTION_BTN2 as usize - 1].2.starts_with("B"),
        "BTN2 should lead with Nintendo's B: {:?}",
        cols[ACTION_BTN2 as usize - 1].2,
    );
}

/// Xbox labels for the four faces of the PS1 diamond:
///   BTN1 (Cross) = south = A    BTN2 (Circle) = east = B
///   BTN3 (Triangle) = north = Y BTN4 (Square) = west = X
/// No face button may be claimed by two actions.
#[test]
fn btn_family_covers_ps1_layout_south_east_north_west() {
    use GamepadButton::*;
    assert_eq!(
        effective_face_buttons(ACTION_BTN1, GamepadFamily::Xbox)
            .first()
            .copied(),
        Some(GAMEPAD_BUTTON_RIGHT_FACE_DOWN),
    );
    assert_eq!(
        effective_face_buttons(ACTION_BTN2, GamepadFamily::Xbox)
            .first()
            .copied(),
        Some(GAMEPAD_BUTTON_RIGHT_FACE_RIGHT),
    );
    assert_eq!(
        effective_face_buttons(ACTION_BTN3, GamepadFamily::Xbox)
            .first()
            .copied(),
        Some(GAMEPAD_BUTTON_RIGHT_FACE_UP),
    );
    assert_eq!(
        effective_face_buttons(ACTION_BTN4, GamepadFamily::Xbox)
            .first()
            .copied(),
        Some(GAMEPAD_BUTTON_RIGHT_FACE_LEFT),
    );
    // sola-raylib's GamepadButton has no Ord; dedup through a Vec instead.
    let mut all_faces: Vec<GamepadButton> = Vec::new();
    for action in [ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4] {
        for btn in effective_face_buttons(action, GamepadFamily::Xbox) {
            if !all_faces.contains(btn) {
                all_faces.push(*btn);
            }
        }
    }
    assert_eq!(
        all_faces.len(),
        4,
        "each face button should belong to exactly one BTN action; got: {all_faces:?}",
    );
}
