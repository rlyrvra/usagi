//! core/input/tests/touch_overlay.rs (v1.6)
//!
//! Layout math and hit-test rect geometry for the touch overlay. No raylib
//! handle needed — `default_position` and the half-open rect test are pure.
//! 5 tests (the v1.6 one covers detect-mode construction state).

use crate::input::{
    ACTION_BTN1, ACTION_BTN2, ACTION_BTN3, ACTION_BTN4, ACTION_DOWN, ACTION_LEFT, ACTION_RIGHT,
    ACTION_START, ACTION_UP, default_position, touch_overlay_in_rect as in_rect,
};
use sola_raylib::prelude::*;

#[test]
fn default_position_for_dpad_forms_cross() {
    let (ux, uy) = default_position(ACTION_UP, 320.0, 180.0, 16.0, 16.0);
    let (lx, ly) = default_position(ACTION_LEFT, 320.0, 180.0, 16.0, 16.0);
    let (rx, _) = default_position(ACTION_RIGHT, 320.0, 180.0, 16.0, 16.0);
    let (dx, dy) = default_position(ACTION_DOWN, 320.0, 180.0, 16.0, 16.0);
    assert_eq!(ux, dx, "UP and DOWN must share a column");
    assert!(uy < ly, "UP must sit above LEFT");
    assert!(dy > ly, "DOWN must sit below LEFT");
    assert!(lx < rx, "LEFT must sit left of RIGHT");
}

#[test]
fn default_position_start_is_top_center() {
    let (x, y) = default_position(ACTION_START, 320.0, 180.0, 16.0, 16.0);
    assert_eq!((x, y), ((320.0 - 16.0) * 0.5, 20.0));
}

#[test]
fn default_position_for_face_forms_diamond() {
    let (n_x, n_y) = default_position(ACTION_BTN3, 320.0, 180.0, 16.0, 16.0);
    let (w_x, w_y) = default_position(ACTION_BTN4, 320.0, 180.0, 16.0, 16.0);
    let (e_x, e_y) = default_position(ACTION_BTN2, 320.0, 180.0, 16.0, 16.0);
    let (s_x, s_y) = default_position(ACTION_BTN1, 320.0, 180.0, 16.0, 16.0);
    assert_eq!(n_x, s_x, "north/south share a column");
    assert_eq!(w_y, e_y, "west/east share a row");
    assert!(n_y < w_y, "north above west");
    assert!(s_y > w_y, "south below west");
    assert!(w_x < e_x, "west left of east");
}

#[test]
fn in_rect_is_half_open() {
    let r = Rectangle {
        x: 10.0,
        y: 10.0,
        width: 16.0,
        height: 16.0,
    };
    assert!(in_rect(Vector2::new(10.0, 10.0), r));
    assert!(in_rect(Vector2::new(25.9, 25.9), r));
    assert!(!in_rect(Vector2::new(26.0, 20.0), r));
    assert!(!in_rect(Vector2::new(9.9, 20.0), r));
}

#[test]
fn dormant_overlay_construction_carries_the_detect_start_state() {
    // v1.3 detect mode: the dormant flag survives construction so the first
    // update() can watch for the activating touch; platform-scoped overlays
    // start active.
    let images = crate::core::assets::SpriteLibrary::empty();
    let dormant = crate::input::TouchOverlay::new(&[ACTION_BTN1], &images, 1.0, 1.0, true);
    assert!(dormant.is_dormant());
    assert!(dormant.is_empty(), "empty library degrades to no buttons");
    let active = crate::input::TouchOverlay::new(&[ACTION_BTN1], &images, 1.0, 1.0, false);
    assert!(!active.is_dormant());
}

#[test]
fn window_cell_tracks_the_short_window_side() {
    // v1.4: the field device (1900x1200) must reproduce the v3.3.4-era
    // ~190px buttons; equal-side windows scale off the same fraction.
    let (w, h) = (1900.0, 1200.0);
    let cell = crate::input::window_cell(w, h);
    assert!((cell - 1200.0 * 0.16).abs() < 0.01, "cell {cell}");
    // Square window: same fraction of the (only) side.
    let cell_sq = crate::input::window_cell(800.0, 800.0);
    assert!((cell_sq - 800.0 * 0.16).abs() < 0.01, "cell {cell_sq}");
    // A landscape phone: the short side drives it.
    let cell_phone = crate::input::window_cell(2400.0, 1080.0);
    assert!(
        (cell_phone - 1080.0 * 0.16).abs() < 0.01,
        "cell {cell_phone}"
    );
}

#[test]
fn window_cell_clamps_small_windows_and_huge_surfaces() {
    // Small desktop windows keep a tappable floor.
    let small = crate::input::window_cell(640.0, 360.0);
    assert!(small >= 48.0, "cell {small} below the 48px tap floor");
    // Huge surfaces must not balloon the clusters.
    let huge = crate::input::window_cell(3840.0, 2160.0);
    assert!(huge <= 220.0, "cell {huge} above the 220px cap");
    // Degenerate sizes fall back to the floor, not NaN.
    let bad = crate::input::window_cell(f32::NAN, 100.0);
    assert!((bad - 48.0).abs() < 0.01, "cell {bad}");
}

#[test]
fn field_device_layout_keeps_cluster_geometry_and_stays_onscreen() {
    // The regression's device: 1900x1200, 64px sprites (aspect-fit fills
    // the whole cell). The D-pad cross and the face diamond must keep
    // their geometry and stay fully inside the window.
    let (w, h) = (1900.0f32, 1200.0f32);
    let cell = crate::input::window_cell(w, h);
    let (ux, uy) = default_position(ACTION_UP, w, h, cell, cell);
    let (lx, ly) = default_position(ACTION_LEFT, w, h, cell, cell);
    let (rx, _) = default_position(ACTION_RIGHT, w, h, cell, cell);
    let (dx, dy) = default_position(ACTION_DOWN, w, h, cell, cell);
    assert_eq!(ux, dx, "UP/DOWN share a column");
    assert!(uy < ly && dy > ly, "cross rows order");
    assert!(lx < rx, "cross columns order");
    // Cross fully onscreen (left edge margin, bottom edge below the
    // DOWN row).
    assert!(lx >= 20.0, "left margin");
    assert!(dy + cell <= h, "DOWN cell fits above the bottom edge");
    // Face diamond: BTN1 (south) fully onscreen too.
    let (s_x, s_y) = default_position(crate::input::ACTION_BTN1, w, h, cell, cell);
    assert!(s_x + cell <= w, "BTN1 right edge inside the window");
    assert!(s_y + cell <= h, "BTN1 bottom edge inside the window");
    // START stays top-center.
    let (st_x, st_y) = default_position(ACTION_START, w, h, cell, cell);
    assert!((st_x - (w - cell) * 0.5).abs() < 0.01, "START x");
    assert!((st_y - 20.0).abs() < 0.01, "START y");
}
