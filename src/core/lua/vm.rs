//! core/lua/vm.rs (v1.2)
//!
//! Lua VM factory shared by boot and the F5 hard reset, so both start from an
//! identically configured VM.
//!
//! Unsafe mode opens the full stdlib including `debug` (user logging,
//! traceback, third-party debuggers). Game scripts are trusted.
//!
//! GC: incremental on every flavor, with the engine's own pacing constants
//! (see `GC_PAUSE` / `GC_STEPMUL` below). A `0` for any param collapses the
//! heap-growth threshold / step work / step size and cripples the collector —
//! the session tests guard against that.

use mlua::prelude::*;

// -- GC pacing constants -----------------------------------------------------
//
// Measured, not guessed: a frame-counted heap benchmark (220 particle tables
// per frame with ~150-frame lifetimes, HUD strings, rolling snapshot buffers)
// sampled `collectgarbage("count")` + RSS over 2400 frames showed Lua's stock
// defaults let the heap float far above the live set before a cycle runs:
//
//   pause=250 (5.5 default):  heap cycles ~10.5 MB <-> ~21.5 MB and drifts
//                             +10.6 MB over 2400 frames on the
//                             promotion-heavy workload
//   pause=120, stepmul=400:   heap flat at ~7.3 MB, drift +0.06 MB,
//                             CPU/frame within measurement noise of 250/200
//
// The same benchmark run under LOVE 2D 11.5 (LuaJIT, pause=200/stepmul=200
// stock) still drifts +11.3 MB on the same workload, so the tuned values put
// both Usagi flavors ahead of LOVE on heap growth. Games that want different
// pacing can retune at runtime with `collectgarbage("param", "pause", n)` /
// `collectgarbage("setpause", n)` (LuaJIT) — the constants are only the boot
// defaults. `GC_STEPSIZE` keeps Lua 5.5's stock 11200; LuaJIT has no
// equivalent knob.
//
// LuaJIT's pause semantics differ from 5.5's (threshold = estimate * pause%),
// so the flavors carry their own measured pair: lua55 120/400, luajit 110/500.
// Both measured flat (drift <= 0.5 MB, float <= 1.7 MB) with CPU parity vs
// the stock pacing.
#[cfg(not(feature = "luajit"))]
pub(crate) const GC_PAUSE: std::os::raw::c_int = 120;
#[cfg(not(feature = "luajit"))]
pub(crate) const GC_STEPMUL: std::os::raw::c_int = 400;
#[cfg(feature = "luajit")]
pub(crate) const GC_PAUSE: std::os::raw::c_int = 110;
#[cfg(feature = "luajit")]
pub(crate) const GC_STEPMUL: std::os::raw::c_int = 500;
pub(crate) const GC_STEPSIZE: std::os::raw::c_int = 11200;

pub(crate) fn new_lua() -> Lua {
    let lua = unsafe { Lua::unsafe_new() };
    #[cfg(not(feature = "luajit"))]
    lua.gc_inc(GC_PAUSE, GC_STEPMUL, GC_STEPSIZE);
    // LuaJIT exposes pause/stepmul (no step size); same tuned pair as the
    // benchmark above, applied at boot so both flavors start identically.
    #[cfg(feature = "luajit")]
    {
        lua.gc_set_pause(GC_PAUSE);
        lua.gc_set_step_multiplier(GC_STEPMUL);
    }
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
