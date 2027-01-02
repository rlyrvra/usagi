//! core/input/mod.rs (v4.8)
//!
//! Abstract input actions. Lua references actions by integer ID (`input.LEFT`);
//! each action is a union over keyboard keys, gamepad buttons, and analog-stick
//! directions. Sampled once per frame into an `InputState` snapshot shared with
//! Lua via `Rc<Cell<InputState>>`, so one closure registration covers `_init`,
//! `_update`, and `_draw`.
//!
//! Layout rule (Phase 5): public API lives in the concern files and is
//! re-exported here; every *private* item stays in this file. Descendant
//! modules — concerns and tests alike — reach parent-private items without
//! visibility widening. `InputState` and `InputSwallow` are defined here for
//! their private fields; their impls live in `state.rs` / `swallow.rs`.
//!
//! Invariants:
//! - Override-replaces semantics, per side: a `Keymap` override replaces the
//!   keyboard defaults, a `PadMap` override the gamepad defaults; a default
//!   claimed as another action's override is suppressed.
//! - Nintendo south/east swap: BTN1/BTN2 only, disabled when a PadMap override
//!   exists. Face family resolved per pad slot.
//! - `AxisEdgeTracker::snapshot` runs after the frame's press/release reads.
//! - `KEY_TABLE` <=128 entries (u128 mask); `BINDINGS` <=32 (u32 mask);
//!   `InputState.mapping` width tracks `BINDINGS` / `ACTION_NAMES`, which move
//!   together with `keymap::ACTION_COUNT` and `pause::ACTION_COUNT`.
//! - `STICK_DEADZONE` stays here because action, mapping, and axis all read it.

use sola_raylib::prelude::*;

mod action;
mod axis;
mod binding;
mod gamepad;
mod keys;
mod mapping;
mod mouse;
mod source;
mod state;
mod swallow;
mod touch;
mod touch_overlay;
#[cfg(test)]
pub(crate) use touch_overlay::{
    default_position,
    in_rect as touch_overlay_in_rect,
    window_cell,
};

pub use action::{
    ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4, ACTION_BTN5, ACTION_BTN6, ACTION_DOWN,
    ACTION_LEFT, ACTION_NAMES, ACTION_RIGHT, ACTION_START, ACTION_UP, action_down, action_pressed,
    action_released, is_valid_action,
};
pub use axis::AxisEdgeTracker;
pub use binding::binding_columns;
pub use gamepad::{
    GamepadFamily, GamepadProbe, MAX_GAMEPADS, button_label, current_gamepad_family,
};
pub use keys::KEY_TABLE;
pub use mapping::{detect_source, mapping_for};
pub use mouse::{
    MOUSE_LEFT, MOUSE_MIDDLE, MOUSE_RIGHT, point_in_game_area, screen_to_game, set_mouse_visible,
};
pub use source::InputSource;
pub use state::{SampleConfig, SampleContext, VirtualActions};
pub use touch::{FingerTracker, MAX_TOUCHES, RawTouch, TouchSlot};
pub use touch_overlay::TouchOverlay;

/// Analog-stick deadzone. Values within +/- this count as centered.
const STICK_DEADZONE: f32 = 0.3;

/// The keyboard keys, gamepad buttons, and analog-axis directions that all
/// count as "this action is pressed".
struct Binding {
    keys: &'static [KeyboardKey],
    buttons: &'static [GamepadButton],
    /// (axis, sign). Sign -1 = tilt negative, +1 = tilt positive; either
    /// direction past the deadzone triggers the action.
    axes: &'static [(GamepadAxis, i8)],
}

