//! core/input/tests/gamepad.rs (v2.0)
//!
//! Family detection, per-family button labels, and the scope of the Nintendo
//! swap. Also holds `InputSource::as_str`, which Phase 5 relocates to
//! core/input/source.rs. 4 tests.

use crate::input::{
    ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN5, ACTION_BTN6, GamepadFamily, InputSource,
    button_label, effective_face_buttons,
};
use sola_raylib::prelude::GamepadButton;

#[test]
fn effective_face_buttons_swaps_only_btn1_and_btn2_on_nintendo() {
    use GamepadButton::*;
    let xbox = effective_face_buttons(ACTION_BTN1, GamepadFamily::Xbox);
    assert_eq!(xbox.first().copied(), Some(GAMEPAD_BUTTON_RIGHT_FACE_DOWN));

    let n_btn1 = effective_face_buttons(ACTION_BTN1, GamepadFamily::Nintendo);
    assert_eq!(
        n_btn1.first().copied(),
        Some(GAMEPAD_BUTTON_RIGHT_FACE_RIGHT)
    );
    let n_btn2 = effective_face_buttons(ACTION_BTN2, GamepadFamily::Nintendo);
    assert_eq!(
        n_btn2.first().copied(),
        Some(GAMEPAD_BUTTON_RIGHT_FACE_DOWN)
    );

    let n_btn3 = effective_face_buttons(ACTION_BTN3, GamepadFamily::Nintendo);
    assert_eq!(n_btn3.first().copied(), Some(GAMEPAD_BUTTON_RIGHT_FACE_UP));

    // Shoulders sit at consistent physical positions across families.
    let n_btn5 = effective_face_buttons(ACTION_BTN5, GamepadFamily::Nintendo);
    assert_eq!(n_btn5.first().copied(), Some(GAMEPAD_BUTTON_LEFT_TRIGGER_1));
    let n_btn6 = effective_face_buttons(ACTION_BTN6, GamepadFamily::Nintendo);
    assert_eq!(
        n_btn6.first().copied(),
        Some(GAMEPAD_BUTTON_RIGHT_TRIGGER_1)
    );
}

/// Xbox 360 surfaces LT/RT as `_TRIGGER_2`; without an explicit arm those fell
/// through to "?". Cover every family so ZL/L2 binds label correctly too.
#[test]
fn trigger_2_buttons_have_family_specific_labels() {
    use GamepadButton::*;
    use GamepadFamily::*;
    assert_eq!(button_label(GAMEPAD_BUTTON_LEFT_TRIGGER_2, Xbox), "LT");
    assert_eq!(button_label(GAMEPAD_BUTTON_RIGHT_TRIGGER_2, Xbox), "RT");
    assert_eq!(
        button_label(GAMEPAD_BUTTON_LEFT_TRIGGER_2, PlayStation),
        "L2"
    );
    assert_eq!(
        button_label(GAMEPAD_BUTTON_RIGHT_TRIGGER_2, PlayStation),
        "R2"
    );
    assert_eq!(button_label(GAMEPAD_BUTTON_LEFT_TRIGGER_2, Nintendo), "ZL");
    assert_eq!(button_label(GAMEPAD_BUTTON_RIGHT_TRIGGER_2, Nintendo), "ZR");
}

#[test]
fn input_source_as_str_round_trips_lowercase_names() {
    assert_eq!(InputSource::Keyboard.as_str(), "keyboard");
    assert_eq!(InputSource::Gamepad.as_str(), "gamepad");
}

/// Case-insensitive substring matches, since OS/driver text varies. Generic
/// and Steam Deck pads fall through to Xbox.
#[test]
fn gamepad_family_detect_classifies_known_names() {
    assert_eq!(
        GamepadFamily::detect("Sony DualSense Wireless Controller"),
        GamepadFamily::PlayStation,
    );
    assert_eq!(
        GamepadFamily::detect("PS4 Controller"),
        GamepadFamily::PlayStation,
    );
    assert_eq!(
        GamepadFamily::detect("Nintendo Switch Pro Controller"),
        GamepadFamily::Nintendo,
    );
    assert_eq!(
        GamepadFamily::detect("Joy-Con (L)"),
        GamepadFamily::Nintendo
    );
    assert_eq!(
        GamepadFamily::detect("Xbox Wireless Controller"),
        GamepadFamily::Xbox,
    );
    assert_eq!(
        GamepadFamily::detect("Generic USB Gamepad"),
        GamepadFamily::Xbox,
    );
}
