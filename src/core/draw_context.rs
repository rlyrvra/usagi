//! core/draw_context.rs (v2.1)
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
    /// `gfx.clip_begin` state: stack depth 1, cleared by `gfx.clip_end`,
    /// the frame-end auto-close in `run_draw`, and the DrawScope drop.
    static CLIP_ACTIVE: Cell<bool> = const { Cell::new(false) };
    /// The main RT bounds for the clamp, seeded at API registration.
    static CLIP_BOUNDS: Cell<(f32, f32)> = const { Cell::new((320.0, 180.0)) };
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
        // Frame-end auto-close: an unclosed clip must never leak past the
        // texture mode (the blit draws in the default framebuffer, where a
        // leaked scissor would clip the whole game view).
        clip_force_end();
    }
}

/// Seeds the RT bounds the clamp uses. Called at API registration (the
/// resolution is boot-fixed per session).
pub fn clip_set_bounds(w: f32, h: f32) {
    CLIP_BOUNDS.with(|c| c.set((w, h)));
}

/// True when `gfx.clip_begin` is active this frame (debug/testing aid).
pub fn clip_is_active() -> bool {
    CLIP_ACTIVE.with(|c| c.get())
}

/// The entry-side of `gfx.clip_begin`: state checked BEFORE any GL call, so
/// a nesting attempt never touches raylib. The rect clamps to the current
/// render target's bounds. Errors are Lua-catchable.
pub fn clip_begin(x: f32, y: f32, w: f32, h: f32) -> Result<(), mlua::Error> {
    if CLIP_ACTIVE.with(|c| c.get()) {
        return Err(mlua::Error::external(
            "gfx.clip_begin: a clip is already active (stack depth is 1) — call gfx.clip_end first",
        ));
    }
    if w <= 0.0 || h <= 0.0 {
        return Err(mlua::Error::external(format!(
            "gfx.clip_begin: width and height must be > 0, got {w}x{h}"
        )));
    }
    with_draw(|_d| {
        // Clamp to the RT bounds (the main game RT; ctx.res captured at
        // registration — the resolution cannot change mid-run): a rect past
        // the edge clips to the edge instead of mis-scissoring the pass.
        let (bounds_w, bounds_h) = CLIP_BOUNDS.with(|c| c.get());
        let x0 = x.max(0.0).floor();
        let y0 = y.max(0.0).floor();
        let x1 = (x + w).min(bounds_w).floor();
        let y1 = (y + h).min(bounds_h).floor();
        let cw = x1 - x0;
        let ch = y1 - y0;
        if cw <= 0.0 || ch <= 0.0 {
            // Entirely outside the RT: an empty scissor draws nothing, which
            // is the honest result.
            unsafe {
                sola_raylib::ffi::BeginScissorMode(bounds_w as i32, bounds_h as i32, 0, 0);
            }
        } else {
            unsafe {
                sola_raylib::ffi::BeginScissorMode(x0 as i32, y0 as i32, cw as i32, ch as i32);
            }
        }
    })?;
    CLIP_ACTIVE.with(|c| c.set(true));
    Ok(())
}

/// The entry-side of `gfx.clip_end`: no-op when nothing is active (nil-safe
/// cleanup semantics), ends the scissor otherwise.
pub fn clip_end() -> Result<(), mlua::Error> {
    if !CLIP_ACTIVE.with(|c| c.get()) {
        return Ok(());
    }
    with_draw(|_d| unsafe {
        sola_raylib::ffi::EndScissorMode();
    })?;
    CLIP_ACTIVE.with(|c| c.set(false));
    Ok(())
}

/// Frame-end auto-close: ends the scissor without a draw handle (the GL
/// state is global; raylib is single-threaded). Called from the DrawScope
/// drop, inside texture mode.
pub fn clip_force_end() {
    if CLIP_ACTIVE.with(|c| c.get()) {
        unsafe {
            sola_raylib::ffi::EndScissorMode();
        }
        CLIP_ACTIVE.with(|c| c.set(false));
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