/// Indexed by `action_id - 1`. The source of truth for the input map: add a row
/// plus a matching `ACTION_*` constant and `is_valid_action` / `action_down` /
/// `action_pressed` pick it up automatically. Must stay <=32 rows (u32 mask).
///
/// PS1-style face layout:
///   BTN1 = Cross (south)    BTN2 = Circle (east)
///   BTN3 = Triangle (north) BTN4 = Square (west)
///   BTN5 = L1               BTN6 = R1
///
/// The Nintendo swap touches BTN1/BTN2 only. West/north and the shoulders sit
/// at the same physical positions across families, so they never swap.
const BINDINGS: [Binding; 11] = [
    // LEFT
    Binding {
        keys: &[KeyboardKey::KEY_LEFT, KeyboardKey::KEY_A],
        buttons: &[GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_LEFT],
        axes: &[(GamepadAxis::GAMEPAD_AXIS_LEFT_X, -1)],
    },
    // RIGHT
    Binding {
        keys: &[KeyboardKey::KEY_RIGHT, KeyboardKey::KEY_D],
        buttons: &[GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_RIGHT],
        axes: &[(GamepadAxis::GAMEPAD_AXIS_LEFT_X, 1)],
    },
    // UP
    Binding {
        keys: &[KeyboardKey::KEY_UP, KeyboardKey::KEY_W],
        buttons: &[GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_UP],
        axes: &[(GamepadAxis::GAMEPAD_AXIS_LEFT_Y, -1)],
    },
    // DOWN
    Binding {
        keys: &[KeyboardKey::KEY_DOWN, KeyboardKey::KEY_S],
        buttons: &[GamepadButton::GAMEPAD_BUTTON_LEFT_FACE_DOWN],
        axes: &[(GamepadAxis::GAMEPAD_AXIS_LEFT_Y, 1)],
    },
    // BTN1 (Cross / south)
    Binding {
        keys: &[KeyboardKey::KEY_Z, KeyboardKey::KEY_J],
        buttons: &[GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN],
        axes: &[],
    },
    // BTN2 (Circle / east)
    Binding {
        keys: &[KeyboardKey::KEY_X, KeyboardKey::KEY_K],
        buttons: &[GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT],
        axes: &[],
    },
    // BTN3 (Triangle / north)
    Binding {
        keys: &[KeyboardKey::KEY_C, KeyboardKey::KEY_L],
        buttons: &[GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_UP],
        axes: &[],
    },
    // BTN4 (Square / west)
    Binding {
        keys: &[KeyboardKey::KEY_V, KeyboardKey::KEY_U],
        buttons: &[GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_LEFT],
        axes: &[],
    },
    // BTN5 (L1 / LB / L)
    Binding {
        keys: &[KeyboardKey::KEY_Q, KeyboardKey::KEY_I],
        buttons: &[GamepadButton::GAMEPAD_BUTTON_LEFT_TRIGGER_1],
        axes: &[],
    },
    // BTN6 (R1 / RB / R)
    Binding {
        keys: &[KeyboardKey::KEY_E, KeyboardKey::KEY_O],
        buttons: &[GamepadButton::GAMEPAD_BUTTON_RIGHT_TRIGGER_1],
        axes: &[],
    },
    // START (Esc; gamepad Start). Esc is reserved (not bindable), so it
    // always fires; the gamepad Start button is a dedicated physical button
    // that can't be claimed elsewhere.
    Binding {
        keys: &[KeyboardKey::KEY_ESCAPE],
        buttons: &[GamepadButton::GAMEPAD_BUTTON_MIDDLE_RIGHT],
        axes: &[],
    },
];

fn binding(action: u32) -> Option<&'static Binding> {
    BINDINGS.get(action.checked_sub(1)? as usize)
}

/// The keyboard keys an action fires on: the project's `usagi.conf`
/// `bind_<action>` row when one was installed, else the built-in default row.
/// The pause menu's runtime remap (`Keymap` override) layers on top of
/// whichever defaults the project shipped, exactly as before.
fn binding_keys(action: u32) -> &'static [KeyboardKey] {
    let idx = match action.checked_sub(1) {
        Some(i) if i < 11 => i as usize,
        _ => return &[],
    };
    let binding = CONF_BINDS.get().and_then(|rows| rows[idx].as_deref());
    binding.unwrap_or(BINDINGS[idx].keys)
}

/// The installed `usagi.conf` `bind_*` rows, indexed by action - 1. Empty
/// strings never appear: parse keeps only non-empty token lists.
static CONF_BINDS: std::sync::OnceLock<[Option<Vec<KeyboardKey>>; 11]> = std::sync::OnceLock::new();

