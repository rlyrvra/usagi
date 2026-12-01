//! features/tools/tilepicker.rs (v3.0)
//!
//! Sprite-sheet viewer for `<project>/sprites.png`. LMB picks one tile and
//! copies its 1-based `spr` index; RMB drag selects a tile-aligned rect and
//! copies `sx,sy,sw,sh` for `sspr`. Selection is shown in the header and
//! outlined on the sheet.
//!
//! Invariants:
//! - Camera (`pos`, `zoom`) is in canvas space; every mouse→sheet mapping
//!   goes through `mouse_to_cell` / `mouse_to_pixel` so the math stays
//!   testable without raylib.
//! - Centering is lazy: `State::new` runs before the sheet loads, so the
//!   first frame with a texture snaps to `centered_pos`. `0` clears
//!   `auto_centered` to re-trigger it.
//! - Pan gestures latch on press-inside-viewport, so a drag that starts on
//!   panel chrome can't grab the sheet when the cursor wanders in.
//! - `space_panning` suppresses LMB selection for the whole drag.
//! - RMB release clamps the end cell; LMB off-sheet clears the selection.
//! - Wheel zoom anchors on the cursor: the sheet pixel under the mouse
//!   stays put across the zoom change.

use super::{HINT_Y, PANEL_H, PANEL_W, PANEL_X, PANEL_Y};
use crate::tools::theme;
use sola_raylib::prelude::*;
use std::path::Path;

const PAN_SPEED: f32 = 400.0;
const ZOOM_STEP: f32 = 0.5;
const ZOOM_MIN: f32 = 0.5;
const ZOOM_MAX: f32 = 20.;
const DEFAULT_ZOOM: f32 = 4.0;
const BG_COLORS: [Color; 3] = [Color::GRAY, Color::BLACK, Color::WHITE];

// Viewport clips the image and overlay so panning can't bleed onto the
// surrounding UI. VIEW_Y sits below the two header lines.
const VIEW_X: f32 = PANEL_X + 2.0;
const VIEW_Y: f32 = PANEL_Y + 90.0;
const VIEW_W: f32 = PANEL_W - 4.0;
const VIEW_H: f32 = HINT_Y - VIEW_Y - 8.0;

/// A finalized pick. `spr_idx` is `Some` only for a single-cell selection;
/// multi-tile rects have no single `spr` index.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Selection {
    pub sx: i32,
    pub sy: i32,
    pub sw: i32,
    pub sh: i32,
    pub spr_idx: Option<i32>,
}

pub(super) struct State {
    pub zoom: f32,
    pub pos: Vector2,
    pub show_overlay: bool,
    pub bg_idx: usize,
    /// Cell size from the project's config `sprite_size` (default 16).
    /// Drives the grid overlay and the click-to-copy index.
    pub sprite_size: i32,
    pub selection: Option<Selection>,
    /// (col, row) where an RMB drag started. `Some` while RMB is held.
    pub drag_start_cell: Option<(i32, i32)>,
    pub mmb_panning: bool,
    pub space_panning: bool,
    pub auto_centered: bool,
}

impl State {
    pub fn new(sprite_size: i32) -> Self {
        Self {
            zoom: DEFAULT_ZOOM,
            pos: default_pos(),
            show_overlay: true,
            bg_idx: 0,
            sprite_size,
            selection: None,
            drag_start_cell: None,
            mmb_panning: false,
            space_panning: false,
            auto_centered: false,
        }
    }
}

fn default_pos() -> Vector2 {
    Vector2::new(VIEW_X + 40.0, VIEW_Y + 40.0)
}

fn centered_pos(tex_w: i32, tex_h: i32, zoom: f32) -> Vector2 {
    let img_w = tex_w as f32 * zoom;
    let img_h = tex_h as f32 * zoom;
    Vector2::new(
        VIEW_X + (VIEW_W - img_w) * 0.5,
        VIEW_Y + (VIEW_H - img_h) * 0.5,
    )
}

