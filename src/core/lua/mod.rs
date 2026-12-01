//! core/lua/mod.rs (v1.1)
//!
//! Lua VM factory and the FFI-boundary guards. `wrap`/`fallible` keep bad
//! arguments raising inside Lua/C frames (Windows MSVC aborts on a longjmp
//! through Rust frames); `record_err` dedupes the per-frame error log.

mod error;
mod vm;
mod wrap;

pub use error::record_err;
pub use vm::backend_name;
pub use wrap::{install_wrap_helper, wrap};

pub(crate) use vm::{GC_PAUSE, GC_STEPMUL, GC_STEPSIZE, new_lua};
pub(crate) use wrap::fallible;
