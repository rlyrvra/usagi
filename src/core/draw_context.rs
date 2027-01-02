//! core/draw_context.rs (v3.1)
//!
//! Per-frame draw-handle handoff between `run_draw` and the persistent `gfx.*`
//! Lua closures. The closures register once at session init and cannot capture
//! the stack-borrowed `RaylibTextureMode`, so `DrawScope::set` stashes its
//! pointer in a thread-local and `with_draw` retrieves it.
//!
//! The scope also owns two pieces of frame-scoped render state, applied on
//! entry and cleared on drop so nothing leaks past the Lua draw into the
//! engine's own overlay draws:
//! - `gfx.clip_begin` scissor state (stack depth 1).
//! - the camera (P2.1): the world-to-screen offset enters the RT as an rlgl
//!   modelview translation. rlgl bakes the modelview per-vertex at batch
//!   submission (`rlVertex2f` transforms by the live state), so every 2D emit
//!   site - sprites, shapes, text, the `vb` fast path (which fetches the live
//!   modelview for its own MVP) and the gpu custom draws - picks the offset up
//!   from one choke point with no per-site math. The overlay draws after the
//!   drop (flash, transition, fps) must NOT translate, hence the reset.
//!
//! Invariants:
//! - Never nest a `DrawScope`. The guard's `Drop` clears the cell, including on
//!   panic, so no stale pointer outlives the draw callback.
//! - Outside `_draw` the cell is empty: `with_draw` returns a Lua-catchable
//!   error, never a panic.
//! - raylib is single-threaded; the pointer is dereferenced only inside
//!   `with_draw`, synchronously during the current `_draw` call.

use sola_raylib::prelude::*;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;

thread_local! {
    static FRAME_DRAW: Cell<Option<*mut c_void>> = const { Cell::new(None) };
    /// `gfx.clip_begin` state: stack depth 1, cleared by `gfx.clip_end`,
    /// the frame-end auto-close in `run_draw`, and the DrawScope drop.
    static CLIP_ACTIVE: Cell<bool> = const { Cell::new(false) };
    /// The main RT bounds for the clamp, seeded at API registration.
    static CLIP_BOUNDS: Cell<(f32, f32)> = const { Cell::new((320.0, 180.0)) };
    /// Camera stack (P2.1). Lives here rather than on the session so the
    /// Lua closures reach it through the same thread-local path as the draw
    /// handle; `camera_reset` clears it on F5. Offsets are integers by
    /// contract: runtime/camera.lua floors before pushing, so the modelview
    /// translation can never smear the pixel grid.
    static CAM_STACK: RefCell<CameraStack> = RefCell::new(CameraStack::default());
    /// Render-target switch stack (P3.1): the RT to return TO, per open
    /// target. Bottom entry is the main RT, seeded at DrawScope::set and
    /// cleared on drop. `gfx.target_begin` switches the framebuffer with a
    /// flush round-trip (EndTextureMode -> BeginTextureMode - raylib's
    /// EndTextureMode always restores the DEFAULT framebuffer, so the stack
    /// re-binds the parent explicitly instead of relying on nesting).
    static TARGET_STACK: RefCell<Vec<ffi::RenderTexture2D>> =
        const { RefCell::new(Vec::new()) };
    /// Per-sprite shader state (P3.3): the ACTIVE shader's `(id, locs)` while
    /// a `gfx.sprite_shader_set` scope is live, `None` otherwise. The vb fast
    /// path reads it per flush (its own draw binds this instead of the default
    /// shader); immediate rlgl draws pick it up through the tracked program.
    /// `bind`/`unbind` apply immediately when a draw scope is live; the
    /// DrawScope entry re-binds and the drop resets to the default so the
    /// engine's overlay draws stay clean. The STATE persists across frames
    /// (like the camera); F5 clears it.
    static SPRITE_SHADER: Cell<Option<SpriteShaderBinding>> = const { Cell::new(None) };
}

/// World-to-screen offset in game pixels (P2.1) plus the view scale (the
/// 3.0 zoom feature). Integer offset type is the pixel-grid contract, not
/// an optimization; zoom is a plain float (zoom != 1 trades the pixel grid
/// for view coverage - tools and HD2D want it, pixel-perfect games stay
/// at 1.0).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub x: i32,
    pub y: i32,
    /// Default 1.0, NOT 0: Camera::default() must stay the identity view.
    /// (The derive would give 0.0; the explicit impl below fixes it.)
    pub zoom: f32,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            x: 0,
            y: 0,
            zoom: 1.0,
        }
    }
}

