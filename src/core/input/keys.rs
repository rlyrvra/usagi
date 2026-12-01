//! core/input/keys.rs (v1.0)
//!
//! The Lua-visible direct-keyboard table (`input.KEY_*`). Escape hatch that
//! bypasses keymap and gamepad. Bit position = index here, so the table must
//! stay <=128 entries or the u128 bitmask must widen. `key_bit_index` stays in
//! the parent alongside the snapshot's private key bitmasks.

use sola_raylib::prelude::*;

/// Lua-visible key names and their raylib values. Single source of truth:
/// `setup_api` registers each as `input.<name>`, and `InputState::sample`
/// iterates this table to fill the per-frame bitmasks. Bit position = index
/// here, so the table must stay <=128 entries or the bitmask must widen.
///
/// This is the documented escape hatch for direct keyboard reads (dev hotkeys,
/// KB+M-only games). It deliberately bypasses `Keymap` and gamepad bindings;
/// remappable cross-device input should use the abstract actions.
///
/// Only common keys are exposed. Numpad, PrintScreen, etc. can be added on
/// demand. `KEY_BACKTICK` is the friendlier alias for raylib's `KEY_GRAVE`.
pub const KEY_TABLE: &[(&str, KeyboardKey)] = &[
    ("KEY_A", KeyboardKey::KEY_A),
    ("KEY_B", KeyboardKey::KEY_B),
    ("KEY_C", KeyboardKey::KEY_C),
    ("KEY_D", KeyboardKey::KEY_D),
    ("KEY_E", KeyboardKey::KEY_E),
    ("KEY_F", KeyboardKey::KEY_F),
    ("KEY_G", KeyboardKey::KEY_G),
    ("KEY_H", KeyboardKey::KEY_H),
    ("KEY_I", KeyboardKey::KEY_I),
    ("KEY_J", KeyboardKey::KEY_J),
    ("KEY_K", KeyboardKey::KEY_K),
    ("KEY_L", KeyboardKey::KEY_L),
    ("KEY_M", KeyboardKey::KEY_M),
    ("KEY_N", KeyboardKey::KEY_N),
    ("KEY_O", KeyboardKey::KEY_O),
    ("KEY_P", KeyboardKey::KEY_P),
    ("KEY_Q", KeyboardKey::KEY_Q),
    ("KEY_R", KeyboardKey::KEY_R),
    ("KEY_S", KeyboardKey::KEY_S),
    ("KEY_T", KeyboardKey::KEY_T),
    ("KEY_U", KeyboardKey::KEY_U),
    ("KEY_V", KeyboardKey::KEY_V),
    ("KEY_W", KeyboardKey::KEY_W),
    ("KEY_X", KeyboardKey::KEY_X),
    ("KEY_Y", KeyboardKey::KEY_Y),
    ("KEY_Z", KeyboardKey::KEY_Z),
    ("KEY_0", KeyboardKey::KEY_ZERO),
    ("KEY_1", KeyboardKey::KEY_ONE),
    ("KEY_2", KeyboardKey::KEY_TWO),
    ("KEY_3", KeyboardKey::KEY_THREE),
    ("KEY_4", KeyboardKey::KEY_FOUR),
    ("KEY_5", KeyboardKey::KEY_FIVE),
    ("KEY_6", KeyboardKey::KEY_SIX),
    ("KEY_7", KeyboardKey::KEY_SEVEN),
    ("KEY_8", KeyboardKey::KEY_EIGHT),
    ("KEY_9", KeyboardKey::KEY_NINE),
    ("KEY_F1", KeyboardKey::KEY_F1),
    ("KEY_F2", KeyboardKey::KEY_F2),
    ("KEY_F3", KeyboardKey::KEY_F3),
    ("KEY_F4", KeyboardKey::KEY_F4),
    ("KEY_F5", KeyboardKey::KEY_F5),
    ("KEY_F6", KeyboardKey::KEY_F6),
    ("KEY_F7", KeyboardKey::KEY_F7),
    ("KEY_F8", KeyboardKey::KEY_F8),
    ("KEY_F9", KeyboardKey::KEY_F9),
    ("KEY_F10", KeyboardKey::KEY_F10),
    ("KEY_F11", KeyboardKey::KEY_F11),
    ("KEY_F12", KeyboardKey::KEY_F12),
    ("KEY_SPACE", KeyboardKey::KEY_SPACE),
    ("KEY_ENTER", KeyboardKey::KEY_ENTER),
    ("KEY_ESCAPE", KeyboardKey::KEY_ESCAPE),
    ("KEY_TAB", KeyboardKey::KEY_TAB),
    ("KEY_BACKSPACE", KeyboardKey::KEY_BACKSPACE),
    ("KEY_DELETE", KeyboardKey::KEY_DELETE),
    // Prefixed so they don't collide with the abstract input.LEFT etc.
    ("KEY_LEFT", KeyboardKey::KEY_LEFT),
    ("KEY_RIGHT", KeyboardKey::KEY_RIGHT),
    ("KEY_UP", KeyboardKey::KEY_UP),
    ("KEY_DOWN", KeyboardKey::KEY_DOWN),
    ("KEY_LSHIFT", KeyboardKey::KEY_LEFT_SHIFT),
    ("KEY_RSHIFT", KeyboardKey::KEY_RIGHT_SHIFT),
    ("KEY_LCTRL", KeyboardKey::KEY_LEFT_CONTROL),
    ("KEY_RCTRL", KeyboardKey::KEY_RIGHT_CONTROL),
    ("KEY_LALT", KeyboardKey::KEY_LEFT_ALT),
    ("KEY_RALT", KeyboardKey::KEY_RIGHT_ALT),
    ("KEY_BACKTICK", KeyboardKey::KEY_GRAVE),
    ("KEY_MINUS", KeyboardKey::KEY_MINUS),
    ("KEY_EQUAL", KeyboardKey::KEY_EQUAL),
    ("KEY_LBRACKET", KeyboardKey::KEY_LEFT_BRACKET),
    ("KEY_RBRACKET", KeyboardKey::KEY_RIGHT_BRACKET),
    ("KEY_BACKSLASH", KeyboardKey::KEY_BACKSLASH),
    ("KEY_SEMICOLON", KeyboardKey::KEY_SEMICOLON),
    ("KEY_APOSTROPHE", KeyboardKey::KEY_APOSTROPHE),
    ("KEY_COMMA", KeyboardKey::KEY_COMMA),
    ("KEY_PERIOD", KeyboardKey::KEY_PERIOD),
    ("KEY_SLASH", KeyboardKey::KEY_SLASH),
];
