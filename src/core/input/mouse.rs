//! core/input/mouse.rs (v1.1)
//!
//! Mouse button IDs (raylib-aligned), the screen-to-game transform inversion
//! shared with the render blit, game-area bounds, and deferred cursor
//! visibility. `mouse_button_from_u32` stays in the parent: the snapshot
//! accessors and tests read it.

use sola_raylib::prelude::*;

// Mouse button IDs. Values match raylib's `MouseButton` so we cast straight
// through; exposed as `input.MOUSE_LEFT` / `MOUSE_RIGHT` / `MOUSE_MIDDLE`.
pub const MOUSE_LEFT: u32 = 0;
pub const MOUSE_RIGHT: u32 = 1;
pub const MOUSE_MIDDLE: u32 = 2;

/// Inverts the screen-to-game render transform. Pure, so tests exercise the
/// math directly. May return out-of-range values when the cursor is over the
/// letterbox bars (or outside the cover crop); `point_in_game_area` is the
/// companion check.
#[allow(clippy::too_many_arguments)]
pub fn screen_to_game(
    mouse_x: f32,
    mouse_y: f32,
    screen_w: i32,
    screen_h: i32,
    res: crate::config::Resolution,
    pixel_perfect: crate::config::PixelPerfect,
    fit: crate::config::ScreenFit,
    rotation: u16,
) -> (i32, i32) {
    let vt =
        crate::render::game_view_transform(screen_w, screen_h, res, pixel_perfect, fit, rotation);
    // Undo the blit in reverse order: rotation about the screen center, then
    // per-axis scale, then re-center in game space. Mirrors `draw_render_target`.
    let cx = (screen_w / 2) as f32;
    let cy = (screen_h / 2) as f32;
    let inv = (360 - rotation % 360) % 360;
    let (dx, dy) = crate::render::rotate_vec(mouse_x - cx, mouse_y - cy, inv);
    let gx = (dx / vt.scale_x + res.w / 2.0).floor() as i32;
    let gy = (dy / vt.scale_y + res.h / 2.0).floor() as i32;
    (gx, gy)
}

/// True when game-space coords land inside the drawn game area rather than on
/// a letterbox bar or off-window.
pub fn point_in_game_area(gx: i32, gy: i32, res: crate::config::Resolution) -> bool {
    gx >= 0 && gy >= 0 && gx < res.w as i32 && gy < res.h as i32
}

/// Applies a deferred `input.set_mouse_visible` request. The closure only
/// records into a `Cell`; the session calls this at frame start where
/// `&mut RaylibHandle` is free of any `begin_texture_mode` borrow.
pub fn set_mouse_visible(rl: &mut RaylibHandle, visible: bool) {
    if visible {
        rl.show_cursor();
    } else {
        rl.hide_cursor();
    }
}
