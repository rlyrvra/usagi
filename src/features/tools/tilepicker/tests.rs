//! features/tools/tilepicker/tests.rs (v2.0)
//!
//! Pure geometry: cell mapping, clamping, rect normalization, readouts, and
//! cursor-anchored zoom. No raylib handle. 16 tests.

use super::*;

#[test]
fn mouse_to_cell_inside_image_at_default_zoom() {
    let pos = Vector2::new(100.0, 50.0);
    // 16px cells at zoom 2 -> 32 screen px per cell.
    let cell = mouse_to_cell(
        Vector2::new(pos.x + 33.0, pos.y + 1.0),
        pos,
        2.0,
        16,
        128,
        64,
    );
    assert_eq!(cell, Some((1, 0)));
}

#[test]
fn mouse_to_cell_returns_none_outside_image() {
    let pos = Vector2::new(100.0, 50.0);
    assert!(mouse_to_cell(Vector2::new(50.0, 50.0), pos, 1.0, 16, 128, 64).is_none());
    assert!(
        mouse_to_cell(
            Vector2::new(pos.x + 129.0, pos.y + 5.0),
            pos,
            1.0,
            16,
            128,
            64
        )
        .is_none()
    );
}

#[test]
fn mouse_to_cell_respects_custom_sprite_size() {
    let pos = Vector2::zero();
    let cell = mouse_to_cell(Vector2::new(15.0, 0.0), pos, 1.0, 8, 64, 32);
    assert_eq!(cell, Some((1, 0)));
    let cell = mouse_to_cell(Vector2::new(15.0, 0.0), pos, 1.0, 32, 128, 64);
    assert_eq!(cell, Some((0, 0)));
}

#[test]
fn mouse_to_cell_clamped_pulls_back_when_outside() {
    let pos = Vector2::zero();
    let clamped = mouse_to_cell_clamped(Vector2::new(-50.0, -50.0), pos, 2.0, 16, 64, 32);
    assert_eq!(clamped, (0, 0));
    let clamped = mouse_to_cell_clamped(Vector2::new(9999.0, 9999.0), pos, 2.0, 16, 64, 32);
    assert_eq!(clamped, (3, 1));
}

#[test]
fn normalize_cells_handles_any_drag_direction() {
    assert_eq!(normalize_cells((1, 1), (3, 4)), (1, 1, 3, 4));
    assert_eq!(normalize_cells((3, 4), (1, 1)), (1, 1, 3, 4));
    assert_eq!(normalize_cells((5, 0), (2, 2)), (2, 0, 4, 3));
    assert_eq!(normalize_cells((0, 5), (4, 1)), (0, 1, 5, 5));
}

#[test]
fn normalize_cells_single_cell_is_one_by_one() {
    assert_eq!(normalize_cells((2, 3), (2, 3)), (2, 3, 1, 1));
}

#[test]
fn selection_readout_no_selection_hints_at_controls() {
    let s = selection_readout(None);
    assert!(s.contains("LMB"), "got: {s}");
    assert!(s.contains("RMB"), "got: {s}");
}

#[test]
fn selection_readout_single_tile_shows_spr_and_sspr() {
    let s = selection_readout(Some(Selection {
        sx: 16,
        sy: 0,
        sw: 16,
        sh: 16,
        spr_idx: Some(2),
    }));
    assert!(s.contains("spr 2"), "got: {s}");
    assert!(s.contains("sspr 16,0,16,16"), "got: {s}");
}

#[test]
fn selection_readout_multi_tile_shows_only_sspr() {
    let s = selection_readout(Some(Selection {
        sx: 0,
        sy: 16,
        sw: 48,
        sh: 32,
        spr_idx: None,
    }));
    assert!(s.contains("sspr 0,16,48,32"), "got: {s}");
    assert!(!s.contains(" = "), "should not show a spr index: {s}");
    assert!(s.starts_with("selected: sspr"), "got: {s}");
}

#[test]
fn mouse_to_pixel_inside_image() {
    let pos = Vector2::new(100.0, 50.0);
    let px = mouse_to_pixel(Vector2::new(110.0, 56.0), pos, 4.0, 32, 32);
    assert_eq!(px, Some((2, 1)));
}

#[test]
fn mouse_to_pixel_outside_image_returns_none() {
    let pos = Vector2::new(0.0, 0.0);
    assert!(mouse_to_pixel(Vector2::new(-1.0, 0.0), pos, 1.0, 32, 32).is_none());
    assert!(mouse_to_pixel(Vector2::new(32.0, 0.0), pos, 1.0, 32, 32).is_none());
    assert!(mouse_to_pixel(Vector2::new(0.0, 32.0), pos, 1.0, 32, 32).is_none());
}

#[test]
fn cursor_readout_outside_viewport_shows_dash() {
    let s = cursor_readout(Vector2::zero(), Vector2::zero(), 1.0, 32, 32, false);
    assert_eq!(s, "cursor: -");
}

#[test]
fn cursor_readout_off_sheet_says_so() {
    let pos = Vector2::new(100.0, 100.0);
    let s = cursor_readout(Vector2::new(0.0, 0.0), pos, 1.0, 32, 32, true);
    assert!(s.contains("off sheet"), "got: {s}");
}

#[test]
fn cursor_readout_on_image_shows_pixel_coords() {
    let s = cursor_readout(Vector2::new(48.0, 24.0), Vector2::zero(), 2.0, 64, 64, true);
    assert_eq!(s, "cursor: (24, 12)");
}

#[test]
fn zoom_to_cursor_keeps_pixel_under_cursor_anchored() {
    let mouse = Vector2::new(110.0, 55.0);
    let (new_pos, new_zoom) = zoom_to_cursor(mouse, Vector2::new(100.0, 50.0), 1.0, 2.0);
    assert_eq!(new_zoom, 2.0);
    let wx = (mouse.x - new_pos.x) / new_zoom;
    let wy = (mouse.y - new_pos.y) / new_zoom;
    assert!((wx - 10.0).abs() < 1e-4, "wx={wx}");
    assert!((wy - 5.0).abs() < 1e-4, "wy={wy}");
}

#[test]
fn zoom_to_cursor_works_zooming_out() {
    let mouse = Vector2::new(200.0, 120.0);
    let pos = Vector2::new(40.0, 30.0);
    let (new_pos, _) = zoom_to_cursor(mouse, pos, 2.0, 1.0);
    let wx_old = (mouse.x - pos.x) / 2.0;
    let wx_new = (mouse.x - new_pos.x) / 1.0;
    assert!((wx_old - wx_new).abs() < 1e-4, "old={wx_old} new={wx_new}");
}
