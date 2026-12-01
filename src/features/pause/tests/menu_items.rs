//! features/pause/tests/menu_items.rs (v2.0)
//!
//! Lua-registered rows sit between Continue and Settings and shift every
//! following static row. 3 tests.

use super::*;
use crate::pause::top;

fn step_with_menu_items(
    m: &mut PauseMenu,
    s: &Settings,
    k: &Keymap,
    menu_items: &[String],
    inputs: MenuInputs,
) -> Option<PauseAction> {
    let p = PadMap::default();
    m.update_with(
        inputs,
        frame(s, k, &p, menu_items),
        CaptureInputs::default(),
        0.016,
    )
}

/// Open, walk to `row` in Top, press BTN1.
fn btn1_top_at(
    m: &mut PauseMenu,
    s: &Settings,
    k: &Keymap,
    menu_items: &[String],
    row: usize,
) -> Option<PauseAction> {
    step_with_menu_items(m, s, k, menu_items, toggle());
    for _ in 0..row {
        step_with_menu_items(m, s, k, menu_items, down());
    }
    assert_eq!(m.top_selected, row);
    step_with_menu_items(m, s, k, menu_items, btn1())
}

#[test]
fn registered_menu_item_sits_between_continue_and_settings() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let items = vec!["Title Screen".to_string()];

    assert_eq!(
        btn1_top_at(&mut m, &s, &k, &items, 1),
        Some(PauseAction::FireMenuItem(0)),
    );
    // The pure transition doesn't auto-close; the session does.
    assert!(m.open);
    assert_eq!(m.view, View::Top);

    let mut m = PauseMenu::new();
    assert_eq!(btn1_top_at(&mut m, &s, &k, &items, 2), None);
    assert_eq!(m.view, View::SettingsMenu);
}

#[test]
fn multiple_registered_items_fire_with_correct_indices() {
    let s = Settings::default();
    let k = Keymap::default();
    let items = vec![
        "Title Screen".to_string(),
        "Skip Level".to_string(),
        "Restart Run".to_string(),
    ];
    for (row, expected_idx) in [(1, 0), (2, 1), (3, 2)] {
        let mut m = PauseMenu::new();
        assert_eq!(
            btn1_top_at(&mut m, &s, &k, &items, row),
            Some(PauseAction::FireMenuItem(expected_idx)),
        );
    }
}

#[test]
fn top_row_count_grows_with_registered_items() {
    let mut m = PauseMenu::new();
    let s = Settings::default();
    let k = Keymap::default();
    let items = vec!["A".to_string(), "B".to_string()];
    step_with_menu_items(&mut m, &s, &k, &items, toggle());

    step_with_menu_items(&mut m, &s, &k, &items, up());
    let expected_last = top::top_count(items.len()) - 1;
    assert_eq!(m.top_selected, expected_last);

    step_with_menu_items(&mut m, &s, &k, &items, down());
    assert_eq!(m.top_selected, 0);
}