/// Returns a transient toast on a clipboard hit. The header readout is the
/// durable channel.
pub(super) fn handle_input(
    rl: &mut RaylibHandle,
    state: &mut State,
    texture: Option<&Texture2D>,
    dt: f32,
) -> Option<String> {
    let pan = PAN_SPEED * dt;
    if rl.is_key_down(KeyboardKey::KEY_A) {
        state.pos.x += pan;
    }
    if rl.is_key_down(KeyboardKey::KEY_D) {
        state.pos.x -= pan;
    }
    if rl.is_key_down(KeyboardKey::KEY_W) {
        state.pos.y += pan;
    }
    if rl.is_key_down(KeyboardKey::KEY_S) {
        state.pos.y -= pan;
    }
    if rl.is_key_pressed(KeyboardKey::KEY_Q) {
        state.zoom = (state.zoom - ZOOM_STEP).max(ZOOM_MIN);
    }
    if rl.is_key_pressed(KeyboardKey::KEY_E) {
        state.zoom = (state.zoom + ZOOM_STEP).min(ZOOM_MAX);
    }
    if rl.is_key_pressed(KeyboardKey::KEY_R) {
        state.show_overlay = !state.show_overlay;
    }
    if rl.is_key_pressed(KeyboardKey::KEY_B) {
        state.bg_idx = (state.bg_idx + 1) % BG_COLORS.len();
    }
    if rl.is_key_pressed(KeyboardKey::KEY_ZERO) {
        state.auto_centered = false;
    }

    let tex = texture?;
    if state.sprite_size <= 0 {
        return None;
    }

    if !state.auto_centered {
        state.zoom = DEFAULT_ZOOM;
        state.pos = centered_pos(tex.width, tex.height, state.zoom);
        state.auto_centered = true;
    }

    let mouse = rl.get_mouse_position();
    let in_viewport = mouse.x >= VIEW_X
        && mouse.x < VIEW_X + VIEW_W
        && mouse.y >= VIEW_Y
        && mouse.y < VIEW_Y + VIEW_H;
    let space_held = rl.is_key_down(KeyboardKey::KEY_SPACE);

    if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_MIDDLE) && in_viewport {
        state.mmb_panning = true;
    }
    if state.mmb_panning {
        if rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_MIDDLE) {
            let delta = rl.get_mouse_delta();
            state.pos.x += delta.x;
            state.pos.y += delta.y;
        } else {
            state.mmb_panning = false;
        }
    }

    if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) && space_held && in_viewport {
        state.space_panning = true;
    }
    if state.space_panning {
        if space_held && rl.is_mouse_button_down(MouseButton::MOUSE_BUTTON_LEFT) {
            let delta = rl.get_mouse_delta();
            state.pos.x += delta.x;
            state.pos.y += delta.y;
        } else {
            state.space_panning = false;
        }
    }

    let wheel = rl.get_mouse_wheel_move();
    if wheel != 0.0 && in_viewport {
        let new_zoom = (state.zoom + wheel * ZOOM_STEP).clamp(ZOOM_MIN, ZOOM_MAX);
        if new_zoom != state.zoom {
            (state.pos, state.zoom) = zoom_to_cursor(mouse, state.pos, state.zoom, new_zoom);
        }
    }

    if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_LEFT) && !space_held && in_viewport {
        match mouse_to_cell(
            mouse,
            state.pos,
            state.zoom,
            state.sprite_size,
            tex.width,
            tex.height,
        ) {
            Some((col, row)) => {
                let cols = tex.width / state.sprite_size;
                if cols <= 0 {
                    return None;
                }
                let idx = row * cols + col + 1;
                let sz = state.sprite_size;
                state.selection = Some(Selection {
                    sx: col * sz,
                    sy: row * sz,
                    sw: sz,
                    sh: sz,
                    spr_idx: Some(idx),
                });
                let s = idx.to_string();
                let ok = rl.set_clipboard_text(&s).is_ok();
                let msg = if ok {
                    format!("copied spr {idx}")
                } else {
                    format!("spr {idx} (clipboard unavailable)")
                };
                crate::msg::info!("{msg}");
                return Some(msg);
            }
            None => {
                // In viewport but off the sheet: clear the active selection.
                if state.selection.is_some() {
                    state.selection = None;
                }
            }
        }
    }

    if rl.is_mouse_button_pressed(MouseButton::MOUSE_BUTTON_RIGHT)
        && in_viewport
        && let Some(cell) = mouse_to_cell(
            mouse,
            state.pos,
            state.zoom,
            state.sprite_size,
            tex.width,
            tex.height,
        )
    {
        state.drag_start_cell = Some(cell);
    }

    if rl.is_mouse_button_released(MouseButton::MOUSE_BUTTON_RIGHT)
        && let Some(start) = state.drag_start_cell.take()
    {
        let end = mouse_to_cell_clamped(
            mouse,
            state.pos,
            state.zoom,
            state.sprite_size,
            tex.width,
            tex.height,
        );
        let (col, row, cw, ch) = normalize_cells(start, end);
        let sz = state.sprite_size;
        let sx = col * sz;
        let sy = row * sz;
        let sw = cw * sz;
        let sh = ch * sz;
        let cols = tex.width / sz;
        let spr_idx = if cw == 1 && ch == 1 && cols > 0 {
            Some(row * cols + col + 1)
        } else {
            None
        };
        state.selection = Some(Selection {
            sx,
            sy,
            sw,
            sh,
            spr_idx,
        });
        let snippet = format!("{sx},{sy},{sw},{sh}");
        let ok = rl.set_clipboard_text(&snippet).is_ok();
        let msg = if ok {
            format!("copied sspr {snippet}")
        } else {
            format!("sspr {snippet} (clipboard unavailable)")
        };
        crate::msg::info!("{msg}");
        return Some(msg);
    }
    None
}

