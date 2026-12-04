//! core/platform/render.rs (v3.1)
//!
//! Final RT-to-window blit and the on-screen error overlay.
//!
//! `game_view_transform` is shared with `crate::input`'s mouse inversion:
//! both must use the identical transform or clicks land offset from where
//! the player aimed. Rotation (0/90/180/270) swaps the fit footprint at
//! 90/270; the returned top-left is the axis-aligned footprint corner.
//! v3.1 adds the `screen_fit` mapping (letterbox / stretch / cover, see
//! `config::ScreenFit`) and the `pixel_perfect = auto` high-DPI flooring
//! policy (`config::PixelPerfect`), both threaded through the same shared
//! transform so input stays glued to the blit under every combination.
//!
//! Shake offsets are in game pixels, rotated with the display so they stay
//! consistent with the visible orientation.
//!
//! The error overlay word-wraps to the window width; tokens wider than the
//! box (Lua chunk paths) hard-break per char.

use crate::config::{PixelPerfect, Resolution, ScreenFit};
use sola_raylib::prelude::*;

/// The RT-to-window mapping produced by `game_view_transform`. One struct so
/// the blit, the input inversion, and the shake math all read the same shape
/// (per-axis scales make stretch expressible without a second code path).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewTransform {
    pub scale_x: f32,
    pub scale_y: f32,
    pub top_left_x: f32,
    pub top_left_y: f32,
}

impl ViewTransform {
    /// The uniform-scale view (letterbox / cover) as a convenience for the
    /// shake math and call sites that want one number.
    pub fn scale(self) -> f32 {
        self.scale_x
    }
}

/// The integer-scale flooring shared by the `On` and `Auto` policies. `On`
/// always floors; `Auto` floors only when flooring wastes at most 15% of
/// the continuous fit (2x is kept for a 2.3x window; a 2.6x window keeps
/// the fractional scale instead of burning 25% of the screen). The 0.02
/// nudge before flooring keeps sub-pixel rounding in the reported window
/// size under fractional display scaling (e.g. 639px for a 640px 2x
/// window) from dropping 1.997 to 1x.
fn apply_pixel_perfect(scale: f32, pp: PixelPerfect) -> f32 {
    match pp {
        PixelPerfect::Off => scale,
        PixelPerfect::On => (scale + 0.02).floor().max(1.0),
        PixelPerfect::Auto => {
            let int = (scale + 0.02).floor();
            if int >= 1.0 && scale - int <= 0.15 * int {
                int
            } else {
                scale
            }
        }
    }
}

/// Maps the game RT onto the window. Shared with `crate::input` so mouse
/// coords invert through exactly the transform that drew the frame.
/// `rotation` is degrees clockwise; 90/270 swap the effective footprint so
/// a rotated frame still fits.
pub fn game_view_transform(
    screen_w: i32,
    screen_h: i32,
    res: Resolution,
    pixel_perfect: PixelPerfect,
    fit: ScreenFit,
    rotation: u16,
) -> ViewTransform {
    // Fit against the rotated footprint: 90/270 swap width and height.
    let (fit_w, fit_h) = if rotation % 180 == 90 {
        (res.h, res.w)
    } else {
        (res.w, res.h)
    };
    match fit {
        // Stretch ignores aspect (and integer flooring — flooring per-axis
        // would tear the image in two different directions).
        ScreenFit::Stretch => ViewTransform {
            scale_x: screen_w as f32 / fit_w,
            scale_y: screen_h as f32 / fit_h,
            top_left_x: 0.0,
            top_left_y: 0.0,
        },
        ScreenFit::Letterbox | ScreenFit::Cover => {
            let mut scale = if fit == ScreenFit::Cover {
                (screen_w as f32 / fit_w).max(screen_h as f32 / fit_h)
            } else {
                (screen_w as f32 / fit_w).min(screen_h as f32 / fit_h)
            };
            scale = apply_pixel_perfect(scale, pixel_perfect);
            if scale < 1.0 {
                scale = 1.0;
            }
            let (foot_w, foot_h) = footprint(res, scale, rotation);
            let top_left_x = (screen_w / 2) as f32 - foot_w / 2.0;
            let top_left_y = (screen_h / 2) as f32 - foot_h / 2.0;
            ViewTransform {
                scale_x: scale,
                scale_y: scale,
                top_left_x,
                top_left_y,
            }
        }
    }
}

/// On-screen footprint of the scaled RT. 90/270 swap the dimensions since
/// a 90deg turn of a rectangle stays axis-aligned.
pub fn footprint(res: Resolution, scale: f32, rotation: u16) -> (f32, f32) {
    if rotation % 180 == 90 {
        (res.h * scale, res.w * scale)
    } else {
        (res.w * scale, res.h * scale)
    }
}

/// Rotates a screen-space vector clockwise (y-down), matching how
/// `draw_texture_pro` rotates the blit. Pass `(360 - rotation) % 360` for
/// the inverse.
pub fn rotate_vec(x: f32, y: f32, rotation: u16) -> (f32, f32) {
    match rotation % 360 {
        90 => (-y, x),
        180 => (-x, -y),
        270 => (y, -x),
        _ => (x, y),
    }
}

