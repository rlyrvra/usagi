//! core/input/mapping.rs (v1.0)
//!
//! Primary-binding label per action/source, and which source fired this frame.
//! Both honor overrides and the suppress-overridden-defaults rule; gamepad
//! wins ties, and idle frames carry the prior source/pad forward.

use super::{
    BINDINGS, GamepadFamily, InputSource, MAX_GAMEPADS, STICK_DEADZONE, axis_label, binding,
    binding_keys, button_label, effective_face_buttons, key_label,
};
use crate::keymap::Keymap;
use crate::pad_map::PadMap;
use sola_raylib::prelude::*;

/// Primary binding label for `action` on `source`, honoring overrides and the
/// suppress-overridden-defaults rule. `None` for unknown actions or when every
/// default on that side has been claimed elsewhere.
pub fn mapping_for(
    action: u32,
    keymap: &Keymap,
    pad_map: &PadMap,
    source: InputSource,
    family: GamepadFamily,
) -> Option<&'static str> {
    let b = binding(action)?;
    match source {
        // Touch has no glyph: the overlay draws its own labels.
        InputSource::Touch => None,
        InputSource::Keyboard => {
            if let Some(k) = keymap.override_for(action) {
                return Some(key_label(k));
            }
            for k in binding_keys(action) {
                if !keymap.is_used_as_override(*k) {
                    return Some(key_label(*k));
                }
            }
            None
        }
        InputSource::Gamepad => {
            if let Some(btn) = pad_map.override_for(action) {
                return Some(button_label(btn, family));
            }
            let buttons = effective_face_buttons(action, family);
            for btn in buttons {
                if !pad_map.is_used_as_override(*btn) {
                    return Some(button_label(*btn, family));
                }
            }
            b.axes.first().map(|(axis, sign)| axis_label(*axis, *sign))
        }
    }
}

/// The source that fired any bound action this frame, plus the pad slot for
/// gamepad sources. Gamepad wins ties. When nothing bound fired, returns
/// `(prior, None)` so a stray Esc or F-key can't flip the indicator.
///
/// The slot is what lets glyph selection follow the pad actually in use when
/// several families are connected at once.
pub fn detect_source(
    rl: &RaylibHandle,
    keymap: &Keymap,
    pad_map: &PadMap,
    prior: InputSource,
    touch_held: u32,
) -> (InputSource, Option<i32>) {
    if !rl.is_window_focused() {
        return (prior, None);
    }
    // A held finger is the active source before anything else: on the touch
    // devices this exists for, no keyboard fires and the pad (if any) is not
    // in hand. The overlay injects the action bits itself; this only picks
    // the source label.
    if touch_held != 0 {
        return (InputSource::Touch, None);
    }
    for (i, b) in BINDINGS.iter().enumerate() {
        let action = (i + 1) as u32;
        for pad in 0..MAX_GAMEPADS {
            if !rl.is_gamepad_available(pad) {
                continue;
            }
            if let Some(btn) = pad_map.override_for(action) {
                if rl.is_gamepad_button_down(pad, btn) {
                    return (InputSource::Gamepad, Some(pad));
                }
            } else {
                for btn in b.buttons {
                    if pad_map.is_used_as_override(*btn) {
                        continue;
                    }
                    if rl.is_gamepad_button_down(pad, *btn) {
                        return (InputSource::Gamepad, Some(pad));
                    }
                }
                for (axis, sign) in b.axes {
                    let v = rl.get_gamepad_axis_movement(pad, *axis);
                    if (*sign < 0 && v < -STICK_DEADZONE) || (*sign > 0 && v > STICK_DEADZONE) {
                        return (InputSource::Gamepad, Some(pad));
                    }
                }
            }
        }
    }
    for i in 0..BINDINGS.len() {
        let action = (i + 1) as u32;
        if let Some(k) = keymap.override_for(action) {
            if rl.is_key_down(k) {
                return (InputSource::Keyboard, None);
            }
        } else {
            for k in binding_keys(action) {
                if keymap.is_used_as_override(*k) {
                    continue;
                }
                if rl.is_key_down(*k) {
                    return (InputSource::Keyboard, None);
                }
            }
        }
    }
    (prior, None)
}
