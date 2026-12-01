//! core/draw_context.rs (v2.0)
//!
//! Per-frame draw-handle handoff between `run_draw` and the persistent `gfx.*`
//! Lua closures. The closures register once at session init and cannot capture
//! the stack-borrowed `RaylibTextureMode`, so `DrawScope::set` stashes its
//! pointer in a thread-local and `with_draw` retrieves it.
//!
//! Invariants:
//! - Never nest a `DrawScope`. The guard's `Drop` clears the cell, including on
//!   panic, so no stale pointer outlives the draw callback.
//! - Outside `_draw` the cell is empty: `with_draw` returns a Lua-catchable
//!   error, never a panic.
//! - raylib is single-threaded; the pointer is dereferenced only inside
//!   `with_draw`, synchronously during the current `_draw` call.

use sola_raylib::prelude::*;
use std::cell::Cell;
use std::ffi::c_void;

thread_local! {
    static FRAME_DRAW: Cell<Option<*mut c_void>> = const { Cell::new(None) };
}

/// RAII guard: keeps `FRAME_DRAW` set for the duration of the draw. Created in
/// `run_draw` immediately after `begin_texture_mode`, dropped before the
/// overlay draws touch the handle directly.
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

/// Runs `f` with the current frame's draw handle. A Lua error (pcall-catchable)
/// when called outside `_draw`.
pub fn with_draw<R>(
    f: impl FnOnce(&mut RaylibTextureMode<'static, RaylibHandle>) -> R,
) -> Result<R, mlua::Error> {
    let raw = FRAME_DRAW
        .with(|c| c.get())
        .ok_or_else(|| mlua::Error::external("gfx.* called outside _draw"))?;
    // SAFETY: `raw` came from a live `&mut RaylibTextureMode` in the caller's
    // frame; it is reachable only while `DrawScope` is alive, and `f` returns
    // before the guard drops.
    let draw = unsafe { &mut *(raw as *mut RaylibTextureMode<'static, RaylibHandle>) };
    Ok(f(draw))
}