pub(super) fn draw(
    d: &mut RaylibDrawHandle,
    font: &Font,
    state: &State,
    texture: Option<&Texture2D>,
    sprites_path: Option<&Path>,
) {
    const SMALL: f32 = (crate::font::MONOGRAM_SIZE * 2) as f32;
    d.gui_panel(
        Rectangle::new(PANEL_X, PANEL_Y, PANEL_W, PANEL_H),
        "TilePicker",
    );

    if let Some(tex) = texture {
        let tw = tex.width / state.sprite_size;
        let th = tex.height / state.sprite_size;
        d.draw_text_ex(
            font,
            &format!(
                "{}x{}px  |  {}x{} tiles ({} total)  |  zoom {:.1}x  overlay: {}  |  {}",
                tex.width,
                tex.height,
                tw,
                th,
                tw * th,
                state.zoom,
                if state.show_overlay { "on" } else { "off" },
                selection_readout(state.selection),
            ),
            Vector2::new(30.0, PANEL_Y + 30.0),
            SMALL,
            0.0,
            theme::TEXT,
        );
        let mouse = d.get_mouse_position();
        let in_viewport = mouse.x >= VIEW_X
            && mouse.x < VIEW_X + VIEW_W
            && mouse.y >= VIEW_Y
            && mouse.y < VIEW_Y + VIEW_H;
        d.draw_text_ex(
            font,
            &cursor_readout(
                mouse,
                state.pos,
                state.zoom,
                tex.width,
                tex.height,
                in_viewport,
            ),
            Vector2::new(30.0, PANEL_Y + 56.0),
            SMALL,
            0.0,
            theme::TEXT,
        );
    } else {
        let msg = match sprites_path {
            Some(p) => format!("no sprites.png at {}", p.display()),
            None => "no project loaded (pass a path: `usagi tools path/to/project`)".to_string(),
        };
        d.draw_text_ex(
            font,
            &msg,
            Vector2::new(30.0, PANEL_Y + 30.0),
            SMALL,
            0.0,
            theme::TEXT,
        );
    }

    d.draw_rectangle(
        VIEW_X as i32,
        VIEW_Y as i32,
        VIEW_W as i32,
        VIEW_H as i32,
        BG_COLORS[state.bg_idx],
    );

    if let Some(tex) = texture {
        let mouse = d.get_mouse_position();
        let mut clip =
            d.begin_scissor_mode(VIEW_X as i32, VIEW_Y as i32, VIEW_W as i32, VIEW_H as i32);
        clip.draw_texture_ex(tex, state.pos, 0., state.zoom, Color::WHITE);
        if state.show_overlay {
            draw_overlay(&mut clip, font, tex, state);
        }
        // Finalized selection sits behind the in-progress drag preview so
        // both stay visible mid-drag.
        if let Some(sel) = state.selection {
            draw_selection_box(
                &mut clip,
                state,
                sel.sx,
                sel.sy,
                sel.sw,
                sel.sh,
                theme::SELECTION,
            );
        }
        if let Some(start) = state.drag_start_cell
            && state.sprite_size > 0
        {
            let end = mouse_to_cell_clamped(
                mouse,
                state.pos,
                state.zoom,
                state.sprite_size,
                tex.width,
                tex.height,
            );
            let (col, row, cw, ch) = normalize_cells(start, end);
            let sz = state.sprite_size;
            draw_selection_box(
                &mut clip,
                state,
                col * sz,
                row * sz,
                cw * sz,
                ch * sz,
                theme::ACCENT,
            );
        }
    }

    d.draw_text_ex(
        font,
        "WASD/MMB/space+drag: pan  QE/wheel: zoom  R: overlay  B: bg  0: reset  LMB: spr  RMB drag: sspr",
        Vector2::new(30.0, HINT_Y),
        SMALL,
        0.0,
        theme::TEXT_MUTED,
    );
}

