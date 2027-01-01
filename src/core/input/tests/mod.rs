//! core/input/tests/mod.rs (v2.2)
//!
//! 32 tests, grouped by the module Phase 5 will split each concern into, so
//! relocation is a file move rather than a re-sort. No shared harness: the
//! only helper (`sampled_with`) is swallow-specific and lives there.
//!
//! Every submodule imports explicitly from `crate::input` — no glob chains.
//! Descendant modules can name the parent's private items (`BINDINGS`,
//! `effective_face_buttons`, `mouse_button_from_u32`, `InputState` fields),
//! which is what keeps these tests headless.

mod action;
mod binding;
mod conf_binds;
mod gamepad;
mod mapping;
mod mouse;
mod swallow;
mod touch;
mod touch_overlay;
