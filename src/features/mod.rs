//! features/mod.rs (v1.5)
//!
//! Self-contained engine capabilities: pause, tools, capture, launcher,
//! menu_items. The rendering-support subsystems (pixels, effect, shader,
//! recolor) reclassified to core under ruling R1 — they are shared engine
//! state, not user-facing capabilities.
//!
//! Dependency rule: `features` never depends on `session`. Side effects that
//! need session state are emitted as actions (see `pause::PauseAction`).
//!
//! The native-only modules carry the same cfg gate here as on their `main.rs`
//! re-exports; change them together.

#[cfg(not(target_os = "emscripten"))]
pub mod capture;
#[cfg(not(target_os = "emscripten"))]
pub mod launcher;
pub mod menu_items;
pub mod pause;
#[cfg(not(target_os = "emscripten"))]
pub mod tools;
