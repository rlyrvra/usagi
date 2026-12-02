//! core/input/tests/touch.rs (v1.1)
//!
//! `TouchEdgeTracker` snapshot/prev semantics, `InputState` touch accessors
//! with a directly-constructed state, and the `InputSwallow` touch-bit mask.
//! Descendant privacy on `InputState` / `InputSwallow` fields lets these
//! construct literals without visibility widening. 6 tests.

use crate::input::{InputState, InputSwallow, MAX_TOUCHES, TouchEdgeTracker};

#[test]
fn touch_edge_tracker_starts_with_zero_prev() {
    let t = TouchEdgeTracker::new();
    assert_eq!(t.prev_held(), 0);
}

#[test]
fn touch_edge_tracker_snapshot_updates_prev() {
    let mut t = TouchEdgeTracker::new();
    t.snapshot(0b101);
    assert_eq!(t.prev_held(), 0b101);
    t.snapshot(0b010);
    assert_eq!(t.prev_held(), 0b010);
}

#[test]
fn input_state_touch_bits_and_positions() {
    let state = InputState {
        touch_count: 2,
        touch_positions: [
            (10, 20),
            (30, 40),
            (0, 0),
            (0, 0),
            (0, 0),
            (0, 0),
            (0, 0),
            (0, 0),
            (0, 0),
            (0, 0),
        ],
        touch_held: 0b01,
        touch_pressed: 0b01,
        touch_released: 0,
        ..Default::default()
    };
    assert_eq!(state.touch_count(), 2);
    assert_eq!(state.touch_position(0), (10, 20));
    assert_eq!(state.touch_position(1), (30, 40));
    assert!(state.touch_held(0));
    assert!(!state.touch_held(1));
    assert!(state.touch_pressed(0));
    assert!(!state.touch_released(0));
}

#[test]
fn input_state_touch_accessors_are_false_out_of_range() {
    let state = InputState::default();
    // Above MAX_TOUCHES
    assert!(!state.touch_held(MAX_TOUCHES as u32));
    assert!(!state.touch_pressed(MAX_TOUCHES as u32));
    assert!(!state.touch_released(MAX_TOUCHES as u32));
    assert_eq!(state.touch_position(MAX_TOUCHES as u32), (0, 0));
    // No touches
    assert_eq!(state.touch_count(), 0);
}

#[test]
fn swallow_apply_masks_all_touch_bits() {
    let mut state = InputState {
        touch_held: 0b11,
        touch_pressed: 0b11,
        touch_released: 0b00,
        ..Default::default()
    };
    let swallow = InputSwallow {
        touch_held: 0b01,
        ..Default::default()
    };
    swallow.apply(&mut state);
    assert_eq!(state.touch_held, 0b10);
    assert_eq!(state.touch_pressed, 0b10);
    assert_eq!(state.touch_released, 0b00);
}

#[test]
fn swallow_update_capture_replaces_and_drain_intersects() {
    let mut swallow = InputSwallow::new();
    let state = InputState {
        touch_held: 0b11,
        ..Default::default()
    };
    // Capture: mask takes current held set.
    swallow.update(&state, true);
    assert_eq!(swallow.touch_held, 0b11);
    // Drain: a state with only bit 0 held shrinks the mask.
    let state2 = InputState {
        touch_held: 0b01,
        ..Default::default()
    };
    swallow.update(&state2, false);
    assert_eq!(swallow.touch_held, 0b01);
}