fn selection_readout(sel: Option<Selection>) -> String {
    match sel {
        None => "selection: (LMB tile, RMB drag rect)".to_owned(),
        Some(Selection {
            sx,
            sy,
            sw,
            sh,
            spr_idx: Some(idx),
        }) => format!("selected: spr {idx} = sspr {sx},{sy},{sw},{sh}"),
        Some(Selection {
            sx,
            sy,
            sw,
            sh,
            spr_idx: None,
        }) => format!("selected: sspr {sx},{sy},{sw},{sh}"),
    }
}

fn draw_selection_box<T: RaylibDraw>(
    d: &mut T,
    state: &State,
    sx: i32,
    sy: i32,
    sw: i32,
    sh: i32,
    color: Color,
) {
    let x = state.pos.x + sx as f32 * state.zoom;
    let y = state.pos.y + sy as f32 * state.zoom;
    let w = sw as f32 * state.zoom;
    let h = sh as f32 * state.zoom;
    let thick = (state.zoom * 0.75).max(2.0);
    d.draw_rectangle_lines_ex(Rectangle::new(x, y, w, h), thick, color);
}

fn draw_overlay<T: RaylibDraw>(d: &mut T, font: &Font, tex: &Texture2D, state: &State) {
    let cols = tex.width / state.sprite_size;
    let rows = tex.height / state.sprite_size;
    if cols <= 0 || rows <= 0 {
        return;
    }
    let cell = state.sprite_size as f32 * state.zoom;
    let overlay = Color::new(0, 180, 200, 220);
    let size = (crate::font::MONOGRAM_SIZE * 2) as f32;

    for row in 0..rows {
        for col in 0..cols {
            let idx = row * cols + col + 1;
            let x = state.pos.x + col as f32 * cell + 2.0;
            let y = state.pos.y + row as f32 * cell + 2.0;
            d.draw_text_ex(
                font,
                &idx.to_string(),
                Vector2::new(x, y),
                size,
                0.0,
                overlay,
            );
        }
    }

    let thick = (2.0 * state.zoom / 4.0).max(1.0);
    let w = tex.width as f32 * state.zoom;
    let h = tex.height as f32 * state.zoom;
    for r in 0..=rows {
        let y = state.pos.y + r as f32 * cell;
        d.draw_line_ex(
            Vector2::new(state.pos.x, y),
            Vector2::new(state.pos.x + w, y),
            thick,
            overlay,
        );
    }
    for c in 0..=cols {
        let x = state.pos.x + c as f32 * cell;
        d.draw_line_ex(
            Vector2::new(x, state.pos.y),
            Vector2::new(x, state.pos.y + h),
            thick,
            overlay,
        );
    }
}

