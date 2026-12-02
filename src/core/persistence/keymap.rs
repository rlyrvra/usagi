//! core/persistence/keymap.rs (v3.1)
//!
//! Per-game keyboard overrides, persisted beside save data (native file,
//! web localStorage). One override per action; an override replaces the
//! keyboard side of the binding entirely (Pico-8 "replace" semantics).
//! Gamepad and axis bindings stay at `input::BINDINGS` defaults.
//!
//! Invariants:
//! - `ACTION_COUNT` must move together with `pause::ACTION_COUNT` and
//!   `input::ACTION_NAMES`.
//! - Reserved keys (Esc/Enter/Delete/Backspace, F-keys, modifiers) are
//!   absent from `key_label`, so capture and hand-edited JSON can't bind
//!   them.
//! - Load is best-effort: any failure returns the default, never panics.
//! - Native writes are atomic (temp + rename).

use crate::game_id::GameId;
use sola_raylib::prelude::*;

#[cfg(not(target_os = "emscripten"))]
const KEYMAP_FILE: &str = "keymap.json";

/// Must match `pause::ACTION_COUNT` and `input::ACTION_NAMES.len()`.
const ACTION_COUNT: usize = 11;

/// `overrides[i]` corresponds to action id `i + 1`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Keymap {
    pub overrides: [Option<KeyboardKey>; ACTION_COUNT],
}

impl Default for Keymap {
    fn default() -> Self {
        Self {
            overrides: [None; ACTION_COUNT],
        }
    }
}

impl Keymap {
    pub fn override_for(&self, action: u32) -> Option<KeyboardKey> {
        let i = action.checked_sub(1)? as usize;
        self.overrides.get(i).copied().flatten()
    }

    /// True if `k` is claimed as any action's override. Lets the input
    /// layer suppress a default key whose physical key was remapped
    /// elsewhere, so each key fires only its current owner.
    pub fn is_used_as_override(&self, k: KeyboardKey) -> bool {
        self.overrides
            .iter()
            .any(|slot| matches!(slot, Some(x) if *x == k))
    }
}

pub fn load(game_id: &GameId) -> Keymap {
    let body = match read_blob(game_id) {
        Ok(Some(s)) => s,
        Ok(None) => return Keymap::default(),
        Err(e) => {
            crate::msg::warn!("keymap: read error: {e}; using defaults");
            return Keymap::default();
        }
    };
    let value: serde_json::Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            crate::msg::warn!("keymap: parse error: {e}; using defaults");
            return Keymap::default();
        }
    };
    parse(&value)
}

fn parse(value: &serde_json::Value) -> Keymap {
    let mut keymap = Keymap::default();
    let Some(obj) = value.get("overrides").and_then(|v| v.as_object()) else {
        return keymap;
    };
    for (action_name, key_value) in obj {
        let Some(action_idx) = crate::input::ACTION_NAMES
            .iter()
            .position(|n| n.eq_ignore_ascii_case(action_name))
        else {
            continue;
        };
        let Some(label) = key_value.as_str() else {
            continue;
        };
        if let Some(k) = key_from_label(label) {
            keymap.overrides[action_idx] = Some(k);
        }
    }
    keymap
}

pub fn write(game_id: &GameId, keymap: &Keymap) -> std::io::Result<()> {
    let mut overrides = serde_json::Map::new();
    for (i, slot) in keymap.overrides.iter().enumerate() {
        if let Some(key) = slot
            && let Some(label) = key_label(*key)
        {
            overrides.insert(
                crate::input::ACTION_NAMES[i].to_string(),
                serde_json::Value::String(label.to_string()),
            );
        }
    }
    let json = serde_json::json!({ "overrides": overrides });
    let body = serde_json::to_string_pretty(&json)
        .map_err(|e| std::io::Error::other(format!("serialize keymap: {e}")))?;
    write_blob(game_id, &body)
}

#[cfg(not(target_os = "emscripten"))]
pub fn keymap_path(game_id: &GameId) -> std::io::Result<std::path::PathBuf> {
    Ok(crate::save::save_dir(game_id)?.join(KEYMAP_FILE))
}

