//! features/pause/tests/key_config.rs (v2.1)
//!
//! Sequential capture: staging seed, completion emit, exclusivity, undo,
//! reset, and cancel. 7 tests.

use super::*;
use crate::input::ACTION_LEFT;
use crate::pause::ACTION_COUNT;

fn open_to_key_config(m: &mut PauseMenu, s: &Settings, k: &Keymap) {
    enter_input_menu(m, s, k);
    // InputMenu item 1 is "Configure Keys".
    step(m, s, k, down());
    step(m, s, k, btn1());
}

fn capture(m: &mut PauseMenu, s: &Settings, k: &Keymap, key: KeyboardKey) -> Option<PauseAction> {
    let p = PadMap::default();
    let cap = CaptureInputs {
        kc: KeyConfigInputs {
            captured_key: Some(key),
            ..Default::default()
        },
        ..Default::default()
    };
    m.update_with(MenuInputs::default(), frame(s, k, &p, &[]), cap, 0.016)
}

fn delete(m: &mut PauseMenu, s: &Settings, k: &Keymap) -> Option<PauseAction> {
    let p = PadMap::default();
    let cap = CaptureInputs {
        kc: KeyConfigInputs {
            delete: true,
            ..Default::default()
        },
        ..Default::default()
    };
    m.update_with(MenuInputs::default(), frame(s, k, &p, &[]), cap, 0.016)
}

fn backspace(m: &mut PauseMenu, s: &Settings, k: &Keymap) -> Option<PauseAction> {
    let p = PadMap::default();
    let cap = CaptureInputs {
        kc: KeyConfigInputs {
            backspace: true,
            ..Default::default()
        },
        ..Default::default()
    };
    m.update_with(MenuInputs::default(), frame(s, k, &p, &[]), cap, 0.016)
}

#[test]
fn entering_key_config_seeds_staging_from_current_keymap() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let mut k = Keymap::default();
    k.overrides[ACTION_LEFT as usize - 1] = Some(KeyboardKey::KEY_W);
    open_to_key_config(&mut m, &s, &k);
    assert_eq!(m.view, View::KeyConfig);
    let state = m.key_config.as_ref().expect("key_config initialized");
    assert_eq!(state.action_index, 0);
    assert_eq!(
        state.staging.overrides[ACTION_LEFT as usize - 1],
        Some(KeyboardKey::KEY_W)
    );
}

#[test]
fn capturing_every_action_emits_set_keymap_and_returns_to_tester() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    open_to_key_config(&mut m, &s, &k);
    let captures = [
        KeyboardKey::KEY_A,
        KeyboardKey::KEY_D,
        KeyboardKey::KEY_W,
        KeyboardKey::KEY_S,
        KeyboardKey::KEY_J,
        KeyboardKey::KEY_K,
        KeyboardKey::KEY_L,
        KeyboardKey::KEY_V,
        KeyboardKey::KEY_Q,
        KeyboardKey::KEY_E,
        KeyboardKey::KEY_H,
    ];
    assert_eq!(captures.len(), ACTION_COUNT);
    assert_eq!(captures.len(), ACTION_COUNT);
    for key in &captures[..ACTION_COUNT - 1] {
        assert_eq!(capture(&mut m, &s, &k, *key), None);
    }
    let final_action = capture(&mut m, &s, &k, captures[ACTION_COUNT - 1]);
    match final_action {
        Some(PauseAction::SetKeymap(km)) => {
            for (i, key) in captures.iter().enumerate() {
                assert_eq!(km.overrides[i], Some(*key));
            }
        }
        other => panic!("expected SetKeymap, got {other:?}"),
    }
    assert_eq!(m.view, View::InputTester);
    assert!(m.key_config.is_none());
}

#[test]
fn toggle_during_key_config_cancels_capture_only() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    open_to_key_config(&mut m, &s, &k);
    capture(&mut m, &s, &k, KeyboardKey::KEY_W);
    let action = step(&mut m, &s, &k, toggle());
    assert_eq!(action, None, "toggle in KeyConfig should not emit anything");
    // Cancel climbs to InputMenu, not the Tester.
    assert_eq!(m.view, View::InputMenu);
    assert!(m.key_config.is_none());
    assert!(m.open, "menu stays open; only the capture was abandoned");
}

#[test]
fn duplicate_key_press_is_rejected_and_keeps_player_on_current_action() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    open_to_key_config(&mut m, &s, &k);

    capture(&mut m, &s, &k, KeyboardKey::KEY_W);
    let state = m.key_config.as_ref().unwrap();
    assert_eq!(state.action_index, 1);
    assert_eq!(state.staging.overrides[0], Some(KeyboardKey::KEY_W));

    let action = capture(&mut m, &s, &k, KeyboardKey::KEY_W);
    assert_eq!(action, None);
    let state = m.key_config.as_ref().unwrap();
    assert_eq!(state.action_index, 1);
    assert_eq!(state.staging.overrides[1], None);
}

#[test]
fn backspace_undoes_last_capture_and_steps_back_one_action() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    open_to_key_config(&mut m, &s, &k);
    capture(&mut m, &s, &k, KeyboardKey::KEY_A);
    capture(&mut m, &s, &k, KeyboardKey::KEY_D);

    let action = backspace(&mut m, &s, &k);
    assert_eq!(action, None);
    let state = m.key_config.as_ref().unwrap();
    assert_eq!(state.action_index, 1);
    assert_eq!(state.staging.overrides[0], Some(KeyboardKey::KEY_A));
    assert_eq!(state.staging.overrides[1], None);
}

#[test]
fn backspace_at_first_action_is_a_noop() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    open_to_key_config(&mut m, &s, &k);
    let action = backspace(&mut m, &s, &k);
    assert_eq!(action, None);
    let state = m.key_config.as_ref().unwrap();
    assert_eq!(state.action_index, 0);
    assert!(state.staging.overrides.iter().all(|s| s.is_none()));
}

#[test]
fn delete_during_key_config_emits_default_keymap() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let mut k = Keymap::default();
    k.overrides[0] = Some(KeyboardKey::KEY_W);
    open_to_key_config(&mut m, &s, &k);
    // Partial staging must not leak into the reset result.
    capture(&mut m, &s, &k, KeyboardKey::KEY_A);
    match delete(&mut m, &s, &k) {
        Some(PauseAction::SetKeymap(km)) => assert_eq!(km, Keymap::default()),
        other => panic!("expected SetKeymap(default), got {other:?}"),
    }
    assert_eq!(m.view, View::InputTester);
    assert!(m.key_config.is_none());
}
