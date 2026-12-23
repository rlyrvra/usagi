//! core/mod.rs (v1.10)
//!
//! Shared subsystems: error, msg, preprocess, draw_context, diag, palette,
//! config, input, platform, lua, assets, vfs, persistence, api, and the
//! rendering-support state (pixels, effect, shader, recolor).
//!
//! Dependency rule: `core` never depends on `session`, `features`, or `cli`.
//! Path rule: always reference this module as `crate::core::`.

pub mod api;
pub mod assets;
pub mod config;
pub mod diag;
pub mod draw_context;
pub mod effect;
pub mod error;
pub mod input;
pub mod lua;
pub mod msg;
pub mod palette;
pub mod persistence;
pub mod pixels;
pub mod platform;
pub mod preprocess;
pub mod recolor;
pub mod shader;
pub mod slab_modules;
pub use slab_modules::SLAB_MODULES;
pub mod splash;
pub mod sprite_shaders;
pub mod targets;
pub mod version;
pub mod vfs;
