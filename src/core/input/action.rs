//! core/input/action.rs (v1.1)
//!
//! Action IDs, display names, and the live-raylib action queries. The binding
//! table and the override/face-swap rules live in the parent (`mod.rs`); these
//! functions apply them. `is_valid_action` is test-facing but kept public for
//! future runtime validation.

use super::{
    AxisEdgeTracker, MAX_GAMEPADS, STICK_DEADZONE, binding, binding_keys, effective_face_buttons,
    pad_family,
};
use crate::keymap::Keymap;
use crate::pad_map::PadMap;
use sola_raylib::prelude::*;

// Action IDs. Stable integers; `setup_api` exposes them as `input.LEFT` etc.
pub const ACTION_LEFT: u32 = 1;
pub const ACTION_RIGHT: u32 = 2;
pub const ACTION_UP: u32 = 3;
pub const ACTION_DOWN: u32 = 4;
pub const ACTION_BTN1: u32 = 5;
pub const ACTION_BTN2: u32 = 6;
pub const ACTION_BTN3: u32 = 7;
pub const ACTION_BTN4: u32 = 8;
pub const ACTION_BTN5: u32 = 9;
pub const ACTION_BTN6: u32 = 10;
pub const ACTION_START: u32 = 11;

/// Display names for `ACTION_*`, indexed by `action - 1`. Must stay in lockstep
/// with `BINDINGS`, `pause::ACTION_COUNT`, and `keymap::ACTION_COUNT`.
pub const ACTION_NAMES: [&str; 11] = [
    "LEFT", "RIGHT", "UP", "DOWN", "BTN1", "BTN2", "BTN3", "BTN4", "BTN5", "BTN6", "START",
];

/// True for the exposed `ACTION_*` constants. Only tests consume it today;
/// kept public for future runtime validation.
#[allow(dead_code)]
pub fn is_valid_action(action: u32) -> bool {
    binding(action).is_some()
}

/// True while any source bound to `action` is held. See the module header for
/// the override-replaces and per-pad-family rules.
pub fn action_down(rl: &RaylibHandle, keymap: &Keymap, pad_map: &PadMap, action: u32) -> bool {
    if !rl.is_window_focused() {
        return false;
    }
    let Some(b) = binding(action) else {
        return false;
    };
    if let Some(k) = keymap.override_for(action) {
        if rl.is_key_down(k) {
            return true;
        }
    } else {
        for k in binding_keys(action) {
            if keymap.is_used_as_override(*k) {
                continue;
            }
            if rl.is_key_down(*k) {
                return true;
            }
        }
    }
    for pad in 0..MAX_GAMEPADS {
        if !rl.is_gamepad_available(pad) {
            continue;
        }
        if let Some(btn) = pad_map.override_for(action) {
            if rl.is_gamepad_button_down(pad, btn) {
                return true;
            }
        } else {
            let buttons = effective_face_buttons(action, pad_family(rl, pad));
            for btn in buttons {
                if pad_map.is_used_as_override(*btn) {
                    continue;
                }
                if rl.is_gamepad_button_down(pad, *btn) {
                    return true;
                }
            }
            for (axis, sign) in b.axes {
                let v = rl.get_gamepad_axis_movement(pad, *axis);
                if (*sign < 0 && v < -STICK_DEADZONE) || (*sign > 0 && v > STICK_DEADZONE) {
                    return true;
                }
            }
        }
    }
    false
}

/// True the frame any bound source transitions to pressed. For sticks,
/// "pressed" means crossing the deadzone since `axes` was last snapshotted.
pub fn action_pressed(
    rl: &RaylibHandle,
    keymap: &Keymap,
    pad_map: &PadMap,
    axes: &AxisEdgeTracker,
    action: u32,
) -> bool {
    if !rl.is_window_focused() {
        return false;
    }
    let Some(b) = binding(action) else {
        return false;
    };
    if let Some(k) = keymap.override_for(action) {
        if rl.is_key_pressed(k) {
            return true;
        }
    } else {
        for k in binding_keys(action) {
            if keymap.is_used_as_override(*k) {
                continue;
            }
            if rl.is_key_pressed(*k) {
                return true;
            }
        }
    }
    for pad in 0..MAX_GAMEPADS {
        if !rl.is_gamepad_available(pad) {
            continue;
        }
        if let Some(btn) = pad_map.override_for(action) {
            if rl.is_gamepad_button_pressed(pad, btn) {
                return true;
            }
        } else {
            let buttons = effective_face_buttons(action, pad_family(rl, pad));
            for btn in buttons {
                if pad_map.is_used_as_override(*btn) {
                    continue;
                }
                if rl.is_gamepad_button_pressed(pad, *btn) {
                    return true;
                }
            }
            for (axis, sign) in b.axes {
                let v = rl.get_gamepad_axis_movement(pad, *axis);
                let curr_past =
                    (*sign < 0 && v < -STICK_DEADZONE) || (*sign > 0 && v > STICK_DEADZONE);
                if curr_past && !axes.was_past(pad, *axis, *sign) {
                    return true;
                }
            }
        }
    }
    false
}

/// True the frame any bound source transitions to released. Sticks release
/// when they fall back inside the deadzone.
pub fn action_released(
    rl: &RaylibHandle,
    keymap: &Keymap,
    pad_map: &PadMap,
    axes: &AxisEdgeTracker,
    action: u32,
) -> bool {
    if !rl.is_window_focused() {
        return false;
    }
    let Some(b) = binding(action) else {
        return false;
    };
    if let Some(k) = keymap.override_for(action) {
        if rl.is_key_released(k) {
            return true;
        }
    } else {
        for k in binding_keys(action) {
            if keymap.is_used_as_override(*k) {
                continue;
            }
            if rl.is_key_released(*k) {
                return true;
            }
        }
    }
    for pad in 0..MAX_GAMEPADS {
        if !rl.is_gamepad_available(pad) {
            continue;
        }
        if let Some(btn) = pad_map.override_for(action) {
            if rl.is_gamepad_button_released(pad, btn) {
                return true;
            }
        } else {
            let buttons = effective_face_buttons(action, pad_family(rl, pad));
            for btn in buttons {
                if pad_map.is_used_as_override(*btn) {
                    continue;
                }
                if rl.is_gamepad_button_released(pad, *btn) {
                    return true;
                }
            }
            for (axis, sign) in b.axes {
                let v = rl.get_gamepad_axis_movement(pad, *axis);
                let curr_past =
                    (*sign < 0 && v < -STICK_DEADZONE) || (*sign > 0 && v > STICK_DEADZONE);
                if !curr_past && axes.was_past(pad, *axis, *sign) {
                    return true;
                }
            }
        }
    }
    false
}
