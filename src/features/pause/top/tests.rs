//! features/pause/top/tests.rs (v2.0)
//!
//! Row resolution with and without Lua-registered menu items. 2 tests.

use super::*;

#[test]
fn resolve_row_with_no_menu_items_matches_static_layout() {
    assert!(matches!(resolve_row(0, 0), Some(TopRow::Continue)));
    assert!(matches!(resolve_row(1, 0), Some(TopRow::Settings)));
    assert!(matches!(resolve_row(2, 0), Some(TopRow::Clear)));
    assert!(matches!(resolve_row(3, 0), Some(TopRow::Reset)));
    #[cfg(not(target_os = "emscripten"))]
    assert!(matches!(resolve_row(4, 0), Some(TopRow::Quit)));
}

#[test]
fn resolve_row_shifts_static_rows_when_menu_items_registered() {
    assert!(matches!(resolve_row(0, 2), Some(TopRow::Continue)));
    assert!(matches!(resolve_row(1, 2), Some(TopRow::MenuItem(0))));
    assert!(matches!(resolve_row(2, 2), Some(TopRow::MenuItem(1))));
    assert!(matches!(resolve_row(3, 2), Some(TopRow::Settings)));
    assert!(matches!(resolve_row(4, 2), Some(TopRow::Clear)));
}
