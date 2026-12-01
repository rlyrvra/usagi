//! core/persistence/pad_map.rs (v3.0)
//!
//! Per-game gamepad overrides for BTN1–BTN6. Mirror of `keymap.rs`:
//! one override per action, stored beside save data as `pad_map.json`
//! (web: same localStorage shim). Directional actions stay on dpad +
//! left stick and are not remappable here.
//!
//! Override replaces the gamepad side of the binding entirely: when set,
//! the default face buttons for that action no longer fire, and the
//! Nintendo south/east swap does not apply (the player picked a specific
//! physical button).
//!
//! Canonical JSON names are family-agnostic positional labels
//! (FaceDown/FaceRight/...); display labels come from
//! `input::button_label`, which is family-aware.

use crate::game_id::GameId;
use crate::input::{ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4, ACTION_BTN5, ACTION_BTN6};
use sola_raylib::prelude::*;

#[cfg(not(target_os = "emscripten"))]
const PAD_MAP_FILE: &str = "pad_map.json";

/// One slot per remappable action. Index 0..=5 = BTN1..BTN6.
pub const PAD_OVERRIDE_COUNT: usize = 6;

/// Action ids the pad config screen iterates. Order matches `overrides`.
pub const PAD_ACTIONS: [u32; PAD_OVERRIDE_COUNT] = [
    ACTION_BTN1,
    ACTION_BTN2,
    ACTION_BTN3,
    ACTION_BTN4,
    ACTION_BTN5,
    ACTION_BTN6,
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PadMap {
    pub overrides: [Option<GamepadButton>; PAD_OVERRIDE_COUNT],
}

impl Default for PadMap {
    fn default() -> Self {
        Self {
            overrides: [None; PAD_OVERRIDE_COUNT],
        }
    }
}

/// Translates `ACTION_BTN*` into an override slot. `None` for any other
/// action, so directionals skip the override path entirely.
pub fn slot_for_action(action: u32) -> Option<usize> {
    PAD_ACTIONS.iter().position(|a| *a == action)
}

impl PadMap {
    pub fn override_for(&self, action: u32) -> Option<GamepadButton> {
        let i = slot_for_action(action)?;
        self.overrides.get(i).copied().flatten()
    }

    pub fn is_used_as_override(&self, b: GamepadButton) -> bool {
        self.overrides
            .iter()
            .any(|slot| matches!(slot, Some(x) if *x == b))
    }
}

pub fn load(game_id: &GameId) -> PadMap {
    let body = match read_blob(game_id) {
        Ok(Some(s)) => s,
        Ok(None) => return PadMap::default(),
        Err(e) => {
            crate::msg::warn!("pad_map: read error: {e}; using defaults");
            return PadMap::default();
        }
    };
    let value: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            crate::msg::warn!("pad_map: parse error: {e}; using defaults");
            return PadMap::default();
        }
    };
    parse(&value)
}

fn parse(value: &serde_json::Value) -> PadMap {
    let mut pad_map = PadMap::default();
    let Some(obj) = value.get("overrides").and_then(|v| v.as_object()) else {
        return pad_map;
    };
    for (action_name, btn_value) in obj {
        let Some(slot) = PAD_ACTIONS.iter().position(|a| {
            crate::input::ACTION_NAMES[*a as usize - 1].eq_ignore_ascii_case(action_name)
        }) else {
            continue;
        };
        let Some(label) = btn_value.as_str() else {
            continue;
        };
        if let Some(b) = button_from_canonical(label) {
            pad_map.overrides[slot] = Some(b);
        }
    }
    pad_map
}

pub fn write(game_id: &GameId, pad_map: &PadMap) -> std::io::Result<()> {
    let mut overrides = serde_json::Map::new();
    for (i, slot) in pad_map.overrides.iter().enumerate() {
        if let Some(b) = slot
            && let Some(label) = button_canonical(*b)
        {
            let action = PAD_ACTIONS[i];
            overrides.insert(
                crate::input::ACTION_NAMES[action as usize - 1].to_string(),
                serde_json::Value::String(label.to_string()),
            );
        }
    }
    let json = serde_json::json!({ "overrides": overrides });
    let body = serde_json::to_string_pretty(&json)
        .map_err(|e| std::io::Error::other(format!("serialize pad_map: {e}")))?;
    write_blob(game_id, &body)
}

#[cfg(not(target_os = "emscripten"))]
pub fn pad_map_path(game_id: &GameId) -> std::io::Result<std::path::PathBuf> {
    Ok(crate::save::save_dir(game_id)?.join(PAD_MAP_FILE))
}

#[cfg(not(target_os = "emscripten"))]
fn read_blob(game_id: &GameId) -> std::io::Result<Option<String>> {
    let path = pad_map_path(game_id)?;
    match std::fs::read_to_string(&path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(not(target_os = "emscripten"))]
fn write_blob(game_id: &GameId, body: &str) -> std::io::Result<()> {
    let path = pad_map_path(game_id)?;
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, body)?;
    std::fs::rename(&tmp, &path)?;
    Ok(())
}

#[cfg(target_os = "emscripten")]
fn read_blob(game_id: &GameId) -> std::io::Result<Option<String>> {
    crate::save::kv_read(&format!("usagi.pad_map.{}", game_id.as_str()))
}

#[cfg(target_os = "emscripten")]
fn write_blob(game_id: &GameId, body: &str) -> std::io::Result<()> {
    crate::save::kv_write(&format!("usagi.pad_map.{}", game_id.as_str()), body)
}

/// Buttons the pad config flow accepts: 4 right-side face buttons + 4
/// shoulder/trigger positions. Dpad, thumb clicks, and middle
/// (Start/Select/Home) buttons are excluded so capture can't bind a
/// navigation button or something the directionals already own.
pub const BINDABLE_BUTTONS: &[GamepadButton] = &[
    GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_LEFT,
    GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_1,
    GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_2,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1,
    GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_2,
];

/// Family-agnostic positional name used in `pad_map.json`, so the same
/// JSON works regardless of which gamepad family the player saved with.
pub fn button_canonical(b: GamepadButton) -> Option<&'static str> {
    Some(match b {
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN => "FaceDown",
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT => "FaceRight",
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP => "FaceUp",
        GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_LEFT => "FaceLeft",
        GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_1 => "L1",
        GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_2 => "L2",
        GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1 => "R1",
        GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_2 => "R2",
        _ => return None,
    })
}

pub fn button_from_canonical(label: &str) -> Option<GamepadButton> {
    Some(match label {
        "FaceDown" => GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN,
        "FaceRight" => GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT,
        "FaceUp" => GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP,
        "FaceLeft" => GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_LEFT,
        "L1" => GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_1,
        "L2" => GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_2,
        "R1" => GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1,
        "R2" => GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_2,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