/// Draws the game RT to the screen using the shared view transform. Generic
/// over the draw handle so it composes with `RaylibShaderMode` as well as
/// the plain `RaylibDrawHandle`. `shake` is in game pixels, added after
/// upscaling so it looks the same at any window size.
#[allow(clippy::too_many_arguments)]
pub fn draw_render_target<D: RaylibDraw>(
    d: &mut D,
    rt: &mut RenderTexture2D,
    screen_w: i32,
    screen_h: i32,
    res: Resolution,
    pixel_perfect: PixelPerfect,
    fit: ScreenFit,
    shake: (f32, f32),
    rotation: u16,
) {
    let vt = game_view_transform(screen_w, screen_h, res, pixel_perfect, fit, rotation);
    let scaled_w = res.w * vt.scale_x;
    let scaled_h = res.h * vt.scale_y;
    // Shake is defined in game pixels; rotate it into screen space, then
    // scale per axis (per-axis only differs from uniform for `stretch`).
    let (rx, ry) = rotate_vec(shake.0, shake.1, rotation);
    let (sx, sy) = (rx * vt.scale_x, ry * vt.scale_y);
    // The RT rotates about its center (origin), placed at the screen
    // center, so 90/180/270 turns stay centered in the window.
    let dest_rect = Rectangle {
        x: (screen_w / 2) as f32 + sx,
        y: (screen_h / 2) as f32 + sy,
        width: scaled_w,
        height: scaled_h,
    };
    let origin = Vector2::new(scaled_w / 2.0, scaled_h / 2.0);
    d.draw_texture_pro(
        rt.texture(),
        Rectangle {
            x: 0.0,
            y: 0.0,
            width: res.w,
            height: -res.h,
        },
        dest_rect,
        origin,
        rotation as f32,
        Color::WHITE,
    );
}

/// Greedy word-wrap to `max_w` using `measure`. Over-wide tokens hard-break
/// per char; empty input lines pass through. `measure` is a closure so
/// tests can swap in a fixed-width fake without a Font.
fn wrap_to_width<M: Fn(&str) -> f32>(measure: M, text: &str, max_w: f32) -> Vec<String> {
    let mut out = Vec::new();
    for line in text.lines() {
        if line.is_empty() {
            out.push(String::new());
            continue;
        }
        let mut current = String::new();
        // `split_inclusive` keeps trailing whitespace attached to each
        // token so inter-word spacing survives across the wrap boundary
        // (where it would otherwise get trimmed away).
        for token in line.split_inclusive(char::is_whitespace) {
            let candidate = format!("{current}{token}");
            if measure(&candidate) <= max_w {
                current = candidate;
                continue;
            }
            if !current.is_empty() {
                out.push(current.trim().to_string());
                current.clear();
            }
            if measure(token) <= max_w {
                current.push_str(token);
                continue;
            }
            for ch in token.chars() {
                let mut trial = current.clone();
                trial.push(ch);
                if measure(&trial) > max_w && !current.is_empty() {
                    out.push(current.trim().to_string());
                    current.clear();
                }
                current.push(ch);
            }
        }
        if !current.is_empty() {
            out.push(current.trim().to_string());
        }
    }
    out
}

/// Full-width error banner at the bottom of the window. Shown only when
/// user Lua has errored; cleared on successful reload or F5 reset.
pub fn draw_error_overlay(
    d: &mut RaylibDrawHandle,
    font: &Font,
    err: &str,
    screen_w: i32,
    screen_h: i32,
) {
    const PADDING: i32 = 12;
    // Integer multiple of MONOGRAM_SIZE so the upscale stays clean.
    const TITLE_SIZE: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
    const MSG_SIZE: f32 = TITLE_SIZE;
    const FOOTER_SIZE: f32 = TITLE_SIZE;
    const LINE_H: f32 = MSG_SIZE + 4.0;
    const MAX_LINES: usize = 8;
    let max_w = ((screen_w - PADDING * 2).max(0)) as f32;
    let wrapped = wrap_to_width(|s| font.measure_text(s, MSG_SIZE, 0.0).x, err, max_w);
    let shown = wrapped.len().min(MAX_LINES) as f32;
    let truncated = wrapped.len() > MAX_LINES;
    let footer = "fix & save to reload   \u{00b7}   Ctrl+R or F5 to reset";
    let content_h = TITLE_SIZE
        + 8.0
        + shown * LINE_H
        + if truncated { LINE_H } else { 0.0 }
        + 10.0
        + FOOTER_SIZE;
    let box_h = content_h as i32 + PADDING * 2;
    let box_y = screen_h - box_h;
    d.draw_rectangle(0, box_y, screen_w, box_h, Color::new(30, 10, 10, 235));
    d.draw_rectangle(0, box_y, screen_w, 2, Color::new(220, 60, 60, 255));
    let mut y = (box_y + PADDING) as f32;
    d.draw_text_ex(
        font,
        "Lua error",
        Vector2::new(PADDING as f32, y),
        TITLE_SIZE,
        0.0,
        Color::new(220, 60, 60, 255),
    );
    y += TITLE_SIZE + 8.0;
    for line in wrapped.iter().take(MAX_LINES) {
        d.draw_text_ex(
            font,
            line,
            Vector2::new(PADDING as f32, y),
            MSG_SIZE,
            0.0,
            Color::WHITE,
        );
        y += LINE_H;
    }
    if truncated {
        d.draw_text_ex(
            font,
            "\u{2026}",
            Vector2::new(PADDING as f32, y),
            MSG_SIZE,
            0.0,
            Color::WHITE,
        );
        y += LINE_H;
    }
    y += 10.0;
    d.draw_text_ex(
        font,
        footer,
        Vector2::new(PADDING as f32, y),
        FOOTER_SIZE,
        0.0,
        Color::new(180, 180, 180, 255),
    );
}

#[cfg(test)]
mod tests;
