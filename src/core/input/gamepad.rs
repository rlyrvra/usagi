//! core/input/gamepad.rs (v1.2)
//!
//! Pad-slot polling, family detection from the reported name, connect/disconnect
//! logging, and family-aware button glyphs. Unknown/generic pads fall back to
//! Xbox. The Nintendo south/east swap itself lives in the parent's
//! `effective_face_buttons`.

use sola_raylib::prelude::*;

/// Gamepad slots to poll; matches sola-raylib's max. Any connected pad fires
/// every action regardless of slot index, so hot-swapping works.
pub const MAX_GAMEPADS: i32 = 4;

/// Face-button glyph family, detected from the pad's reported name. Unknown /
/// generic / Steam Deck pads fall back to Xbox.
#[derive(Default, Copy, Clone, Debug, PartialEq, Eq)]
pub enum GamepadFamily {
    #[default]
    Xbox,
    PlayStation,
    Nintendo,
}

impl GamepadFamily {
    /// Substring-matches `GetGamepadName`. Names vary by OS and driver, so the
    /// matchers are intentionally loose.
    pub fn detect(name: &str) -> Self {
        let n = name.to_ascii_lowercase();
        if n.contains("playstation")
            || n.contains("dualshock")
            || n.contains("dualsense")
            || n.contains("sony")
            || n.starts_with("ps")
        {
            return GamepadFamily::PlayStation;
        }
        if n.contains("switch")
            || n.contains("nintendo")
            || n.contains("joy-con")
            || n.contains("pro controller")
        {
            return GamepadFamily::Nintendo;
        }
        GamepadFamily::Xbox
    }
}

/// Lowest connected slot's family. Used before any pad has fired, so glyphs
/// render reasonably on frame 1.
pub fn current_gamepad_family(rl: &RaylibHandle) -> GamepadFamily {
    for pad in 0..MAX_GAMEPADS {
        if rl.is_gamepad_available(pad)
            && let Some(name) = rl.get_gamepad_name(pad)
        {
            return GamepadFamily::detect(&name);
        }
    }
    GamepadFamily::default()
}

/// Poll every Nth frame. 30 frames at 60Hz is 500ms; connect/disconnect
/// events are rare, so the throttle is invisible in practice while
/// eliminating a per-frame four-slot probe. First poll always runs.
const PROBE_INTERVAL: u8 = 30;

pub struct GamepadProbe {
    last_seen: [Option<String>; MAX_GAMEPADS as usize],
    skip_counter: u8,
}

impl GamepadProbe {
    pub fn new() -> Self {
        Self {
            last_seen: std::array::from_fn(|_| None),
            skip_counter: 0,
        }
    }

    pub fn poll(&mut self, rl: &RaylibHandle) {
        if self.skip_counter > 0 {
            self.skip_counter -= 1;
            return;
        }
        self.skip_counter = PROBE_INTERVAL;
        for pad in 0..MAX_GAMEPADS {
            let idx = pad as usize;
            let current: Option<String> = if rl.is_gamepad_available(pad) {
                rl.get_gamepad_name(pad)
            } else {
                None
            };
            match (self.last_seen[idx].as_deref(), current.as_deref()) {
                (None, Some(name)) => {
                    let family = GamepadFamily::detect(name);
                    crate::msg::info!("gamepad {pad} connected: '{name}' (family: {family:?})");
                }
                (Some(prev), Some(name)) if prev != name => {
                    let family = GamepadFamily::detect(name);
                    crate::msg::info!("gamepad {pad} changed: '{name}' (family: {family:?})");
                }
                (Some(prev), None) => {
                    crate::msg::info!("gamepad {pad} disconnected: '{prev}'");
                }
                _ => {}
            }
            self.last_seen[idx] = current;
        }
    }
}

impl Default for GamepadProbe {
    fn default() -> Self {
        Self::new()
    }
}

/// Family-aware button label for the Input Tester and Pad Config. "?" for
/// buttons outside the labeled set (dpad diagonals, stick clicks, Home).
pub fn button_label(b: GamepadButton, family: GamepadFamily) -> &'static str {
    use GamepadButton::*;
    use GamepadFamily::*;
    // South face is always the bottom of the diamond, but its label is A on
    // Xbox, Cross on PlayStation, B on Switch.
    match (b, family) {
        (GAMEPAD_BUTTON_RIGHT_FACE_DOWN, Xbox) => "A",
        (GAMEPAD_BUTTON_RIGHT_FACE_DOWN, PlayStation) => "Cross",
        (GAMEPAD_BUTTON_RIGHT_FACE_DOWN, Nintendo) => "B",
        (GAMEPAD_BUTTON_RIGHT_FACE_RIGHT, Xbox) => "B",
        (GAMEPAD_BUTTON_RIGHT_FACE_RIGHT, PlayStation) => "Circle",
        (GAMEPAD_BUTTON_RIGHT_FACE_RIGHT, Nintendo) => "A",
        (GAMEPAD_BUTTON_RIGHT_FACE_UP, Xbox) => "Y",
        (GAMEPAD_BUTTON_RIGHT_FACE_UP, PlayStation) => "Triangle",
        (GAMEPAD_BUTTON_RIGHT_FACE_UP, Nintendo) => "X",
        (GAMEPAD_BUTTON_RIGHT_FACE_LEFT, Xbox) => "X",
        (GAMEPAD_BUTTON_RIGHT_FACE_LEFT, PlayStation) => "Square",
        (GAMEPAD_BUTTON_RIGHT_FACE_LEFT, Nintendo) => "Y",
        (GAMEPAD_BUTTON_LEFT_FACE_LEFT, _) => "Left",
        (GAMEPAD_BUTTON_LEFT_FACE_RIGHT, _) => "Right",
        (GAMEPAD_BUTTON_LEFT_FACE_UP, _) => "Up",
        (GAMEPAD_BUTTON_LEFT_FACE_DOWN, _) => "Down",
        (GAMEPAD_BUTTON_LEFT_TRIGGER_1, Xbox) => "LB",
        (GAMEPAD_BUTTON_LEFT_TRIGGER_1, PlayStation) => "L1",
        (GAMEPAD_BUTTON_LEFT_TRIGGER_1, Nintendo) => "L",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_1, Xbox) => "RB",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_1, PlayStation) => "R1",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_1, Nintendo) => "R",
        // Analog triggers, vs the digital bumpers above.
        (GAMEPAD_BUTTON_LEFT_TRIGGER_2, Xbox) => "LT",
        (GAMEPAD_BUTTON_LEFT_TRIGGER_2, PlayStation) => "L2",
        (GAMEPAD_BUTTON_LEFT_TRIGGER_2, Nintendo) => "ZL",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_2, Xbox) => "RT",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_2, PlayStation) => "R2",
        (GAMEPAD_BUTTON_RIGHT_TRIGGER_2, Nintendo) => "ZR",
        // Select/Start use the universal labels. Xbox View/Menu, PS
        // Share/Options, Switch -/+ all fold to these two canonical names so
        // the Input Tester reads uniformly across families.
        (GAMEPAD_BUTTON_MIDDLE_LEFT, _) => "Select",
        (GAMEPAD_BUTTON_MIDDLE_RIGHT, _) => "Start",
        _ => "?",
    }
}
