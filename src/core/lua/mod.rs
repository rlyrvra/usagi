//! core/lua/mod.rs (v1.2)
//!
//! Lua VM factory, the FFI-boundary guards, and the heap overshoot guard.
//! `wrap`/`fallible` keep bad arguments raising inside Lua/C frames
//! (Windows MSVC aborts on a longjmp through Rust frames); `record_err`
//! dedupes the per-frame error log; `HeapGuard` clamps runaway heap float
//! from the session frame loop.

mod error;
mod vm;
mod wrap;

pub use error::record_err;
pub use vm::backend_name;
pub use wrap::{install_wrap_helper, wrap};

pub(crate) use vm::{GC_PAUSE, GC_STEPMUL, GC_STEPSIZE, HeapGuard, new_lua};
pub(crate) use wrap::fallible;