#[cfg(not(target_os = "emscripten"))]
fn read_blob(game_id: &GameId) -> std::io::Result<Option<String>> {
    let path = keymap_path(game_id)?;
    match std::fs::read_to_string(&path) {
        Ok(s) => Ok(Some(s)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(e),
    }
}

#[cfg(not(target_os = "emscripten"))]
fn write_blob(game_id: &GameId, body: &str) -> std::io::Result<()> {
    let path = keymap_path(game_id)?;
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
    crate::save::kv_read(&format!("usagi.keymap.{}", game_id.as_str()))
}

#[cfg(target_os = "emscripten")]
fn write_blob(game_id: &GameId, body: &str) -> std::io::Result<()> {
    crate::save::kv_write(&format!("usagi.keymap.{}", game_id.as_str()), body)
}

/// Stable, layout-independent label. `None` for keys outside the
/// supported capture set; callers must reject those during Key Config.
pub fn key_label(k: KeyboardKey) -> Option<&'static str> {
    Some(match k {
        KeyboardKey::KEY_A => "A",
        KeyboardKey::KEY_B => "B",
        KeyboardKey::KEY_C => "C",
        KeyboardKey::KEY_D => "D",
        KeyboardKey::KEY_E => "E",
        KeyboardKey::KEY_F => "F",
        KeyboardKey::KEY_G => "G",
        KeyboardKey::KEY_H => "H",
        KeyboardKey::KEY_I => "I",
        KeyboardKey::KEY_J => "J",
        KeyboardKey::KEY_K => "K",
        KeyboardKey::KEY_L => "L",
        KeyboardKey::KEY_M => "M",
        KeyboardKey::KEY_N => "N",
        KeyboardKey::KEY_O => "O",
        KeyboardKey::KEY_P => "P",
        KeyboardKey::KEY_Q => "Q",
        KeyboardKey::KEY_R => "R",
        KeyboardKey::KEY_S => "S",
        KeyboardKey::KEY_T => "T",
        KeyboardKey::KEY_U => "U",
        KeyboardKey::KEY_V => "V",
        KeyboardKey::KEY_W => "W",
        KeyboardKey::KEY_X => "X",
        KeyboardKey::KEY_Y => "Y",
        KeyboardKey::KEY_Z => "Z",
        KeyboardKey::KEY_ZERO => "0",
        KeyboardKey::KEY_ONE => "1",
        KeyboardKey::KEY_TWO => "2",
        KeyboardKey::KEY_THREE => "3",
        KeyboardKey::KEY_FOUR => "4",
        KeyboardKey::KEY_FIVE => "5",
        KeyboardKey::KEY_SIX => "6",
        KeyboardKey::KEY_SEVEN => "7",
        KeyboardKey::KEY_EIGHT => "8",
        KeyboardKey::KEY_NINE => "9",
        KeyboardKey::KEY_LEFT => "Left",
        KeyboardKey::KEY_RIGHT => "Right",
        KeyboardKey::KEY_UP => "Up",
        KeyboardKey::KEY_DOWN => "Down",
        KeyboardKey::KEY_SPACE => "Space",
        KeyboardKey::KEY_TAB => "Tab",
        KeyboardKey::KEY_PERIOD => "Period",
        KeyboardKey::KEY_COMMA => "Comma",
        KeyboardKey::KEY_SLASH => "Slash",
        KeyboardKey::KEY_APOSTROPHE => "Apostrophe",
        KeyboardKey::KEY_SEMICOLON => "Semicolon",
        KeyboardKey::KEY_MINUS => "Minus",
        KeyboardKey::KEY_EQUAL => "Equal",
        KeyboardKey::KEY_LEFT_BRACKET => "LeftBracket",
        KeyboardKey::KEY_RIGHT_BRACKET => "RightBracket",
        KeyboardKey::KEY_BACKSLASH => "Backslash",
        KeyboardKey::KEY_GRAVE => "Backtick",
        KeyboardKey::KEY_INSERT => "Insert",
        KeyboardKey::KEY_HOME => "Home",
        KeyboardKey::KEY_END => "End",
        KeyboardKey::KEY_PAGE_UP => "PageUp",
        KeyboardKey::KEY_PAGE_DOWN => "PageDown",
        _ => return None,
    })
}

