//! core/input/state.rs (v1.5)
//!
//! Per-frame sampling and the snapshot accessors. The `InputState` struct
//! itself lives in the parent so its private fields stay reachable to the
//! swallow mask and the tests without visibility widening; this file owns the
//! behavior. `sample` polls raylib once; closures read the stored snapshot.

use super::{
    AxisEdgeTracker, BINDINGS, FingerTracker, GamepadFamily, InputSource, InputState, KEY_TABLE,
    MAX_TOUCHES, RawTouch, action_down, action_pressed, action_released, current_gamepad_family,
    detect_source, key_bit_index, mapping_for, mouse_button_from_u32, pad_family,
    point_in_game_area, screen_to_game,
};
use crate::keymap::Keymap;
use crate::pad_map::PadMap;
use sola_raylib::prelude::*;

/// Render-side knobs `InputState::sample` needs to translate the OS mouse
/// position into game pixels.
#[derive(Copy, Clone)]
pub struct SampleConfig {
    pub res: crate::config::Resolution,
    pub pixel_perfect: crate::config::PixelPerfect,
    /// RT-to-window mapping; must match what `draw_render_target` used this
    /// frame or touch/mouse coords drift off the image.
    pub screen_fit: crate::config::ScreenFit,
    /// Display rotation in degrees; mirrored into the mouse inversion.
    pub rotation: u16,
}

/// State-side context for `InputState::sample`: override maps, the mutable
/// finger tracker (rolls its per-frame state during the sample), and the
/// previous source/pad so glyphs stay stable when idle. Holds a `&mut`, so
/// it moves into `sample` by value and cannot be copied.
pub struct SampleContext<'a> {
    pub keymap: &'a Keymap,
    pub pad_map: &'a PadMap,
    pub axes: &'a AxisEdgeTracker,
    pub touch: &'a mut FingerTracker,
    pub virtual_actions: VirtualActions,
    pub prior_source: InputSource,
    pub prior_pad: Option<i32>,
}

/// Virtual action bitmasks injected by the touch-control overlay. OR'd into
/// the physical bitmasks inside `sample`, so Lua reads touch presses through
/// `input.held` / `_pressed` / `_released` as if they were gamepad buttons.
/// `Default::default()` = no overlay; every mask is zero.
#[derive(Copy, Clone, Default)]
pub struct VirtualActions {
    pub down: u32,
    pub pressed: u32,
    pub released: u32,
}

