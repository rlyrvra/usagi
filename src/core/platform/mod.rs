//! core/platform/mod.rs (v1.1)
//!
//! Platform-facing helpers: the game-RT-to-window blit and the view transform
//! shared with mouse inversion (`render`), plus window and bundle icons
//! (`icon`).
//!
//! Landed: Phase 4a (render), Phase 4b (icon). No `display` module: the
//! display/scaling diagnostic lives in `session::frame()` and has no separate
//! home assigned.

pub mod icon;
pub mod render;
