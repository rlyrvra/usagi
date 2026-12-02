//! core/input/tests/action.rs (v2.2)
//!
//! Action-ID validity and the "every action has a source" guarantee. 3 tests.
//! Phase 5 target: core/input/action.rs.

use crate::input::{
    ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4, ACTION_BTN5, ACTION_BTN6, ACTION_DOWN,
    ACTION_LEFT, ACTION_NAMES, ACTION_RIGHT, ACTION_START, ACTION_UP, BINDINGS, is_valid_action,
};

#[test]
fn all_known_actions_are_valid() {
    for a in [
        ACTION_LEFT,
        ACTION_RIGHT,
        ACTION_UP,
        ACTION_DOWN,
        ACTION_BTN1,
        ACTION_BTN2,
        ACTION_BTN3,
        ACTION_BTN4,
        ACTION_BTN5,
        ACTION_BTN6,
        ACTION_START,
    ] {
        assert!(is_valid_action(a), "action {a} should be valid");
    }
}

#[test]
fn unknown_actions_are_not_valid() {
    assert!(!is_valid_action(0));
    // Boundary derived from ACTION_NAMES so adding an action can't silently
    // invalidate the "one past the max is invalid" contract.
    let one_past = ACTION_NAMES.len() as u32 + 1;
    assert!(
        !is_valid_action(one_past),
        "action id {one_past} (one past max) should be invalid"
    );
    assert!(!is_valid_action(99));
    assert!(!is_valid_action(u32::MAX));
}

/// An action with no bindings could never fire, so `action_down` /
/// `action_pressed` would be permanently false for it.
#[test]
fn every_action_has_at_least_one_binding() {
    for (i, b) in BINDINGS.iter().enumerate() {
        assert!(
            !b.keys.is_empty() || !b.buttons.is_empty() || !b.axes.is_empty(),
            "action {} has no bindings",
            i + 1
        );
    }
}
