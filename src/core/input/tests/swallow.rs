//! core/input/tests/swallow.rs (v2.0)
//!
//! The pause-exit mask: capture, drain-on-release, held-only scope, and raw
//! key-bit masking. 4 tests. Phase 5 target: core/input/swallow.rs.

use crate::input::{ACTION_BTN1, ACTION_LEFT, InputState, InputSwallow};

/// Builds a snapshot where down/pressed/released all mirror `actions_down`,
/// which is enough to exercise the mask without a raylib handle.
fn sampled_with(actions_down: u32, keys_held: u128) -> InputState {
    InputState {
        actions_down,
        actions_pressed: actions_down,
        actions_released: actions_down,
        keys_held,
        keys_pressed: keys_held,
        keys_released: keys_held,
        ..InputState::default()
    }
}

#[test]
fn input_swallow_captures_held_actions_and_zeros_them() {
    let btn1_bit = 1u32 << (ACTION_BTN1 - 1);
    let mut sampled = sampled_with(btn1_bit, 0);
    let mut swallow = InputSwallow::new();
    swallow.update(&sampled, true);
    swallow.apply(&mut sampled);
    assert!(!sampled.action_down(ACTION_BTN1));
    assert!(!sampled.action_pressed(ACTION_BTN1));
    assert!(!sampled.action_released(ACTION_BTN1));
}

#[test]
fn input_swallow_drains_when_source_releases() {
    let btn1_bit = 1u32 << (ACTION_BTN1 - 1);
    let sampled = sampled_with(btn1_bit, 0);
    let mut swallow = InputSwallow::new();
    swallow.update(&sampled, true);

    // Frame 2: still holding, stays masked.
    let still_held = sampled_with(btn1_bit, 0);
    swallow.update(&still_held, false);
    assert_eq!(swallow.actions, btn1_bit);

    // Frame 3: released, mask drains.
    let released = sampled_with(0, 0);
    swallow.update(&released, false);
    assert_eq!(swallow.actions, 0);

    // Frame 4: fresh press passes through.
    let mut new_press = sampled_with(btn1_bit, 0);
    swallow.update(&new_press, false);
    swallow.apply(&mut new_press);
    assert!(new_press.action_pressed(ACTION_BTN1));
}

#[test]
fn input_swallow_only_masks_currently_held_inputs() {
    let btn1_bit = 1u32 << (ACTION_BTN1 - 1);
    let left_bit = 1u32 << (ACTION_LEFT - 1);

    // Player holds BTN1 to close the menu; nothing else is down.
    let mut close_frame = sampled_with(btn1_bit, 0);
    let mut swallow = InputSwallow::new();
    swallow.update(&close_frame, true);
    swallow.apply(&mut close_frame);

    // Next frame: BTN1 still held, but they tap LEFT to move.
    let mut next = sampled_with(btn1_bit | left_bit, 0);
    swallow.update(&next, false);
    swallow.apply(&mut next);
    assert!(!next.action_pressed(ACTION_BTN1));
    assert!(next.action_pressed(ACTION_LEFT));
}

/// Raw `input.key_*` reads need masking too, so a game polling keys directly
/// doesn't see the close key fire.
#[test]
fn input_swallow_masks_key_table_bits() {
    let mut sampled = sampled_with(0, 0b101);
    let mut swallow = InputSwallow::new();
    swallow.update(&sampled, true);
    swallow.apply(&mut sampled);
    assert_eq!(sampled.keys_held, 0);
    assert_eq!(sampled.keys_pressed, 0);
    assert_eq!(sampled.keys_released, 0);
}
