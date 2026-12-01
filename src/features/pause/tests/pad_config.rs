//! features/pause/tests/pad_config.rs (v2.0)
//!
//! Gamepad capture mirror of key_config, plus the Start-as-reset gesture that
//! must fire before the central toggle dispatcher. 9 tests.

use super::*;
use crate::pause::input_menu::INPUT_ITEM_CONFIGURE_PAD;
use crate::pause::settings_menu::SETTINGS_ITEM_INPUT;

fn open_to_pad_config(m: &mut PauseMenu, s: &Settings, k: &Keymap, p: &PadMap) {
    step_with_pad(m, s, k, p, toggle());
    for _ in 0..item_settings_0() {
        step_with_pad(m, s, k, p, down());
    }
    step_with_pad(m, s, k, p, btn1());
    for _ in 0..SETTINGS_ITEM_INPUT {
        step_with_pad(m, s, k, p, down());
    }
    step_with_pad(m, s, k, p, btn1());
    // InputMenu item 2 is "Configure Gamepad".
    step_with_pad(m, s, k, p, down());
    step_with_pad(m, s, k, p, down());
    step_with_pad(m, s, k, p, btn1());
}

fn capture_button(
    m: &mut PauseMenu,
    s: &Settings,
    k: &Keymap,
    p: &PadMap,
    btn: GamepadButton,
) -> Option<PauseAction> {
    let cap = CaptureInputs {
        pc: PadConfigInputs {
            captured_button: Some(btn),
            ..Default::default()
        },
        ..Default::default()
    };
    m.update_with(MenuInputs::default(), frame(s, k, p, &[]), cap, 0.016)
}

fn pad_delete(m: &mut PauseMenu, s: &Settings, k: &Keymap, p: &PadMap) -> Option<PauseAction> {
    let cap = CaptureInputs {
        pc: PadConfigInputs {
            delete: true,
            ..Default::default()
        },
        ..Default::default()
    };
    m.update_with(MenuInputs::default(), frame(s, k, p, &[]), cap, 0.016)
}

fn pad_backspace(m: &mut PauseMenu, s: &Settings, k: &Keymap, p: &PadMap) -> Option<PauseAction> {
    let cap = CaptureInputs {
        pc: PadConfigInputs {
            backspace: true,
            ..Default::default()
        },
        ..Default::default()
    };
    m.update_with(MenuInputs::default(), frame(s, k, p, &[]), cap, 0.016)
}

#[test]
fn entering_pad_config_seeds_staging_from_current_pad_map() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let mut p = PadMap::default();
    p.overrides[0] = Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1);
    open_to_pad_config(&mut m, &s, &k, &p);
    assert_eq!(m.view, View::PadConfig);
    let state = m.pad_config.as_ref().expect("pad_config initialized");
    assert_eq!(state.action_index, 0);
    assert_eq!(
        state.staging.overrides[0],
        Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1)
    );
}

#[test]
fn capturing_six_buttons_emits_set_gamepad_map_and_returns_to_tester() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let p = PadMap::default();
    open_to_pad_config(&mut m, &s, &k, &p);
    let captures = [
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_LEFT,
        GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_1,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1,
    ];
    for btn in &captures[..5] {
        assert_eq!(capture_button(&mut m, &s, &k, &p, *btn), None);
    }
    let final_action = capture_button(&mut m, &s, &k, &p, captures[5]);
    match final_action {
        Some(PauseAction::SetGamepadMap(pm)) => {
            for (i, btn) in captures.iter().enumerate() {
                assert_eq!(pm.overrides[i], Some(*btn));
            }
        }
        other => panic!("expected SetGamepadMap, got {other:?}"),
    }
    assert_eq!(m.view, View::InputTester);
    assert!(m.pad_config.is_none());
}

#[test]
fn duplicate_button_press_during_pad_config_is_rejected() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let p = PadMap::default();
    open_to_pad_config(&mut m, &s, &k, &p);

    capture_button(
        &mut m,
        &s,
        &k,
        &p,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
    );
    let state = m.pad_config.as_ref().unwrap();
    assert_eq!(state.action_index, 1);
    assert_eq!(
        state.staging.overrides[0],
        Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN)
    );

    let action = capture_button(
        &mut m,
        &s,
        &k,
        &p,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
    );
    assert_eq!(action, None);
    let state = m.pad_config.as_ref().unwrap();
    assert_eq!(state.action_index, 1);
    assert_eq!(state.staging.overrides[1], None);
}

