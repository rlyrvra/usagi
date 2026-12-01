//! core/input/axis.rs (v1.1)
//!
//! Previous-frame left-stick snapshot for edge detection. `snapshot` must run
//! once per frame *after* that frame's press/release reads. `STICK_DEADZONE`
//! stays in the parent: action and source-detection reads share it.

use super::{MAX_GAMEPADS, STICK_DEADZONE};
use sola_raylib::prelude::*;

/// Previous frame's left-stick values, `[pad][0] = LEFT_X`, `[pad][1] = LEFT_Y`.
/// `action_pressed` / `action_released` edge-detect the live reading against
/// this so the stick navigates menus like the d-pad.
///
/// `snapshot` must run once per frame *after* that frame's press/release reads,
/// so the stored values mean "what was true at frame end".
pub struct AxisEdgeTracker {
    prev: [[f32; 2]; MAX_GAMEPADS as usize],
}

impl AxisEdgeTracker {
    pub fn new() -> Self {
        Self {
            prev: [[0.0; 2]; MAX_GAMEPADS as usize],
        }
    }

    fn axis_idx(axis: GamepadAxis) -> Option<usize> {
        match axis {
            GamepadAxis::GAMEPAD_AXIS_LEFT_X => Some(0),
            GamepadAxis::GAMEPAD_AXIS_LEFT_Y => Some(1),
            _ => None,
        }
    }

    pub(super) fn was_past(&self, pad: i32, axis: GamepadAxis, sign: i8) -> bool {
        let Some(i) = Self::axis_idx(axis) else {
            return false;
        };
        let v = self.prev[pad as usize][i];
        (sign < 0 && v < -STICK_DEADZONE) || (sign > 0 && v > STICK_DEADZONE)
    }

    pub fn snapshot(&mut self, rl: &RaylibHandle) {
        for pad in 0..MAX_GAMEPADS {
            let idx = pad as usize;
            if rl.is_gamepad_available(pad) {
                self.prev[idx][0] =
                    rl.get_gamepad_axis_movement(pad, GamepadAxis::GAMEPAD_AXIS_LEFT_X);
                self.prev[idx][1] =
                    rl.get_gamepad_axis_movement(pad, GamepadAxis::GAMEPAD_AXIS_LEFT_Y);
            } else {
                self.prev[idx] = [0.0; 2];
            }
        }
    }
}

impl Default for AxisEdgeTracker {
    fn default() -> Self {
        Self::new()
    }
}
