//! core/input/touch_overlay.rs (v1.4)
//!
//! Virtual touch buttons drawn over the frame. Enabled by the v4.4
//! `show_touch_controls` selection in config (`"always"`, platform tokens
//! like `"android"`/`"web,android"`, or `"detect"` — the historical
//! `true`/`false` still parse); per-button sprites live at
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
//! v1.4 — window-proportional sizing (the v3.3.10 overlay regression):
//! buttons used to render at sprite size × `touch_scale` in raw window
//! pixels, so the 3.3.5 screen-fit fix (window size stops lying) shrank
//! them to their literal 64 device px on a 1900x1200 phone — a garbled
//! mess of small fragments. Buttons now track the window: one CELL =
//! 16% of the smaller window dimension, clamped to stay tappable on
//! small desktop windows and sane on huge ones; `touch_scale` remains a
//! pure multiplier on top. Sprites draw aspect-fit and centered inside
//! their cell, so 64px and 128px art packs render at the same physical
//! size; hit rects are the full cell (slightly more forgiving than the
//! art). The 0.16 fraction reproduces the v3.3.4-era look on the field
//! device (64px sprite × ~2.97 accidental scale ≈ 190px ≈ 0.16 × 1200).
//!
//! Hit-test compares raylib's raw window-space touch positions against button
//! rects (also in window space). `InputState.touch_positions` (game space) is
//! separate and unchanged.
//!
//! Detect mode (v1.3): an overlay built with `dormant = true` (policy
//! `"detect"` on a non-listed platform) draws nothing, injects no input, and
//! only watches for the first real touch event (`get_touch_point_count() >
//! 0`); the moment one arrives it activates permanently. That is the whole
//! "show the overlay once touch" behavior — a keyboard+mouse machine never
//! sees controls, a touchscreen device sees them after its first tap.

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

/// The overlay CELL as a fraction of the smaller window dimension (v1.4).
/// 0.16 × 1200 = 192px on the 1900x1200 field device — the v3.3.4-era
/// look the regression report asked to get back.
const WINDOW_BASE_FRACTION: f32 = 0.16;
/// Cell clamps in window pixels: small desktop windows must not produce
/// untappable buttons; huge surfaces must not balloon the clusters.
const CELL_MIN: f32 = 48.0;
const CELL_MAX: f32 = 220.0;

/// The overlay cell size for a window: `min(w, h) × fraction`, clamped.
/// Pure; testable without a window.
pub(crate) fn window_cell(w: f32, h: f32) -> f32 {
    let base = w.min(h) * WINDOW_BASE_FRACTION;
    if base.is_finite() {
        base.clamp(CELL_MIN, CELL_MAX)
    } else {
        CELL_MIN
    }
}

struct OverlayButton {
    action: u32,
    sprite_name: String,
    rect: Rectangle,
    /// The sprite's draw size inside `rect`: cell × aspect fit, so 64px
    /// and 128px art packs render at the same physical size.
    fit_w: f32,
    fit_h: f32,
}

pub struct TouchOverlay {
    buttons: Vec<OverlayButton>,
    prev_virtual: u32,
    /// Button size multiplier (`touch_scale` in config; 1.0 = the
    /// window-proportional cell).
    scale: f32,
    /// Button opacity 0.0–1.0 (`touch_opacity` in config).
    opacity: f32,
    /// Detect mode (v1.3): hidden and input-inert until the first real
    /// touch event, then permanently active.
    dormant: bool,
}

impl TouchOverlay {
    /// Builds an overlay for the given action IDs. Missing sprites warn and
    /// skip so the overlay degrades gracefully when a project enables touch
    /// controls before supplying every PNG. `scale` and `opacity` come from
    /// the v4.3 `touch_scale` / `touch_opacity` config keys; `dormant` from
    /// the v4.4 `detect` policy (hidden until the first real touch).
    pub fn new(
        actions: &[u32],
        images: &SpriteLibrary,
        scale: f32,
        opacity: f32,
        dormant: bool,
    ) -> Self {
        let scale = if scale.is_finite() && scale > 0.0 {
            scale
        } else {
            1.0
        };
        let opacity = opacity.clamp(0.0, 1.0);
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
                    fit_w: 0.0,
                    fit_h: 0.0,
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
            scale,
            opacity,
            dormant,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.buttons.is_empty()
    }

    /// Detect mode start state: true while the overlay still waits for the
    /// first real touch. False for plain platform-scoped overlays.
    pub fn is_dormant(&self) -> bool {
        self.dormant
    }

    /// Recomputes button rects against the current window size, hit-tests
    /// this frame's touches, and returns the resulting action masks. The
    /// `pressed`/`released` edges are diffed against the previous frame's
    /// mask, matching how the physical input layer treats action edges.
    ///
    /// While dormant (v1.3 detect start) the overlay injects nothing and
    /// only watches: the first frame with a real touch event flips it on
    /// permanently, and the hit-testing begins the following frame — the
    /// activating tap itself still reaches the game through `input.touch`.
    pub fn update(&mut self, rl: &RaylibHandle, images: &SpriteLibrary) -> VirtualActions {
        if self.dormant {
            if rl.get_touch_point_count() > 0 {
                crate::msg::info!("touch overlay: touch detected, showing controls");
                self.dormant = false;
            }
            return VirtualActions::default();
        }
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
        if self.dormant {
            return;
        }
        for btn in &self.buttons {
            let Some(asset) = images.get(&btn.sprite_name) else {
                continue;
            };
            let pressed = btn.action >= 1
                && btn.action <= 32
                && self.prev_virtual & (1u32 << (btn.action - 1)) != 0;
            // Opacity rides the tint alpha; pressed dims to 70% of it.
            let base = (self.opacity * 255.0).round() as u8;
            let alpha = if pressed {
                ((base as f32) * 0.7) as u8
            } else {
                base
            };
            let tint = Color::new(255, 255, 255, alpha);
            // Aspect-fit draw inside the cell (v1.4): the cell sizes the
            // layout; the art fills it proportionally and centers.
            let dest = Rectangle {
                x: btn.rect.x + (btn.rect.width - btn.fit_w) * 0.5,
                y: btn.rect.y + (btn.rect.height - btn.fit_h) * 0.5,
                width: btn.fit_w,
                height: btn.fit_h,
            };
            d.draw_texture_pro(
                &*asset.texture,
                Rectangle {
                    x: 0.0,
                    y: 0.0,
                    width: asset.width() as f32,
                    height: asset.height() as f32,
                },
                dest,
                Vector2::new(0.0, 0.0),
                0.0,
                tint,
            );
        }
    }

    fn update_layout(&mut self, w: i32, h: i32, images: &SpriteLibrary) {
        let w = w as f32;
        let h = h as f32;
        // v1.4: one window-proportional cell × touch_scale for the whole
        // overlay — clusters keep their cross/diamond geometry at every
        // window size, and the art aspect-fits inside its cell.
        let cell = window_cell(w, h) * self.scale;
        for btn in &mut self.buttons {
            btn.rect.width = cell;
            btn.rect.height = cell;
            let (x, y) = default_position(btn.action, w, h, cell, cell);
            btn.rect.x = x;
            btn.rect.y = y;
            if let Some(asset) = images.get(&btn.sprite_name) {
                let (aw, ah) = (asset.width() as f32, asset.height() as f32);
                let amax = aw.max(ah).max(1.0);
                btn.fit_w = cell * (aw / amax);
                btn.fit_h = cell * (ah / amax);
            }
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
