//! features/pause/tests/navigation.rs (v2.0)
//!
//! Open/close, Top wrap-around, close() reset, Reset/Quit rows, and the
//! one-level climb rule including gamepad Start outside PadConfig. 6 tests.

use super::*;
use crate::pause::top::{item_quit, item_reset, top_count};

fn item_reset_0() -> usize {
    item_reset(0)
}

#[cfg(not(target_os = "emscripten"))]
fn item_quit_0() -> usize {
    item_quit(0)
}

fn top_count_0() -> usize {
    top_count(0)
}

#[test]
fn toggle_opens_and_closes_menu() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();

    let action = step(&mut m, &s, &k, toggle());
    assert!(m.open);
    assert_eq!(m.view, View::Top);
    assert_eq!(action, None);

    let action = step(&mut m, &s, &k, toggle());
    assert!(!m.open);
    assert_eq!(action, Some(PauseAction::Resume));
}

#[test]
fn down_then_up_wraps_through_top_items() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    step(&mut m, &s, &k, toggle());
    step(&mut m, &s, &k, up());
    assert_eq!(m.top_selected, top_count_0() - 1);
    step(&mut m, &s, &k, down());
    assert_eq!(m.top_selected, 0);
}

#[test]
fn close_resets_open_and_view() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    step(&mut m, &s, &k, toggle());
    for _ in 0..item_clear_0() {
        step(&mut m, &s, &k, down());
    }
    step(&mut m, &s, &k, btn1());
    assert!(m.open);
    assert_eq!(m.view, View::ConfirmClearSave);

    m.close();
    assert!(!m.open);
    assert_eq!(m.view, View::Top);
}

#[test]
fn reset_and_quit_emit_their_actions() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    step(&mut m, &s, &k, toggle());
    for _ in 0..item_reset_0() {
        step(&mut m, &s, &k, down());
    }
    assert_eq!(step(&mut m, &s, &k, btn1()), Some(PauseAction::ResetGame));
    assert!(!m.open, "Reset Game should close the menu");

    // Web hides Quit, so the row and its action don't exist there.
    #[cfg(not(target_os = "emscripten"))]
    {
        step(&mut m, &s, &k, toggle());
        for _ in 0..item_quit_0() {
            step(&mut m, &s, &k, down());
        }
        assert_eq!(m.top_selected, item_quit_0());
        assert_eq!(step(&mut m, &s, &k, btn1()), Some(PauseAction::Quit));
    }
}

#[test]
fn toggle_climbs_one_level() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    enter_input_menu(&mut m, &s, &k);

    let action = step(&mut m, &s, &k, toggle());
    assert_eq!(action, None);
    assert_eq!(m.view, View::SettingsMenu);

    let action = step(&mut m, &s, &k, toggle());
    assert_eq!(action, None);
    assert_eq!(m.view, View::Top);

    let action = step(&mut m, &s, &k, toggle());
    assert!(!m.open);
    assert_eq!(action, Some(PauseAction::Resume));
}

#[test]
fn start_in_non_pad_views_keeps_climb_semantics() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let p = PadMap::default();

    step_with_pad(&mut m, &s, &k, &p, toggle());
    assert_eq!(
        step_with_pad(&mut m, &s, &k, &p, start()),
        Some(PauseAction::Resume),
    );
    assert!(!m.open);

    step_with_pad(&mut m, &s, &k, &p, toggle());
    for _ in 0..item_settings_0() {
        step_with_pad(&mut m, &s, &k, &p, down());
    }
    step_with_pad(&mut m, &s, &k, &p, btn1());
    assert_eq!(m.view, View::SettingsMenu);
    assert_eq!(step_with_pad(&mut m, &s, &k, &p, start()), None);
    assert_eq!(m.view, View::Top);
}
