//! core/persistence/mod.rs (v1.0)
//!
//! Per-game persistence: the `game_id` namespace, save JSON, settings,
//! keyboard/gamepad overrides, and project naming. Native files live in the
//! OS data dir; web routes through the shared localStorage save shim.
//!
//! `game_id` is the single namespace key shared by save/settings/keymap/
//! pad_map, capture filenames, and the macOS bundle id. Each module owns its
//! storage contract; this hub only declares them.

pub mod game_id;
pub mod keymap;
pub mod pad_map;
pub mod project_name;
pub mod save;
pub mod settings;
