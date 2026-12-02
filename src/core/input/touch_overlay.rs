//! core/input/touch_overlay.rs (v1.1)
//!
//! Virtual touch buttons drawn over the frame. Enabled by
//! `show_touch_controls = true` in config; per-button sprites live at
//! `sprites/touch_<ACTION>.png` (flat naming — no subdirectory).
//!
//! Buttons inject into the action pipeline via `VirtualActions`, so games
//! query `input.held(input.BTN1)` etc. and see touch presses as if they were
//! gamepad buttons. `input.touch` remains available for games that want raw
//! gestures and set `show_touch_controls = false`.
//!
//! Layout (window pixels, recomputed each frame so window resize is free):
//! - D-pad: bottom-left cross (UP top, DOWN bottom, LEFT/RIGHT middle)
//! - Face: bottom-right diamond (BTN3 north, BTN4 west, BTN2 east, BTN1 south)
//! - Shoulders: top-left (BTN5) / top-right (BTN6)
//! - START: top-center
//!
//! Hit-test compares raylib's raw window-space touch positions against button
//! rects (also in window space). `InputState.touch_positions` (game space) is
//! separate and unchanged.

use super::{
    ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4, ACTION_BTN5, ACTION_BTN6, ACTION_DOWN,
    ACTION_LEFT, ACTION_RIGHT, ACTION_START, ACTION_UP, MAX_TOUCHES, VirtualActions,
};
use crate::core::assets::SpriteLibrary;
use sola_raylib::prelude::*;

/// Gap between adjacent buttons in a cluster, in window pixels.
const CLUSTER_GAP: f32 = 4.0;
/// Distance from the window edge to the nearest button.
const EDGE_MARGIN: f32 = 20.0;

struct OverlayButton {
    action: u32,
    sprite_name: String,
    rect: Rectangle,
}

pub struct TouchOverlay {
    buttons: Vec<OverlayButton>,
    prev_virtual: u32,
}

impl TouchOverlay {
    /// Builds an overlay for the given action IDs. Missing sprites warn and
    /// skip so the overlay degrades gracefully when a project enables touch
    /// controls before supplying every PNG.
    pub fn new(actions: &[u32], images: &SpriteLibrary) -> Self {
        let mut buttons = Vec::new();
        for &action in actions {
            let sprite_name = sprite_name_for(action);
            if images.get(&sprite_name).is_some() {
                buttons.push(OverlayButton {
                    action,
                    sprite_name,
                    rect: Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: 0.0,
                        height: 0.0,
                    },
                });
            } else {
                crate::msg::warn!(
                    "touch overlay: missing sprites/{sprite_name}.png for action {action}"
                );
            }
        }
        Self {
            buttons,
            prev_virtual: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.buttons.is_empty()
    }

    /// Recomputes button rects against the current window size, hit-tests
    /// this frame's touches, and returns the resulting action masks. The
    /// `pressed`/`released` edges are diffed against the previous frame's
    /// mask, matching how the physical input layer treats action edges.
    pub fn update(&mut self, rl: &RaylibHandle, images: &SpriteLibrary) -> VirtualActions {
        self.update_layout(rl.get_screen_width(), rl.get_screen_height(), images);
        let count = rl.get_touch_point_count().min(MAX_TOUCHES as u32);
        let mut current = 0u32;
        for i in 0..count {
            let p = rl.get_touch_position(i);
            for btn in &self.buttons {
                if in_rect(p, btn.rect) && btn.action >= 1 && btn.action <= 32 {
                    current |= 1u32 << (btn.action - 1);
                }
            }
        }
        let pressed = current & !self.prev_virtual;
        let released = !current & self.prev_virtual;
        self.prev_virtual = current;
        VirtualActions {
            down: current,
            pressed,
            released,
        }
    }

    pub fn draw<D: RaylibDraw>(&self, d: &mut D, images: &SpriteLibrary) {
        for btn in &self.buttons {
            let Some(asset) = images.get(&btn.sprite_name) else {
                continue;
            };
            let pressed = btn.action >= 1
                && btn.action <= 32
                && self.prev_virtual & (1u32 << (btn.action - 1)) != 0;
            let tint = if pressed {
                Color::new(180, 180, 180, 255)
            } else {
                Color::WHITE
            };
            d.draw_texture(&asset.texture, btn.rect.x as i32, btn.rect.y as i32, tint);
        }
    }

    fn update_layout(&mut self, w: i32, h: i32, images: &SpriteLibrary) {
        let w = w as f32;
        let h = h as f32;
        for btn in &mut self.buttons {
            let Some(asset) = images.get(&btn.sprite_name) else {
                continue;
            };
            btn.rect.width = asset.width() as f32;
            btn.rect.height = asset.height() as f32;
            let (x, y) = default_position(btn.action, w, h, btn.rect.width, btn.rect.height);
            btn.rect.x = x;
            btn.rect.y = y;
        }
    }
}

pub(crate) fn in_rect(p: Vector2, r: Rectangle) -> bool {
    p.x >= r.x && p.x < r.x + r.width && p.y >= r.y && p.y < r.y + r.height
}

/// `sprites/touch_<ACTION>.png` — matches the ACTION_NAMES tokens exactly, so
/// `touch_BTN1.png` / `touch_LEFT.png` / `touch_START.png`.
fn sprite_name_for(action: u32) -> String {
    let name = action
        .checked_sub(1)
        .and_then(|i| super::ACTION_NAMES.get(i as usize))
        .copied()
        .unwrap_or("UNKNOWN");
    format!("touch_{name}")
}

/// Window-space position for one action. Pure; testable without a window.
pub(crate) fn default_position(
    action: u32,
    w: f32,
    h: f32,
    cell_w: f32,
    cell_h: f32,
) -> (f32, f32) {
    let margin = EDGE_MARGIN;
    let gap = CLUSTER_GAP;
    match action {
        // D-pad cross, bottom-left.
        ACTION_UP => (margin + cell_w + gap, h - cell_h * 3.0 - gap * 2.0 - margin),
        ACTION_LEFT => (margin, h - cell_h * 2.0 - gap - margin),
        ACTION_RIGHT => (
            margin + cell_w * 2.0 + gap * 2.0,
            h - cell_h * 2.0 - gap - margin,
        ),
        ACTION_DOWN => (margin + cell_w + gap, h - cell_h - margin),
        // Face diamond, bottom-right.
        ACTION_BTN3 => (
            w - margin - cell_w * 2.0 - gap,
            h - cell_h * 3.0 - gap * 2.0 - margin,
        ),
        ACTION_BTN4 => (
            w - margin - cell_w * 3.0 - gap * 2.0,
            h - cell_h * 2.0 - gap - margin,
        ),
        ACTION_BTN2 => (w - margin - cell_w, h - cell_h * 2.0 - gap - margin),
        ACTION_BTN1 => (w - margin - cell_w * 2.0 - gap, h - cell_h - margin),
        // Shoulders + START along the top edge.
        ACTION_BTN5 => (margin, margin),
        ACTION_BTN6 => (w - margin - cell_w, margin),
        ACTION_START => ((w - cell_w) * 0.5, margin),
        // Unknown action: park off-screen so it never hits.
        _ => (-1.0, -1.0),
    }
}
