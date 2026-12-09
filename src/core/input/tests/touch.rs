//! core/input/tests/touch.rs (v2.0)
//!
//! `InputState` touch accessors with directly-constructed states (1-based
//! Lua indexing, occupied-through-release slots, gap-friendly reads) and the
//! `InputSwallow` touch-bit mask. The `FingerTracker` state machine itself
//! is tested in `core/input/touch.rs`. Descendant privacy on `InputState` /
//! `InputSwallow` fields lets these construct literals without visibility
//! widening. 6 tests.

use crate::input::{InputState, InputSwallow, MAX_TOUCHES};

/// 8 `(0, 0)` pairs — the empty-slot tail for position literals.
const EMPTY_SLOTS: [(i32, i32); MAX_TOUCHES] = [(0, 0); MAX_TOUCHES];

#[test]
fn input_state_touch_reads_are_one_based() {
    let mut positions = EMPTY_SLOTS;
    positions[0] = (10, 20); // slot 1: held finger
    positions[1] = (30, 40); // slot 2: lifted this frame, last position kept
    let state = InputState {
        touch_count: 1,
        touch_positions: positions,
        touch_held: 0b01,
        touch_pressed: 0b01,
        touch_released: 0b10,
        ..Default::default()
    };
    assert_eq!(state.touch_count(), 1);
    // Slot 1 (Lua index 1): held and pressed.
    assert_eq!(state.touch_position(1), Some((10, 20)));
    assert!(state.touch_held(1));
    assert!(state.touch_pressed(1));
    assert!(!state.touch_released(1));
    // Slot 2 (Lua index 2): released with last position still readable.
    assert_eq!(state.touch_position(2), Some((30, 40)));
    assert!(!state.touch_held(2));
    assert!(state.touch_released(2));
}

#[test]
fn input_state_touch_accessors_read_empty_and_out_of_range() {
    let state = InputState::default();
    // No touches at all.
    assert_eq!(state.touch_position(1), None);
    assert_eq!(state.touch_count(), 0);
    // The API is 1-based: index 0 is out of range, not the first finger.
    assert_eq!(state.touch_position(0), None);
    assert!(!state.touch_held(0));
    assert!(!state.touch_pressed(0));
    assert!(!state.touch_released(0));
    // One past MAX_TOUCHES reads as no touch, same as an unknown action.
    let past = (MAX_TOUCHES as u32) + 1;
    assert_eq!(state.touch_position(past), None);
    assert!(!state.touch_held(past));
    assert!(!state.touch_pressed(past));
    assert!(!state.touch_released(past));
}

#[test]
fn input_state_touch_position_needs_an_edge_bit() {
    // A stored position without any held/pressed/released bit reads as an
    // empty slot — that is the shape swallow-masking leaves behind.
    let mut positions = EMPTY_SLOTS;
    positions[0] = (10, 20);
    let state = InputState {
        touch_positions: positions,
        ..Default::default()
    };
    assert_eq!(state.touch_position(1), None);
    assert!(!state.touch_held(1));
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
    // The swallowed slot reads empty to Lua, position and all; the
    // surviving slot keeps reporting (its position is the default zero
    // pair because this literal sets no positions).
    assert_eq!(state.touch_position(1), None);
    assert_eq!(state.touch_position(2), Some((0, 0)));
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

#[test]
fn touch_held_mask_is_the_raw_slot_mask() {
    let state = InputState {
        touch_held: 0b1010,
        ..Default::default()
    };
    assert_eq!(state.touch_held_mask(), 0b1010);
}