/// Installs the project's default-binding rows (from `usagi.conf`
/// `bind_<action> = KEY_A, KEY_B`). Tokens resolve through `KEY_TABLE`; an
/// unknown token warns and is dropped. First install wins for the process
/// (the conf is boot-time; a live reload keeps the installed rows).
pub fn install_conf_bindings(rows: &[Option<Vec<String>>]) {
    let mut converted: [Option<Vec<KeyboardKey>>; 11] = Default::default();
    for (i, row) in rows.iter().enumerate().take(11) {
        let Some(tokens) = row else { continue };
        let mut keys = Vec::with_capacity(tokens.len());
        for t in tokens {
            match KEY_TABLE
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case(t))
            {
                Some((_, k)) => keys.push(*k),
                None => crate::msg::warn!("bind: unknown key token '{t}' (row {})", i + 1),
            }
        }
        if keys.is_empty() {
            crate::msg::warn!(
                "bind row {} resolved to no keys; keeping the default",
                i + 1
            );
            continue;
        }
        converted[i] = Some(keys);
    }
    let _ = CONF_BINDS.set(converted);
}

// Nintendo makes A (east) primary and B (south) cancel, the mirror of
// Xbox/PS. Swapping south/east for BTN1/BTN2 keeps primary/cancel native.
const SWITCH_BTN1_BUTTONS: [GamepadButton; 1] = [GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_RIGHT];
const SWITCH_BTN2_BUTTONS: [GamepadButton; 1] = [GamepadButton::GAMEPAD_BUTTON_RIGHT_FACE_DOWN];

/// Face buttons that fire `action` for this family. Identical to
/// `BINDINGS[i].buttons` except Switch on BTN1/BTN2.
fn effective_face_buttons(action: u32, family: GamepadFamily) -> &'static [GamepadButton] {
    use GamepadFamily::Nintendo;
    match (action, family) {
        (ACTION_BTN1, Nintendo) => &SWITCH_BTN1_BUTTONS,
        (ACTION_BTN2, Nintendo) => &SWITCH_BTN2_BUTTONS,
        _ => match binding(action) {
            Some(b) => b.buttons,
            None => &[],
        },
    }
}

/// Display label for a keyboard binding. `keymap::key_label` excludes
/// reserved keys (Esc / Enter / Backspace / …) so they can't be captured as
/// overrides; the Input Tester still needs to render them, so fall through to
/// a fixed display set. Any key outside both sets renders as `"?"`.
fn key_label(k: KeyboardKey) -> &'static str {
    if let Some(label) = crate::keymap::key_label(k) {
        return label;
    }
    match k {
        KeyboardKey::KEY_ESCAPE => "Esc",
        KeyboardKey::KEY_ENTER => "Enter",
        KeyboardKey::KEY_TAB => "Tab",
        KeyboardKey::KEY_BACKSPACE => "Backspace",
        KeyboardKey::KEY_DELETE => "Delete",
        KeyboardKey::KEY_INSERT => "Insert",
        KeyboardKey::KEY_HOME => "Home",
        KeyboardKey::KEY_END => "End",
        KeyboardKey::KEY_PAGE_UP => "PageUp",
        KeyboardKey::KEY_PAGE_DOWN => "PageDown",
        KeyboardKey::KEY_LEFT_SHIFT => "LShift",
        KeyboardKey::KEY_RIGHT_SHIFT => "RShift",
        KeyboardKey::KEY_LEFT_CONTROL => "LCtrl",
        KeyboardKey::KEY_RIGHT_CONTROL => "RCtrl",
        KeyboardKey::KEY_LEFT_ALT => "LAlt",
        KeyboardKey::KEY_RIGHT_ALT => "RAlt",
        _ => "?",
    }
}

fn axis_label(axis: GamepadAxis, sign: i8) -> &'static str {
    match (axis, sign.signum()) {
        (GamepadAxis::GAMEPAD_AXIS_LEFT_X, -1) => "Left",
        (GamepadAxis::GAMEPAD_AXIS_LEFT_X, 1) => "Right",
        (GamepadAxis::GAMEPAD_AXIS_LEFT_Y, -1) => "Up",
        (GamepadAxis::GAMEPAD_AXIS_LEFT_Y, 1) => "Down",
        _ => "?",
    }
}

