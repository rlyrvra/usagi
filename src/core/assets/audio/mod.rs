//! core/assets/audio/mod.rs (v1.1)
//!
//! SFX voice pools and music streams. The library structs live in the parent
//! (`assets/mod.rs`) so their private `volume` fields stay reachable to tests;
//! this module tree owns the behavior. `buses` is the P2.2 bus levels the
//! session applies into both libraries.

pub mod buses;

mod music;
mod sfx;

pub use buses::Buses;
pub use sfx::VoicePool;
