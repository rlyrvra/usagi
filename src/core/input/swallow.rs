//! core/input/swallow.rs (v1.1)
//!
//! Behavior for the pause-exit input mask. The `InputSwallow` struct lives in
//! the parent (tests read its private mask fields); capture replaces the mask
//! with the current down set, drain keeps only bits still held, and `apply`
//! zeros masked actions/keys/buttons including their released edges.

use super::{InputState, InputSwallow};

impl InputSwallow {
    pub fn new() -> Self {
        Self::default()
    }

    /// `capture=true` (pause open or just closed) replaces the mask with the
    /// current down set; `capture=false` drains, keeping only bits still down.
    pub fn update(&mut self, sampled: &InputState, capture: bool) {
        let actions = sampled.actions_down;
        let keys = sampled.keys_held;
        let ml = sampled.mouse_left_down;
        let mr = sampled.mouse_right_down;
        let mm = sampled.mouse_middle_down;
        let touch = sampled.touch_held_mask();
        if capture {
            self.actions = actions;
            self.keys = keys;
            self.mouse_left = ml;
            self.mouse_right = mr;
            self.mouse_middle = mm;
            self.touch_held = touch;
        } else {
            self.actions &= actions;
            self.keys &= keys;
            self.mouse_left &= ml;
            self.mouse_right &= mr;
            self.mouse_middle &= mm;
            self.touch_held &= touch;
        }
    }

    /// Zeros masked actions/keys/buttons. Released bits are masked too: the
    /// game never saw the press, so it must not see the release.
    pub fn apply(&self, state: &mut InputState) {
        let inv_actions = !self.actions;
        state.actions_down &= inv_actions;
        state.actions_pressed &= inv_actions;
        state.actions_released &= inv_actions;

        let inv_keys = !self.keys;
        state.keys_held &= inv_keys;
        state.keys_pressed &= inv_keys;
        state.keys_released &= inv_keys;

        if self.mouse_left {
            state.mouse_left_down = false;
            state.mouse_left_pressed = false;
            state.mouse_left_released = false;
        }
        if self.mouse_right {
            state.mouse_right_down = false;
            state.mouse_right_pressed = false;
            state.mouse_right_released = false;
        }
        if self.mouse_middle {
            state.mouse_middle_down = false;
            state.mouse_middle_pressed = false;
            state.mouse_middle_released = false;
        }

        let inv_touch = !self.touch_held;
        state.touch_held &= inv_touch;
        state.touch_pressed &= inv_touch;
        state.touch_released &= inv_touch;
    }
}