impl InputState {
    /// Polls raylib once and rolls the result into a snapshot. Called at the
    /// top of each frame before user Lua runs. `prior_source` / `prior_pad`
    /// carry forward when nothing bound fired.
    pub fn sample(rl: &RaylibHandle, cfg: SampleConfig, ctx: SampleContext<'_>) -> Self {
        let SampleConfig {
            res,
            pixel_perfect,
            screen_fit,
            rotation,
        } = cfg;
        let SampleContext {
            keymap,
            pad_map,
            axes,
            touch,
            virtual_actions,
            prior_source,
            prior_pad,
        } = ctx;

        let mut down = 0u32;
        let mut pressed = 0u32;
        let mut released = 0u32;
        for (i, _) in BINDINGS.iter().enumerate() {
            let action = (i + 1) as u32;
            if action_down(rl, keymap, pad_map, action) {
                down |= 1 << i;
            }
            if action_pressed(rl, keymap, pad_map, axes, action) {
                pressed |= 1 << i;
            }
            if action_released(rl, keymap, pad_map, axes, action) {
                released |= 1 << i;
            }
        }

        down |= virtual_actions.down;
        pressed |= virtual_actions.pressed;
        released |= virtual_actions.released;

        let m = rl.get_mouse_position();
        let sw = rl.get_screen_width();
        let sh = rl.get_screen_height();
        let (mx, my) = screen_to_game(m.x, m.y, sw, sh, res, pixel_perfect, screen_fit, rotation);
        let mouse_over = rl.is_cursor_on_screen() && point_in_game_area(mx, my, res);

        // Read raylib's raw touch points once per frame: (finger id, window
        // position) pairs. Raylib's raw slots renumber when a finger lifts,
        // so slot identity comes from the tracker (keyed on the finger id),
        // never from the raw array position. Game-space conversion happens
        // here, when the snapshot is built; the tracker stays in window px.
        let raw_count = rl.get_touch_point_count().min(MAX_TOUCHES as u32);
        let mut raw = [RawTouch::default(); MAX_TOUCHES];
        for i in 0..raw_count {
            let p = rl.get_touch_position(i);
            raw[i as usize] = RawTouch {
                id: rl.get_touch_point_id(i),
                x: p.x,
                y: p.y,
            };
        }
        let slots = touch.update(&raw[..raw_count as usize]);

        let mut touch_positions = [(0i32, 0i32); MAX_TOUCHES];
        let mut touch_held = 0u32;
        let mut touch_pressed = 0u32;
        let mut touch_released = 0u32;
        let mut touch_count = 0u32;
        for (i, slot) in slots.iter().enumerate() {
            if !slot.occupied {
                continue;
            }
            let (gx, gy) = screen_to_game(
                slot.x,
                slot.y,
                sw,
                sh,
                res,
                pixel_perfect,
                screen_fit,
                rotation,
            );
            touch_positions[i] = (gx, gy);
            let bit = 1u32 << i;
            if slot.held {
                touch_held |= bit;
                touch_count += 1;
            }
            if slot.pressed {
                touch_pressed |= bit;
            }
            if slot.released {
                touch_released |= bit;
            }
        }

        let (last_source, fired_pad) = detect_source(rl, keymap, pad_map, prior_source, touch_held);
        let last_pad = fired_pad.or(prior_pad);
        let gamepad_family = match last_pad {
            Some(pad) => pad_family(rl, pad),
            None => current_gamepad_family(rl),
        };
        let mapping = std::array::from_fn(|i| {
            mapping_for((i + 1) as u32, keymap, pad_map, last_source, gamepad_family)
        });

        let mut keys_held = 0u128;
        let mut keys_pressed = 0u128;
        let mut keys_released = 0u128;
        for (i, (_, key)) in KEY_TABLE.iter().enumerate() {
            let bit = 1u128 << i;
            if rl.is_key_down(*key) {
                keys_held |= bit;
            }
            if rl.is_key_pressed(*key) {
                keys_pressed |= bit;
            }
            if rl.is_key_released(*key) {
                keys_released |= bit;
            }
        }

        Self {
            actions_down: down,
            actions_pressed: pressed,
            actions_released: released,
            keys_held,
            keys_pressed,
            keys_released,
            mouse_left_down: rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT),
            mouse_right_down: rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_RIGHT),
            mouse_middle_down: rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_MIDDLE),
            mouse_left_pressed: rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT),
            mouse_right_pressed: rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_RIGHT),
            mouse_middle_pressed: rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_MIDDLE),
            mouse_left_released: rl.is_mouse_button_released(MouseButton::MOUSE_BUTTON_LEFT),
            mouse_right_released: rl.is_mouse_button_released(MouseButton::MOUSE_BUTTON_RIGHT),
            mouse_middle_released: rl.is_mouse_button_released(MouseButton::MOUSE_BUTTON_MIDDLE),
            mouse_x: mx,
            mouse_y: my,
            mouse_over,
            mouse_scroll: rl.get_mouse_wheel_move(),
            mapping,
            last_source,
            last_pad,
            gamepad_family,
            touch_count,
            touch_positions,
            touch_held,
            touch_pressed,
            touch_released,
        }
    }

    pub fn mapping_for(&self, action: u32) -> Option<&'static str> {
        let i = action.checked_sub(1)? as usize;
        self.mapping.get(i).copied().flatten()
    }

    pub fn last_source(&self) -> InputSource {
        self.last_source
    }

    pub fn last_pad(&self) -> Option<i32> {
        self.last_pad
    }

    pub fn gamepad_family(&self) -> GamepadFamily {
        self.gamepad_family
    }

    pub fn action_down(&self, action: u32) -> bool {
        action
            .checked_sub(1)
            .filter(|i| (*i as usize) < BINDINGS.len())
            .map(|i| self.actions_down & (1 << i) != 0)
            .unwrap_or(false)
    }

    pub fn action_pressed(&self, action: u32) -> bool {
        action
            .checked_sub(1)
            .filter(|i| (*i as usize) < BINDINGS.len())
            .map(|i| self.actions_pressed & (1 << i) != 0)
            .unwrap_or(false)
    }

    pub fn action_released(&self, action: u32) -> bool {
        action
            .checked_sub(1)
            .filter(|i| (*i as usize) < BINDINGS.len())
            .map(|i| self.actions_released & (1 << i) != 0)
            .unwrap_or(false)
    }

    /// True when any key, bound action, mouse button, or touch press
    /// happened this frame. The boot-splash skip signal: the splash must not
    /// have to guess which device the player favors, and the whole snapshot
    /// is already edge-based (a held key from a previous frame does not
    /// re-fire). Virtual overlay presses ride `actions_pressed` like physical
    /// ones, so a tap on a touch button skips too.
    pub fn any_pressed(&self) -> bool {
        self.actions_pressed != 0
            || self.keys_pressed != 0
            || self.mouse_left_pressed
            || self.mouse_right_pressed
            || self.mouse_middle_pressed
            || self.touch_pressed != 0
    }

    pub fn mouse_button_down(&self, button: u32) -> bool {
        match mouse_button_from_u32(button) {
            Some(MouseButton::MOUSE_BUTTON_LEFT) => self.mouse_left_down,
            Some(MouseButton::MOUSE_BUTTON_RIGHT) => self.mouse_right_down,
            Some(MouseButton::MOUSE_BUTTON_MIDDLE) => self.mouse_middle_down,
            _ => false,
        }
    }

    pub fn mouse_button_pressed(&self, button: u32) -> bool {
        match mouse_button_from_u32(button) {
            Some(MouseButton::MOUSE_BUTTON_LEFT) => self.mouse_left_pressed,
            Some(MouseButton::MOUSE_BUTTON_RIGHT) => self.mouse_right_pressed,
            Some(MouseButton::MOUSE_BUTTON_MIDDLE) => self.mouse_middle_pressed,
            _ => false,
        }
    }

    pub fn mouse_button_released(&self, button: u32) -> bool {
        match mouse_button_from_u32(button) {
            Some(MouseButton::MOUSE_BUTTON_LEFT) => self.mouse_left_released,
            Some(MouseButton::MOUSE_BUTTON_RIGHT) => self.mouse_right_released,
            Some(MouseButton::MOUSE_BUTTON_MIDDLE) => self.mouse_middle_released,
            _ => false,
        }
    }

    pub fn key_held(&self, key: u32) -> bool {
        key_bit_index(key)
            .map(|i| self.keys_held & (1u128 << i) != 0)
            .unwrap_or(false)
    }

    pub fn key_pressed(&self, key: u32) -> bool {
        key_bit_index(key)
            .map(|i| self.keys_pressed & (1u128 << i) != 0)
            .unwrap_or(false)
    }

    pub fn key_released(&self, key: u32) -> bool {
        key_bit_index(key)
            .map(|i| self.keys_released & (1u128 << i) != 0)
            .unwrap_or(false)
    }

    pub fn mouse_position(&self) -> (i32, i32) {
        (self.mouse_x, self.mouse_y)
    }

    pub fn mouse_over(&self) -> bool {
        self.mouse_over
    }

    /// Per-frame vertical scroll delta. Compare against `> 0` / `< 0`, not
    /// equality with `1` / `-1`: trackpads emit fractional values.
    pub fn mouse_scroll(&self) -> f32 {
        self.mouse_scroll
    }

    pub fn touch_count(&self) -> u32 {
        self.touch_count
    }

    /// Game-space position of the finger in 1-based slot `idx`. `Some` on
    /// the press, held, and release frames (the release frame carries the
    /// last position the finger had); `None` for empty slots, which includes
    /// out-of-range indices and `0` — the API is 1-based, and `0` reads as
    /// no touch instead of crashing or clamping.
    pub fn touch_position(&self, idx: u32) -> Option<(i32, i32)> {
        let i = idx.checked_sub(1)? as usize;
        if i >= MAX_TOUCHES {
            return None;
        }
        // A slot occupied by the tracker always carries at least one edge
        // bit; empty slots carry none (swallow-masking zeroes the bits, so
        // masked slots read empty exactly as pause semantics want).
        let occupied = self.touch_held | self.touch_pressed | self.touch_released;
        if occupied & (1u32 << i) == 0 {
            return None;
        }
        Some(self.touch_positions[i])
    }

    pub fn touch_held(&self, idx: u32) -> bool {
        match idx.checked_sub(1) {
            Some(i) if (i as usize) < MAX_TOUCHES => self.touch_held & (1u32 << i) != 0,
            _ => false,
        }
    }

    pub fn touch_pressed(&self, idx: u32) -> bool {
        match idx.checked_sub(1) {
            Some(i) if (i as usize) < MAX_TOUCHES => self.touch_pressed & (1u32 << i) != 0,
            _ => false,
        }
    }

    pub fn touch_released(&self, idx: u32) -> bool {
        match idx.checked_sub(1) {
            Some(i) if (i as usize) < MAX_TOUCHES => self.touch_released & (1u32 << i) != 0,
            _ => false,
        }
    }

    /// Raw held mask for the pause-menu swallow. Not exposed to Lua; the
    /// swallow needs the whole mask at once. Bits are indexed by slot - 1.
    pub fn touch_held_mask(&self) -> u32 {
        self.touch_held
    }
}
