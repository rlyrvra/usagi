//! core/api/tests/mod.rs (v1.0)
//!
//! 20 tests grouped by the concern each one locks: the FFI-boundary guards,
//! error recording, static setup (globals / constants / platform), the full-API
//! smoke script, and the pure-Lua `util` / `usagi.dump` surfaces.
//!
//! Every submodule imports explicitly — no glob chains. Data-reader and
//! shader-uniform coverage lives in the sibling domain test modules
//! (`api/data/tests.rs`, `api/shader/tests.rs`).

mod errors;
mod guards;
mod setup;
mod smoke;
mod util;
