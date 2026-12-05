//! core/lua/vm.rs (v1.1)
//!
//! Lua VM factory shared by boot and the F5 hard reset, so both start from an
//! identically configured VM.
//!
//! Unsafe mode opens the full stdlib including `debug` (user logging,
//! traceback, third-party debuggers). Game scripts are trusted.
//!
//! GC: incremental, with Lua 5.5's defaults pinned explicitly. A `0` for any
//! param collapses the heap-growth threshold / step work / step size and
//! cripples the collector — the session tests guard against that.

use mlua::prelude::*;

pub(crate) const GC_PAUSE: std::os::raw::c_int = 250;
pub(crate) const GC_STEPMUL: std::os::raw::c_int = 200;
pub(crate) const GC_STEPSIZE: std::os::raw::c_int = 11200;

pub(crate) fn new_lua() -> Lua {
    let lua = unsafe { Lua::unsafe_new() };
    #[cfg(not(feature = "luajit"))]
    lua.gc_inc(GC_PAUSE, GC_STEPMUL, GC_STEPSIZE);
    // Android-only boot breadcrumb: the LuaJIT backend is a native (C + hand
    // written asm) engine, so a fault in VM creation never reaches the Rust
    // panic hook — it lands in `error.txt` via the signal logger instead.
    // This line brackets that window in logcat: a crash before "VM ready"
    // is inside LuaJIT/raylib init, after it is game boot.
    #[cfg(target_os = "android")]
    crate::msg::info!("boot: lua VM ready ({})", backend_name());
    lua
}

/// Compiled Lua backend: `"lua55"` or `"luajit"`. The mlua features are
/// mutually exclusive, so this is a compile-time fact. `run`/`dev --luajit`
/// validate against it; export uses it to pick a matching runtime template.
pub fn backend_name() -> &'static str {
    if cfg!(feature = "luajit") {
        "luajit"
    } else {
        "lua55"
    }
}
