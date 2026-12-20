//! features/mod.rs (v1.6)
//!
//! Self-contained engine capabilities: pause, tools, capture, launcher,
//! menu_items, console (P2.4), profiler (P2.9). The rendering-support subsystems (pixels, effect, shader,
//! recolor) reclassified to core under ruling R1 — they are shared engine
//! state, not user-facing capabilities.
//!
//! Dependency rule: `features` never depends on `session`. Side effects that
//! need session state are emitted as actions (see `pause::PauseAction`).
//!
//! The native-only modules carry the same cfg gate here as on their `main.rs`
//! re-exports; change them together.

// capture (GIF recorder + screenshots), launcher, and tools (jukebox,
// tilepicker, ...) drive desktop windows/filesystems: they stay out of the
// web and Android runtimes, whose bundles are immutable and which have no
// developer filesystem. menu_items/pause run everywhere.
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
pub mod capture;
pub mod console;
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
pub mod launcher;
pub mod menu_items;
pub mod pause;
pub mod profiler;
// v1.6: `tools` carries the android gate too. Its submodules import
// `crate::tools::theme`, which only resolves when lib.rs's
// `pub use features::tools` exists — and that re-export is excluded on
// android (as on web). Without the matching gate here the android cdylib
// build fails with `unresolved import crate::tools` (Checkpoint A
// regression, fixed v4.4); the runbook's "tools are desktop-only on
// android, as on web" is now true at both gates.
#[cfg(not(any(target_os = "emscripten", target_os = "android")))]
pub mod tools;
