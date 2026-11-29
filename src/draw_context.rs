//! draw_context.rs (v1.0)
//! Single-threaded draw-context handoff between `run_draw` and the
//! persistent `gfx.*` Lua closures.
//!
//! The `gfx` draw closures are registered once at session init (via
//! `install_game_apis`). They need the per-frame `RaylibTextureMode`
//! created inside `run_draw`, which is a stack borrow — it can't be
//! captured by a `'static` closure.
//!
//! `DrawScope::set` stashes the pointer in a thread-local before the
//! draw callback runs; `with_draw` retrieves it. The guard's `Drop`
//! clears the cell, so a Rust panic inside the closure unwinds through
//! the guard and the pointer is cleared. mlua's `Lua::scope` already
//! catches Rust closures returning `Err(LuaError)` — panics would be
//! UB regardless of this module, and are outside its contract.
//!
//! SAFETY: raylib is single-threaded and no Lua closure can execute
//! outside `draw_fn.call` while the pointer is set. The pointer is
//! only dereferenced inside `with_draw`, which runs synchronously
//! during that call.

use sola_raylib::prelude::*;
use std::cell::Cell;
use std::ffi::c_void;

thread_local! {
    static FRAME_DRAW: Cell<Option<*mut c_void>> = const { Cell::new(None) };
}

/// RAII guard that keeps `FRAME_DRAW` set for the duration of the draw.
/// One is created in `run_draw` per frame, immediately after
/// `begin_texture_mode`, and dropped before `end_rt_blend`.
pub struct DrawScope {
    ptr: *mut c_void,
}

impl DrawScope {
    pub fn set(ptr: *mut RaylibTextureMode<'static, RaylibHandle>) -> Self {
        let raw = ptr as *mut c_void;
        FRAME_DRAW.with(|c| {
            debug_assert!(
                c.get().is_none(),
                "nested DrawScope::set — run_draw was re-entered",
            );
            c.set(Some(raw));
        });
        Self { ptr: raw }
    }
}

impl Drop for DrawScope {
    fn drop(&mut self) {
        FRAME_DRAW.with(|c| {
            debug_assert_eq!(c.get(), Some(self.ptr), "DrawScope cleared out of order");
            c.set(None);
        });
    }
}

/// Retrieve the current draw context and run `f` with `&mut` to it.
/// Returns a Lua error (not a panic) when called outside `_draw`, so
/// `pcall` catches it — matching the pre-refactor behavior where
/// `gfx.spr` was `nil` outside `_draw`.
pub fn with_draw<R>(
    f: impl FnOnce(&mut RaylibTextureMode<'static, RaylibHandle>) -> R,
) -> Result<R, mlua::Error> {
    let raw = FRAME_DRAW
        .with(|c| c.get())
        .ok_or_else(|| mlua::Error::external("gfx.* called outside _draw"))?;
    // SAFETY: `raw` was created from a live `&mut RaylibTextureMode`
    // in the caller's frame; it's only reachable while `DrawScope` is
    // alive, and `f` returns before the guard drops.
    let draw = unsafe { &mut *(raw as *mut RaylibTextureMode<'static, RaylibHandle>) };
    Ok(f(draw))
}