#[test]
fn pad_backspace_undoes_last_capture() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let p = PadMap::default();
    open_to_pad_config(&mut m, &s, &k, &p);
    capture_button(
        &mut m,
        &s,
        &k,
        &p,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
    );
    capture_button(
        &mut m,
        &s,
        &k,
        &p,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT,
    );

    assert_eq!(pad_backspace(&mut m, &s, &k, &p), None);
    let state = m.pad_config.as_ref().unwrap();
    assert_eq!(state.action_index, 1);
    assert_eq!(
        state.staging.overrides[0],
        Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN)
    );
    assert_eq!(state.staging.overrides[1], None);
}

#[test]
fn pad_delete_emits_default_gamepad_map() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let mut p = PadMap::default();
    p.overrides[0] = Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT);
    open_to_pad_config(&mut m, &s, &k, &p);
    capture_button(
        &mut m,
        &s,
        &k,
        &p,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
    );
    match pad_delete(&mut m, &s, &k, &p) {
        Some(PauseAction::SetGamepadMap(pm)) => assert_eq!(pm, PadMap::default()),
        other => panic!("expected SetGamepadMap(default), got {other:?}"),
    }
    assert_eq!(m.view, View::InputTester);
    assert!(m.pad_config.is_none());
}

#[test]
fn toggle_during_pad_config_cancels_capture_only() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let p = PadMap::default();
    open_to_pad_config(&mut m, &s, &k, &p);
    capture_button(
        &mut m,
        &s,
        &k,
        &p,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
    );
    let action = step_with_pad(&mut m, &s, &k, &p, toggle());
    assert_eq!(action, None);
    assert_eq!(m.view, View::InputMenu);
    assert!(m.pad_config.is_none());
    assert!(m.open);
}

#[test]
fn pad_config_is_the_third_input_menu_item() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let p = PadMap::default();
    step_with_pad(&mut m, &s, &k, &p, toggle());
    for _ in 0..item_settings_0() {
        step_with_pad(&mut m, &s, &k, &p, down());
    }
    step_with_pad(&mut m, &s, &k, &p, btn1());
    for _ in 0..SETTINGS_ITEM_INPUT {
        step_with_pad(&mut m, &s, &k, &p, down());
    }
    step_with_pad(&mut m, &s, &k, &p, btn1());
    step_with_pad(&mut m, &s, &k, &p, down());
    step_with_pad(&mut m, &s, &k, &p, down());
    assert_eq!(m.input_menu_selected, INPUT_ITEM_CONFIGURE_PAD);
    step_with_pad(&mut m, &s, &k, &p, btn1());
    assert_eq!(m.view, View::PadConfig);
}

#[test]
fn start_during_pad_config_resets_and_drops_to_tester() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let mut p = PadMap::default();
    p.overrides[0] = Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT);
    open_to_pad_config(&mut m, &s, &k, &p);
    // Partial staging must not leak into the reset result.
    capture_button(
        &mut m,
        &s,
        &k,
        &p,
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
    );
    match step_with_pad(&mut m, &s, &k, &p, start()) {
        Some(PauseAction::SetGamepadMap(pm)) => assert_eq!(pm, PadMap::default()),
        other => panic!("expected SetGamepadMap(default), got {other:?}"),
    }
    assert_eq!(m.view, View::InputTester);
    assert!(m.pad_config.is_none());
}

#[test]
fn esc_in_pad_config_climbs_one_level_without_resetting() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let mut p = PadMap::default();
    p.overrides[0] = Some(GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT);
    open_to_pad_config(&mut m, &s, &k, &p);
    // `toggle()` without `start_press` models Esc.
    let action = step_with_pad(&mut m, &s, &k, &p, toggle());
    assert_eq!(action, None, "Esc must not emit a destructive reset");
    assert_eq!(m.view, View::InputMenu);
    assert!(m.pad_config.is_none());
}