impl Camera {
    /// The identity view: no offset, no zoom.
    fn is_identity(&self) -> bool {
        self.x == 0 && self.y == 0 && self.zoom == 1.0
    }
}

/// The camera push/pop stack plus the live offset. `current` starts at the
/// identity (no camera), which is the historical bit-for-bit draw path.
#[derive(Debug, Default)]
pub struct CameraStack {
    stack: Vec<Camera>,
    current: Camera,
}

/// The per-sprite shader's raw GL binding: the program id plus its uniform
/// locations pointer (copied out of the registry's `Shader`, which outlives
/// the binding - the pool never unloads). Copy type, Cell-friendly.
#[derive(Clone, Copy)]
pub(crate) struct SpriteShaderBinding {
    pub(crate) id: u32,
    pub(crate) locs: *mut i32,
}

impl CameraStack {
    /// Enter a nested view starting from the current offset; `camera.set`
    /// then moves only the nested view.
    fn push(&mut self) {
        self.stack.push(self.current);
    }

    /// Exit the nested view. Underflow is a catchable error text, not a panic.
    fn pop(&mut self) -> Result<(), &'static str> {
        self.stack
            .pop()
            .map(|previous| self.current = previous)
            .ok_or("camera.pop: nothing to pop (push/pop are unbalanced)")
    }

    fn set(&mut self, x: i32, y: i32) {
        self.current = Camera {
            x,
            y,
            zoom: self.current.zoom,
        };
    }

    fn set_zoom(&mut self, zoom: f32) {
        self.current.zoom = zoom;
    }

    fn offset(&self) -> Camera {
        self.current
    }

    fn reset(&mut self) {
        self.stack.clear();
        self.current = Camera::default();
    }
}

/// RAII guard: keeps `FRAME_DRAW` set for the duration of the draw. Created in
/// `run_draw` immediately after `begin_texture_mode`, dropped before the
/// overlay draws touch the handle directly.
pub struct DrawScope {
    ptr: *mut c_void,
}

