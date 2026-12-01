//! features/pause/tests/input_menu.rs (v2.0)
//!
//! Input sub-menu entry, and the rule that the Tester does not consume
//! BTN1/BTN2 — they are the inputs being tested. 2 tests.

use super::*;
use crate::pause::input_menu::INPUT_ITEM_TEST;

#[test]
fn input_lands_on_input_menu_and_btn2_returns_to_settings() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    enter_input_menu(&mut m, &s, &k);
    assert_eq!(m.input_menu_selected, INPUT_ITEM_TEST);
    step(&mut m, &s, &k, btn2());
    assert_eq!(m.view, View::SettingsMenu);
}

#[test]
fn input_menu_test_enters_tester_and_buttons_are_not_consumed() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    enter_input_menu(&mut m, &s, &k);
    step(&mut m, &s, &k, btn1());
    assert_eq!(m.view, View::InputTester);

    step(&mut m, &s, &k, btn1());
    assert_eq!(m.view, View::InputTester);
    step(&mut m, &s, &k, btn2());
    assert_eq!(m.view, View::InputTester);

    // Toggle climbs one level, not all the way out.
    let action = step(&mut m, &s, &k, toggle());
    assert_eq!(action, None);
    assert_eq!(m.view, View::InputMenu);
    assert!(m.open);
}
