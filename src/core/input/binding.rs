//! core/input/binding.rs (v1.1)
//!
//! Per-action keyboard/gamepad label columns for the Input Test table.
//! Mirrors `action_pressed`'s override-replaces-defaults rule on both sides.

use super::{
    ACTION_NAMES, BINDINGS, GamepadFamily, axis_label, binding_keys, button_label,
    effective_face_buttons, key_label,
};
use crate::keymap::Keymap;
use crate::pad_map::PadMap;

/// Per-action keyboard/gamepad binding strings for the Input Test table.
/// Mirrors `action_pressed`'s override-replaces-defaults rule on both sides.
pub fn binding_columns(
    keymap: &Keymap,
    pad_map: &PadMap,
    family: GamepadFamily,
) -> [(&'static str, String, String); 11] {
    let mut out: [(&'static str, String, String); 11] =
        std::array::from_fn(|i| (ACTION_NAMES[i], String::new(), String::new()));
    for (i, b) in BINDINGS.iter().enumerate() {
        let action = (i + 1) as u32;
        let kb = match keymap.override_for(action) {
            Some(k) => key_label(k).to_string(),
            None => binding_keys(action)
                .iter()
                .filter(|k| !keymap.is_used_as_override(**k))
                .map(|k| key_label(*k).to_string())
                .collect::<Vec<_>>()
                .join(", "),
        };
        // Dpad button and stick axis resolve to the same direction word, so
        // dedupe: the column reads "Left", not "Left, Left".
        let mut gp: Vec<String> = Vec::new();
        let push_unique = |gp: &mut Vec<String>, label: String| {
            if !gp.contains(&label) {
                gp.push(label);
            }
        };
        match pad_map.override_for(action) {
            Some(btn) => push_unique(&mut gp, button_label(btn, family).to_string()),
            None => {
                for btn in effective_face_buttons(action, family) {
                    if pad_map.is_used_as_override(*btn) {
                        continue;
                    }
                    push_unique(&mut gp, button_label(*btn, family).to_string());
                }
                for (axis, sign) in b.axes {
                    push_unique(&mut gp, axis_label(*axis, *sign).to_string());
                }
            }
        }
        out[i].1 = kb;
        out[i].2 = gp.join(", ");
    }
    out
}