impl DrawScope {
    /// `main_rt` is a copy of the RT this scope draws into, seeded as the
    /// bottom of the target-switch stack (P3.1).
    pub fn set(
        ptr: *mut RaylibTextureMode<'static, RaylibHandle>,
        main_rt: ffi::RenderTexture2D,
    ) -> Self {
        let raw = ptr as *mut c_void;
        FRAME_DRAW.with(|c| {
            debug_assert!(
                c.get().is_none(),
                "nested DrawScope::set — run_draw was re-entered",
            );
            c.set(Some(raw));
        });
        // The camera rides the modelview for this texture mode (see the
        // module header). Identity offset = identity matrix, the historical
        // path bit-for-bit.
        cam_apply();
        // Re-bind the per-sprite shader scope for the new frame (the drop
        // reset it to the default so overlays stay clean).
        sprite_shader_rebind_if_active();
        TARGET_STACK.with(|s| {
            let mut s = s.borrow_mut();
            s.clear();
            s.push(main_rt);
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
        // v2.0 vb: the frame's accumulated sprite quads land first, with the
        // scissor AND camera still live (both flushes below may end them).
        crate::core::api::gfx::vb::flush_pending();
        // Frame-end auto-close: an unclosed clip must never leak past the
        // texture mode (the blit draws in the default framebuffer, where a
        // leaked scissor would clip the whole game view).
        clip_force_end();
        // Same leak rule for the camera: the overlay draws that follow the
        // drop (flash, transition, fps) speak RT pixels, not world pixels.
        // BUT the clear must not outrun the frame's own batch: rlglDraw
        // uploads State.modelview as a shader uniform at FLUSH time (the
        // matMVP glUniformMatrix4fv in rlgl.h), and this drop runs before
        // the guard's EndTextureMode flush - clearing first bakes the
        // identity and every camera draw of the frame renders unshifted
        // (the 3.0 zoom debug round: cam_apply set m12=40, the blit-time
        // readback said 0). Flush the pending vertices here, while the
        // camera matrix is still live; the EndTextureMode flush then sees
        // an empty batch. A live clip already flushed everything through
        // clip_force_end (EndScissorMode flushes), so that path just pays
        // an empty-flush no-op.
        let live = CAM_STACK.with(|s| s.borrow().offset());
        if !live.is_identity() {
            unsafe {
                rlDrawRenderBatchActive();
            }
        }
        cam_clear_matrix();
        // And for the target stack: an unclosed target must not leak past
        // the frame (the guard's EndTextureMode below already restores the
        // default framebuffer - dropping the stack just resets the state).
        TARGET_STACK.with(|s| s.borrow_mut().clear());
        // The sprite shader binding resets to the default for the same
        // reason (flash/transition/fps draw in RT pixels under the default
        // program), but the STATE stays - the next scope entry re-binds it,
        // exactly like the camera.
        sprite_shader_reset_binding();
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

/// Whether the engine is inside `_draw` right now. The palette-switch API
/// (`gfx.palette_use`) refuses mid-draw: the re-bake rewrites the asset
/// textures the current frame is still reading, which would tear the frame.
pub fn is_drawing() -> bool {
    FRAME_DRAW.with(|c| c.get()).is_some()
}

/// Runs `f` with the current frame's draw handle. A Lua error (pcall-catchable)
/// when called outside `_draw`.
pub fn with_draw<R>(
    f: impl FnOnce(&mut RaylibTextureMode<'static, RaylibHandle>) -> R,
) -> Result<R, mlua::Error> {
    // Painter-order barrier (v2.0 vb): the accumulated sprite quads must
    // land BEFORE this call's own drawing. The batch-buf append paths use
    // `with_draw_deferred` instead, so their quads keep accumulating.
    crate::core::api::gfx::vb::flush_pending();
    let raw = FRAME_DRAW
        .with(|c| c.get())
        .ok_or_else(|| mlua::Error::external("gfx.* called outside _draw"))?;
    // SAFETY: `raw` came from a live `&mut RaylibTextureMode` in the caller's
    // frame; it is reachable only while `DrawScope` is alive, and `f` returns
    // before the guard drops.
    let draw = unsafe { &mut *(raw as *mut RaylibTextureMode<'static, RaylibHandle>) };
    // P2.9: every Lua draw primitive crosses this choke point exactly once.
    crate::core::diag::count_draw_call();
    Ok(f(draw))
}

/// The append twin of `with_draw`: no painter-order barrier, because the
/// closure's quads JOIN the accumulation window instead of consuming it
/// (the vb batch-buf emit sites only). Every other draw must use `with_draw`.
pub fn with_draw_deferred<R>(
    f: impl FnOnce(&mut RaylibTextureMode<'static, RaylibHandle>) -> R,
) -> Result<R, mlua::Error> {
    let raw = FRAME_DRAW
        .with(|c| c.get())
        .ok_or_else(|| mlua::Error::external("gfx.* called outside _draw"))?;
    // SAFETY: same contract as with_draw.
    let draw = unsafe { &mut *(raw as *mut RaylibTextureMode<'static, RaylibHandle>) };
    crate::core::diag::count_draw_call();
    Ok(f(draw))
}

// ---------------------------------------------------------------------------
// Camera (P2.1)
//
// The Lua side (runtime/camera.lua) owns the follow/deadzone/bounds math and
// pushes the resolved integer offset here; the engine applies it as one rlgl
// modelview translation per texture mode. rlgl bakes the modelview per-vertex
// at batch submission, so the offset reaches every emit site (sprites, shapes,
// text, the vb fast path's live-MVP fetch, the gpu custom draws) with no
// per-site rounding - and an integer offset keeps the pixel grid intact.
// ---------------------------------------------------------------------------

unsafe extern "C" {
    fn rlSetMatrixModelview(view: ffi::Matrix);
}

/// Identity matrix (column-major, rlgl layout) - mirrors `MatrixIdentity()`
/// without pulling the FFI symbol into the tests.
fn matrix_identity() -> ffi::Matrix {
    ffi::Matrix {
        m0: 1.0,
        m1: 0.0,
        m2: 0.0,
        m3: 0.0,
        m4: 0.0,
        m5: 1.0,
        m6: 0.0,
        m7: 0.0,
        m8: 0.0,
        m9: 0.0,
        m10: 1.0,
        m11: 0.0,
        m12: 0.0,
        m13: 0.0,
        m14: 0.0,
        m15: 1.0,
    }
}

/// Pure translation matrix for `(x, y)` in RT pixel space. Exposed for the
/// unit tests that lock the layout against rlgl's column-major convention.
pub fn matrix_translation(x: f32, y: f32) -> ffi::Matrix {
    ffi::Matrix {
        m12: x,
        m13: y,
        ..matrix_identity()
    }
}

/// Uniform 2D scale (the camera zoom). m15 = 1.0 keeps the w divide.
pub fn matrix_scale(s: f32) -> ffi::Matrix {
    let mut m = matrix_identity();
    m.m0 = s;
    m.m5 = s;
    m
}

/// 4x4 multiply, row-major (the same contraction vb.rs's helper runs; kept
/// local because the vb module is private to the gfx surface).
pub fn matrix_multiply(left: &ffi::Matrix, right: &ffi::Matrix) -> ffi::Matrix {
    let (l, r) = (
        [
            left.m0, left.m1, left.m2, left.m3, left.m4, left.m5, left.m6, left.m7, left.m8,
            left.m9, left.m10, left.m11, left.m12, left.m13, left.m14, left.m15,
        ],
        [
            right.m0, right.m1, right.m2, right.m3, right.m4, right.m5, right.m6, right.m7,
            right.m8, right.m9, right.m10, right.m11, right.m12, right.m13, right.m14, right.m15,
        ],
    );
    let mut out = [0.0f32; 16];
    for row in 0..4 {
        for col in 0..4 {
            out[row * 4 + col] = (0..4).map(|k| l[row * 4 + k] * r[k * 4 + col]).sum();
        }
    }
    ffi::Matrix {
        m0: out[0],
        m1: out[1],
        m2: out[2],
        m3: out[3],
        m4: out[4],
        m5: out[5],
        m6: out[6],
        m7: out[7],
        m8: out[8],
        m9: out[9],
        m10: out[10],
        m11: out[11],
        m12: out[12],
        m13: out[13],
        m14: out[14],
        m15: out[15],
    }
}

/// Binds the current camera offset into rlgl's modelview. Called from
/// `DrawScope::set` (inside texture mode, after raylib reset it to identity).
pub fn cam_apply() {
    let cam = CAM_STACK.with(|s| s.borrow().offset());
    let m = if cam.is_identity() {
        matrix_identity()
    } else {
        // screen = (world - offset) * zoom: the camera.x mirror and the
        // runtime's world_to_screen both speak "the camera sits at world
        // offset", so the modelview must translate by -offset (content
        // moves opposite the camera - the user's device report called the
        // +offset version "controls are reversed"). The scale composes
        // FIRST in vertex order (M = S * T), so zoom=1 reproduces the
        // historical bit-for-bit translation path.
        //
        // NOTE on the multiply operand order: the local matrix_multiply
        // contracts raw slots row-major ([row*4+col] = sum over l[row*4+k]
        // * r[k*4+col]), the same convention as the vb.rs helper. Read
        // back through raylib's column-major Matrix that lands as "apply
        // the LEFT argument first, then the RIGHT" on the vertex - so
        // (translation, scale) here is S*T, and m12 lands at s*tx (the
        // zoom pivots at the camera position, not the world origin). The
        // zoom=1 path skips the multiply entirely.
        let t = matrix_translation(-(cam.x as f32), -(cam.y as f32));
        if cam.zoom == 1.0 {
            t
        } else {
            matrix_multiply(&t, &matrix_scale(cam.zoom))
        }
    };
    unsafe { rlSetMatrixModelview(m) };
}

/// Restores the identity modelview. Called from the `DrawScope` drop so the
/// engine's own overlay draws (flash, transition, fps) stay in RT pixels.
pub fn cam_clear_matrix() {
    unsafe { rlSetMatrixModelview(matrix_identity()) };
}

/// `camera.set(x, y)` entry: replaces the current offset (floored - the Lua
/// side usually passes integers already, this is the belt to the contract's
/// braces).
pub fn cam_set(x: f32, y: f32) {
    let (x, y) = (x.floor() as i32, y.floor() as i32);
    CAM_STACK.with(|s| s.borrow_mut().set(x, y));
}

/// `camera.set_zoom(z)` entry: replaces the view scale (clamped 0.05..20;
/// the caller validates, this is the belt).
pub fn cam_set_zoom(zoom: f32) {
    let zoom = zoom.clamp(0.05, 20.0);
    CAM_STACK.with(|s| s.borrow_mut().set_zoom(zoom));
}

/// The live view scale, for the `camera.zoom` mirror.
pub fn cam_zoom() -> f32 {
    CAM_STACK.with(|s| s.borrow().offset().zoom)
}

/// `camera.push()` entry: enter a nested view starting from the current offset.
pub fn cam_push() {
    CAM_STACK.with(|s| s.borrow_mut().push());
}

/// `camera.pop()` entry: exit the nested view. Underflow errors (catchable).
pub fn cam_pop() -> Result<(), mlua::Error> {
    CAM_STACK
        .with(|s| s.borrow_mut().pop())
        .map_err(mlua::Error::external)
}

/// The live offset, for read-back and the `camera.x` / `camera.y` mirrors.
pub fn cam_offset() -> Camera {
    CAM_STACK.with(|s| s.borrow().offset())
}

/// F5/reset hook: clears the stack and the offset, so a hard reset never
/// inherits the previous run's view. Mirrors `Effects::reset`.
pub fn camera_reset() {
    CAM_STACK.with(|s| s.borrow_mut().reset());
}

// ---------------------------------------------------------------------------
// Render targets (P3.1)
//
// `gfx.target_begin(name)` switches the active framebuffer with a flush
// round-trip: rlDrawRenderBatchActive + EndTextureMode (which raylib always
// sends back to the DEFAULT framebuffer) + BeginTextureMode on the target.
// `target_end` pops the stack and re-binds the parent (the main RT at the
// bottom). The camera does NOT follow into targets: BeginTextureMode resets
// the modelview to identity and targets speak their own pixels (documented);
// `target_end` re-applies the camera for the main RT.
// ---------------------------------------------------------------------------

unsafe extern "C" {
    fn rlDrawRenderBatchActive();
}

/// The texture-mode handle cast to the raw pointer type it came from, so the
/// switch can flush + rebind around it.
fn flush_and_leave_texture_mode() {
    unsafe {
        // v2.0 vb: pending sprite quads belong to the target we are leaving
        // (the raylib drain first, then our upload+draw), then the switch.
        crate::core::api::gfx::vb::flush_pending();
        rlDrawRenderBatchActive();
        ffi::EndTextureMode();
    }
}

fn enter_texture_mode(rt: ffi::RenderTexture2D) {
    unsafe {
        ffi::BeginTextureMode(rt);
    }
}

/// `gfx.target_begin` entry: switches the active framebuffer. The registry
/// is read through the caller-provided lookup; the stack tracks the return
/// path. Nesting an open target is a catchable error (stack depth 1 in v1
/// for parent = main RT; the error names the rule).
pub fn target_begin(rt: ffi::RenderTexture2D) -> Result<(), mlua::Error> {
    let depth = TARGET_STACK.with(|s| s.borrow().len());
    if depth > 1 {
        return Err(mlua::Error::external(
            "gfx.target_begin: a target is already open (stack depth 1) - call gfx.target_end first",
        ));
    }
    flush_and_leave_texture_mode();
    enter_texture_mode(rt);
    TARGET_STACK.with(|s| s.borrow_mut().push(rt));
    Ok(())
}

/// `gfx.target_end` entry: pops the stack and re-binds the parent. Returns
/// true when the camera must be re-applied (the parent is the main RT).
pub fn target_end() -> Result<bool, mlua::Error> {
    // Pop the target we are closing, then RE-BIND THE NEW TOP — the parent
    // frame. Re-entering the popped RT instead left the projection, viewport
    // and rlgl framebuffer size at the CLOSED target's values, so every draw
    // after `gfx.target_end` (the blit included) rendered into the closed
    // target with its matrices — the render_target example's black screen.
    let closed = TARGET_STACK.with(|s| s.borrow_mut().pop());
    match closed {
        Some(_) => {
            flush_and_leave_texture_mode();
            let parent = TARGET_STACK.with(|s| s.borrow().last().copied());
            match parent {
                Some(p) => enter_texture_mode(p),
                // The stack bottom (the main RT) is pushed by DrawScope::set
                // and never popped by Lua, so this arm is unreachable through
                // the Lua surface; the frame guard would restore the binding
                // anyway. End the texture mode to leave a consistent state.
                None => unsafe {
                    ffi::EndTextureMode();
                },
            }
            // The bottom of the stack is the main RT: reapply its camera.
            let is_main = TARGET_STACK.with(|s| s.borrow().len() == 1);
            if is_main {
                cam_apply();
            }
            Ok(is_main)
        }
        None => Err(mlua::Error::external("gfx.target_end: no target is open")),
    }
}

/// Frame-end state reset (the DrawScope drop calls this).
pub fn targets_frame_reset() {
    TARGET_STACK.with(|s| s.borrow_mut().clear());
}

// ---------------------------------------------------------------------------
// Per-sprite shader (P3.3)
//
// `gfx.sprite_shader_set` scopes a loaded named shader to emit-time draws -
// the engine's BeginShaderMode/EndShaderMode equivalent. The registry (session
// side) owns the Shader handles; this module holds the raw `(id, locs)`
// binding in a thread-local so the vb fast path and the immediate draws share
// one fact. BeginShaderMode/EndShaderMode are literally rlSetShader calls in
// raylib (rcore.c), and rlSetShader flushes the pending batch when the program
// changes - so consecutive same-shader draws stay batched and the switch point
// is the only flush. The binding behaves like the camera: applied at DrawScope
// entry, reset at drop (overlays draw under the default), state persists across
// frames, F5 clears.
// ---------------------------------------------------------------------------

unsafe extern "C" {
    fn rlSetShader(id: u32, locs: *mut i32);
    fn rlGetShaderIdDefault() -> u32;
    fn rlGetShaderLocsDefault() -> *mut i32;
}

fn sprite_shader_apply(b: SpriteShaderBinding) {
    unsafe { rlSetShader(b.id, b.locs) };
}

fn sprite_shader_apply_default() {
    unsafe { rlSetShader(rlGetShaderIdDefault(), rlGetShaderLocsDefault()) };
}

/// `gfx.sprite_shader_set(name)` entry: stores the binding and applies it now
/// when a draw scope is live (outside `_draw` it takes effect at the next
/// scope entry). Batch flushes on the program change - that is the scope's
/// only batching cost.
pub fn sprite_shader_bind(id: u32, locs: *mut i32) {
    // The pending quads baked under the previous program flush before the
    // program change (the same flush raylib's batch does on a program swap).
    crate::core::api::gfx::vb::flush_pending();
    let b = SpriteShaderBinding { id, locs };
    SPRITE_SHADER.with(|c| c.set(Some(b)));
    if FRAME_DRAW.with(|c| c.get()).is_some() {
        sprite_shader_apply(b);
    }
}

/// `gfx.sprite_shader_set(nil)` / F5 reset entry: clears the binding and
/// restores the default program when a draw scope is live. Always safe to
/// call (nil-safe cleanup semantics).
pub fn sprite_shader_unbind() {
    crate::core::api::gfx::vb::flush_pending();
    SPRITE_SHADER.with(|c| c.set(None));
    if FRAME_DRAW.with(|c| c.get()).is_some() {
        sprite_shader_apply_default();
    }
}

/// DrawScope entry hook: re-binds the active scope for the new frame.
fn sprite_shader_rebind_if_active() {
    SPRITE_SHADER.with(|c| {
        if let Some(b) = c.get() {
            sprite_shader_apply(b);
        }
    });
}

/// DrawScope drop hook: back to the default program so the engine's overlay
/// draws (flash, transition, fps) stay clean. The stored state survives.
fn sprite_shader_reset_binding() {
    SPRITE_SHADER.with(|c| {
        if c.get().is_some() {
            sprite_shader_apply_default();
        }
    });
}

/// The live binding for the vb fast path's flush (and any other site that
/// draws through its own program): `Some` while the scope is active.
pub(crate) fn sprite_shader_current() -> Option<SpriteShaderBinding> {
    SPRITE_SHADER.with(|c| c.get())
}