/// Family of a single pad slot, so each connected pad matches its own face
/// layout. Defaults when the name can't be read.
fn pad_family(rl: &RaylibHandle, pad: i32) -> GamepadFamily {
    rl.get_gamepad_name(pad)
        .map(|n| GamepadFamily::detect(&n))
        .unwrap_or_default()
}

fn mouse_button_from_u32(button: u32) -> Option<MouseButton> {
    match button {
        MOUSE_LEFT => Some(MouseButton::MOUSE_BUTTON_LEFT),
        MOUSE_RIGHT => Some(MouseButton::MOUSE_BUTTON_RIGHT),
        MOUSE_MIDDLE => Some(MouseButton::MOUSE_BUTTON_MIDDLE),
        _ => None,
    }
}

/// Bit index for a Lua-side key value. `None` for anything outside `KEY_TABLE`,
/// which keeps `input.key_*` calls with bogus arguments cheap and false.
fn key_bit_index(value: u32) -> Option<usize> {
    KEY_TABLE
        .iter()
        .position(|(_, k)| (*k as i32 as u32) == value)
}

/// One frame of input state. `Copy` so the session can stash it in a
/// `Cell<InputState>` and the Lua closures can read whole snapshots cheaply.
/// Action fields are bitmasks indexed by `action - 1`.
#[derive(Default, Copy, Clone)]
pub struct InputState {
    actions_down: u32,
    actions_pressed: u32,
    actions_released: u32,
    /// Bitmasks indexed by position in `KEY_TABLE`. u128 covers 75-ish keys;
    /// widen if the table ever passes 128 entries.
    keys_held: u128,
    keys_pressed: u128,
    keys_released: u128,
    mouse_left_down: bool,
    mouse_right_down: bool,
    mouse_middle_down: bool,
    mouse_left_pressed: bool,
    mouse_right_pressed: bool,
    mouse_middle_pressed: bool,
    mouse_left_released: bool,
    mouse_right_released: bool,
    mouse_middle_released: bool,
    mouse_x: i32,
    mouse_y: i32,
    /// Cursor inside the window *and* over the game area, not the bars.
    mouse_over: bool,
    /// Per-frame vertical scroll delta. Positive up. Trackpads emit fractions.
    mouse_scroll: f32,
    /// Primary-binding label per action for the active source, indexed by
    /// `action - 1`. Width must track `BINDINGS` / `ACTION_NAMES`.
    mapping: [Option<&'static str>; 11],
    last_source: InputSource,
    /// Most recently active pad slot, carried across idle frames so glyphs
    /// stay stable. `None` until any pad has fired this session.
    last_pad: Option<i32>,
    gamepad_family: GamepadFamily,
    /// Number of fingers currently held, in `0..=MAX_TOUCHES`.
    touch_count: u32,
    /// Game-space coords per finger slot, indexed by slot - 1 (the Lua
    /// accessors take the 1-based slot). A slot is filled on its press frame
    /// and stays filled through its release frame with the last position
    /// the finger had; empty slots stay `(0, 0)`.
    touch_positions: [(i32, i32); MAX_TOUCHES],
    /// Bitmask: bit i = finger slot i + 1 held this frame.
    touch_held: u32,
    /// Bitmask: bit i = finger slot i + 1 went down this frame.
    touch_pressed: u32,
    /// Bitmask: bit i = finger slot i + 1 lifted this frame.
    touch_released: u32,
}

/// Suppresses inputs held while the pause menu was open or as it closed, so
/// the BTN1/BTN2 press that exits the menu doesn't leak into `_update`. Each
/// suppressed input clears the moment its source reports up, so a quick
/// re-press registers normally.
#[derive(Default, Copy, Clone)]
pub struct InputSwallow {
    actions: u32,
    keys: u128,
    mouse_left: bool,
    mouse_right: bool,
    mouse_middle: bool,
    touch_held: u32,
}

#[cfg(test)]
mod tests;
