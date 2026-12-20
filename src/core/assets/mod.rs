//! core/assets/mod.rs (v3.2)
//!
//! Asset-loading hub. Every loader reads through `VirtualFs`, so disk projects
//! and fused bundles are indistinguishable downstream.
//!
//! Layout: script, sprite, and audio concerns live in the child modules.
//! `SfxLibrary` and `MusicLibrary` are defined here for their private fields
//! (the tests read `volume`); their impls live in `audio/`. Same ruling as
//! `core/input`'s `InputState` and `core/vfs`'s `FsBacked`.

pub mod font;

pub(crate) mod audio;
mod script;
mod sprite;
mod threading;

pub use audio::{Buses, VoicePool};
pub use script::{clear_user_modules, compile_scripts, install_require, load_script};
pub use sprite::{SpriteAsset, SpriteLibrary, SpriteSheet};

use sola_raylib::prelude::Music;
use std::collections::HashMap;
use std::time::SystemTime;

pub struct SfxLibrary<'a> {
    pools: HashMap<String, VoicePool<'a>>,
    manifest: HashMap<String, SystemTime>,
    /// Library output level, re-applied across hot reloads so the player's
    /// pause-menu choice survives an SFX file edit.
    volume: f32,
    /// Bus level (P2.2), multiplied at play time. The session pushes it via
    /// `apply_bus`; voices are never touched for it (sfx sounds are short).
    bus: f32,
}

pub struct MusicLibrary<'a> {
    tracks: HashMap<String, Music<'a>>,
    manifest: HashMap<String, SystemTime>,
    current: Option<String>,
    /// User-controlled level (pause-menu setting).
    volume: f32,
    /// Game-controlled modulators layered on top of `volume`. Effective
    /// raylib volume = user * game * bus; pitch and pan come straight from
    /// the game side. Reset to identity by plain `play` / `loop_`.
    game_volume: f32,
    game_pitch: f32,
    game_pan: f32,
    /// Bus level (P2.2). The session pushes it via `apply_bus`, which
    /// re-applies to the live track (streams need the real-time ramp).
    bus: f32,
}

#[cfg(test)]
mod tests;
