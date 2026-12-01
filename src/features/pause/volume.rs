//! features/pause/volume.rs (v3.0)
//!
//! Five-bar volume meter with Pico-8-style 20% steps, used by the Settings
//! view's Music / SFX rows. Step math and bar count are pure so they can be
//! unit-tested without a raylib handle.
//!
//! `step_volume` snaps before stepping, so a value loaded off-grid from disk
//! lands on the meter's grid instead of drifting between cells.

use crate::palette;
use crate::palette::Pal;
use sola_raylib::prelude::*;

const VOLUME_STEPS: f32 = 5.0;
const VOLUME_STEP: f32 = 1.0 / VOLUME_STEPS;

pub(super) fn step_volume(current: f32, dir: i32) -> f32 {
    let snapped = (current * VOLUME_STEPS).round() / VOLUME_STEPS;
    let next = snapped + dir as f32 * VOLUME_STEP;
    next.clamp(0.0, 1.0)
}

pub(super) fn volume_bars_filled(v: f32) -> usize {
    (v.clamp(0.0, 1.0) * VOLUME_STEPS).round() as usize
}

/// Meter plus a percentage readout. The readout is dropped when it would clip
/// the right edge (narrow configs like 128x128); the bars always render.
pub(super) fn draw_volume_bars<D: RaylibDraw>(
    d: &mut D,
    font: &Font,
    x: f32,
    y: f32,
    v: f32,
    res: crate::config::Resolution,
) {
    let cell_w = 6.0_f32;
    let cell_h = (crate::font::MONOGRAM_SIZE as f32 * 0.7).round();
    let gap = 2.0_f32;
    let cell_top = y + (crate::font::MONOGRAM_SIZE as f32 - cell_h) * 0.5;
    let filled = volume_bars_filled(v);
    let total = VOLUME_STEPS as usize;
    let color = palette::engine_color(Pal::White);

    for i in 0..total {
        let cx = x + (i as f32) * (cell_w + gap);
        if i < filled {
            d.draw_rectangle(
                cx as i32,
                cell_top as i32,
                cell_w as i32,
                cell_h as i32,
                color,
            );
        } else {
            d.draw_rectangle_lines_ex(
                Rectangle {
                    x: cx.round(),
                    y: cell_top.round(),
                    width: cell_w.round(),
                    height: cell_h.round(),
                },
                1.0,
                color,
            );
        }
    }

    let pct = (v.clamp(0.0, 1.0) * 100.0).round() as i32;
    let pct_text = format!("{pct}%");
    let bars_w = (total as f32) * cell_w + ((total - 1) as f32) * gap;
    let pct_x = x + bars_w + 6.0;
    let pct_m = font.measure_text(&pct_text, crate::font::MONOGRAM_SIZE as f32, 0.0);
    let margin = 4.0;
    if pct_x + pct_m.x + margin <= res.w {
        d.draw_text_ex(
            font,
            &pct_text,
            Vector2::new(pct_x, y),
            crate::font::MONOGRAM_SIZE as f32,
            0.0,
            color,
        );
    }
}

#[cfg(test)]
mod tests;
