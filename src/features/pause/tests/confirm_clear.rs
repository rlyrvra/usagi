//! features/pause/tests/confirm_clear.rs (v2.0)
//!
//! The dialog defaults to "No, cancel" so a stray Enter can't wipe a save.
//! 3 tests.

use super::*;

#[test]
fn confirm_clear_defaults_to_no_and_cancels_on_btn1() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    step(&mut m, &s, &k, toggle());
    for _ in 0..item_clear_0() {
        step(&mut m, &s, &k, down());
    }
    assert_eq!(m.top_selected, item_clear_0());
    assert_eq!(step(&mut m, &s, &k, btn1()), None);
    assert_eq!(m.view, View::ConfirmClearSave);
    assert_eq!(m.confirm_selected, 0);
    assert_eq!(step(&mut m, &s, &k, btn1()), None);
    assert_eq!(m.view, View::Top);
}

#[test]
fn confirm_clear_yes_emits_clear_save() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    step(&mut m, &s, &k, toggle());
    for _ in 0..item_clear_0() {
        step(&mut m, &s, &k, down());
    }
    step(&mut m, &s, &k, btn1());
    step(&mut m, &s, &k, down());
    assert_eq!(m.confirm_selected, 1);
    assert_eq!(step(&mut m, &s, &k, btn1()), Some(PauseAction::ClearSave));
    assert_eq!(m.view, View::Top);
}

#[test]
fn btn2_in_confirm_returns_to_top() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    step(&mut m, &s, &k, toggle());
    for _ in 0..item_clear_0() {
        step(&mut m, &s, &k, down());
    }
    step(&mut m, &s, &k, btn1());
    assert_eq!(m.view, View::ConfirmClearSave);
    assert_eq!(step(&mut m, &s, &k, btn2()), None);
    assert_eq!(m.view, View::Top);
}