/// Inverse of `key_label`. Anything outside the capture set returns
/// `None` so a hand-edited keymap.json can't smuggle in reserved keys.
pub fn key_from_label(label: &str) -> Option<KeyboardKey> {
    Some(match label {
        "A" => KeyboardKey::KEY_A,
        "B" => KeyboardKey::KEY_B,
        "C" => KeyboardKey::KEY_C,
        "D" => KeyboardKey::KEY_D,
        "E" => KeyboardKey::KEY_E,
        "F" => KeyboardKey::KEY_F,
        "G" => KeyboardKey::KEY_G,
        "H" => KeyboardKey::KEY_H,
        "I" => KeyboardKey::KEY_I,
        "J" => KeyboardKey::KEY_J,
        "K" => KeyboardKey::KEY_K,
        "L" => KeyboardKey::KEY_L,
        "M" => KeyboardKey::KEY_M,
        "N" => KeyboardKey::KEY_N,
        "O" => KeyboardKey::KEY_O,
        "P" => KeyboardKey::KEY_P,
        "Q" => KeyboardKey::KEY_Q,
        "R" => KeyboardKey::KEY_R,
        "S" => KeyboardKey::KEY_S,
        "T" => KeyboardKey::KEY_T,
        "U" => KeyboardKey::KEY_U,
        "V" => KeyboardKey::KEY_V,
        "W" => KeyboardKey::KEY_W,
        "X" => KeyboardKey::KEY_X,
        "Y" => KeyboardKey::KEY_Y,
        "Z" => KeyboardKey::KEY_Z,
        "0" => KeyboardKey::KEY_ZERO,
        "1" => KeyboardKey::KEY_ONE,
        "2" => KeyboardKey::KEY_TWO,
        "3" => KeyboardKey::KEY_THREE,
        "4" => KeyboardKey::KEY_FOUR,
        "5" => KeyboardKey::KEY_FIVE,
        "6" => KeyboardKey::KEY_SIX,
        "7" => KeyboardKey::KEY_SEVEN,
        "8" => KeyboardKey::KEY_EIGHT,
        "9" => KeyboardKey::KEY_NINE,
        "Left" => KeyboardKey::KEY_LEFT,
        "Right" => KeyboardKey::KEY_RIGHT,
        "Up" => KeyboardKey::KEY_UP,
        "Down" => KeyboardKey::KEY_DOWN,
        "Space" => KeyboardKey::KEY_SPACE,
        "Tab" => KeyboardKey::KEY_TAB,
        "Period" => KeyboardKey::KEY_PERIOD,
        "Comma" => KeyboardKey::KEY_COMMA,
        "Slash" => KeyboardKey::KEY_SLASH,
        "Apostrophe" => KeyboardKey::KEY_APOSTROPHE,
        "Semicolon" => KeyboardKey::KEY_SEMICOLON,
        "Minus" => KeyboardKey::KEY_MINUS,
        "Equal" => KeyboardKey::KEY_EQUAL,
        "LeftBracket" => KeyboardKey::KEY_LEFT_BRACKET,
        "RightBracket" => KeyboardKey::KEY_RIGHT_BRACKET,
        "Backslash" => KeyboardKey::KEY_BACKSLASH,
        "Backtick" => KeyboardKey::KEY_GRAVE,
        "Insert" => KeyboardKey::KEY_INSERT,
        "Home" => KeyboardKey::KEY_HOME,
        "End" => KeyboardKey::KEY_END,
        "PageUp" => KeyboardKey::KEY_PAGE_UP,
        "PageDown" => KeyboardKey::KEY_PAGE_DOWN,
        _ => return None,
    })
}

#[cfg(test)]
mod tests;
