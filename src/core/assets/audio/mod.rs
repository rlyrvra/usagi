//! core/assets/audio/mod.rs (v1.0)
//!
//! SFX voice pools and music streams. The library structs live in the parent
//! (`assets/mod.rs`) so their private `volume` fields stay reachable to tests;
//! this module tree owns the behavior.

mod music;
mod sfx;

pub use sfx::VoicePool;
