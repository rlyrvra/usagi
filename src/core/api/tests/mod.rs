//! core/api/tests/mod.rs (v1.3)
//!
//! Tests grouped by the concern each one locks: the FFI-boundary
//! guards, error recording, static setup (globals / constants /
//! platform), the full-API smoke script, the six batch-draw smoke
//! tests, and the pure-Lua `util` / `usagi.dump` surfaces.
//!
//! Every submodule imports explicitly — no glob chains. Data-reader and
//! shader-uniform coverage lives in the sibling domain test modules
//! (`api/data/tests.rs`, `api/shader/tests.rs`).

mod anim;
mod audio;
mod batch;
mod camera;
mod clip;
mod console;
mod draw;
mod editor_lib;
mod errors;
mod evolved;
mod guards;
mod i18n;
mod ig_shim;
mod nav;
mod particles;
mod physics;
mod preload;
mod rng;
mod rumble;
mod setup;
mod smoke;
mod spatial;
mod tile;
mod timer;
mod tween;
mod util;