fn mouse_to_cell(
    mouse: Vector2,
    pos: Vector2,
    zoom: f32,
    sprite_size: i32,
    sheet_w: i32,
    sheet_h: i32,
) -> Option<(i32, i32)> {
    if sprite_size <= 0 || zoom <= 0.0 {
        return None;
    }
    let cell = sprite_size as f32 * zoom;
    let col = ((mouse.x - pos.x) / cell).floor() as i32;
    let row = ((mouse.y - pos.y) / cell).floor() as i32;
    let cols = sheet_w / sprite_size;
    let rows = sheet_h / sprite_size;
    if col < 0 || row < 0 || col >= cols || row >= rows {
        return None;
    }
    Some((col, row))
}

/// Clamps instead of returning `None`, so an RMB drag can release outside
/// the sheet and still produce a valid rect.
fn mouse_to_cell_clamped(
    mouse: Vector2,
    pos: Vector2,
    zoom: f32,
    sprite_size: i32,
    sheet_w: i32,
    sheet_h: i32,
) -> (i32, i32) {
    let cell = (sprite_size as f32 * zoom).max(f32::EPSILON);
    let col = ((mouse.x - pos.x) / cell).floor() as i32;
    let row = ((mouse.y - pos.y) / cell).floor() as i32;
    let cols = (sheet_w / sprite_size).max(1);
    let rows = (sheet_h / sprite_size).max(1);
    (col.clamp(0, cols - 1), row.clamp(0, rows - 1))
}

/// Inclusive of both endpoints: same-cell press/release yields 1x1, not 0x0.
fn normalize_cells(a: (i32, i32), b: (i32, i32)) -> (i32, i32, i32, i32) {
    let col_min = a.0.min(b.0);
    let col_max = a.0.max(b.0);
    let row_min = a.1.min(b.1);
    let row_max = a.1.max(b.1);
    (
        col_min,
        row_min,
        col_max - col_min + 1,
        row_max - row_min + 1,
    )
}

/// Independent of `sprite_size`: the readout is arbitrary pixel coords.
fn mouse_to_pixel(
    mouse: Vector2,
    pos: Vector2,
    zoom: f32,
    sheet_w: i32,
    sheet_h: i32,
) -> Option<(i32, i32)> {
    if zoom <= 0.0 {
        return None;
    }
    let x = ((mouse.x - pos.x) / zoom).floor() as i32;
    let y = ((mouse.y - pos.y) / zoom).floor() as i32;
    if x < 0 || y < 0 || x >= sheet_w || y >= sheet_h {
        return None;
    }
    Some((x, y))
}

fn cursor_readout(
    mouse: Vector2,
    pos: Vector2,
    zoom: f32,
    sheet_w: i32,
    sheet_h: i32,
    in_viewport: bool,
) -> String {
    if !in_viewport {
        return "cursor: -".to_owned();
    }
    match mouse_to_pixel(mouse, pos, zoom, sheet_w, sheet_h) {
        Some((x, y)) => format!("cursor: ({x}, {y})"),
        None => "cursor: (off sheet)".to_owned(),
    }
}

fn zoom_to_cursor(mouse: Vector2, pos: Vector2, old_zoom: f32, new_zoom: f32) -> (Vector2, f32) {
    let wx = (mouse.x - pos.x) / old_zoom;
    let wy = (mouse.y - pos.y) / old_zoom;
    let new_pos = Vector2::new(mouse.x - wx * new_zoom, mouse.y - wy * new_zoom);
    (new_pos, new_zoom)
}

#[cfg(test)]
mod tests;
