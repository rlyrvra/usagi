//! core/api/gfx/gpu.rs (v2.1)
//!
//! The GPU compute surface: `gfx.gpu_caps`, the compute-shader API
//! (`gfx.compute_load` / `gfx.compute_unload` / `gfx.compute_uniform` /
//! `gfx.compute_dispatch`), the shader-storage-buffer API (`gfx.ssbo_create`
//! / `ssbo_write` / `ssbo_read` / `ssbo_copy` / `ssbo_size` / `ssbo_unload`),
//! `gfx.gpu_points_draw` — the one-draw-call point batch the compute output
//! lands in — and the v2.0 additions that round out the GPU draw story:
//!
//! - The **stock batch draw family** (`gfx.gpu_pxs_draw` / `gpu_lines_draw` /
//!   `gpu_rects_fill_draw` / `gpu_circs_fill_draw` / `gpu_tris_fill_draw` /
//!   `gpu_sspr_draw`): the geometric + homogeneous-sprite batch primitives,
//!   vertex-pulled from an SSBO in one draw call each. These are the
//!   engine-syntax twins of the CPU batch calls (`gfx.pxs`, `gfx.lines`, ...,
//!   `gfx.sspr_batch_buf`): the SSBO row is the Lua batch entry flattened to
//!   floats, colors are **palette slots** (resolved through the active
//!   palette exactly like `gfx.px` / `shape_color`), the trailing alpha is
//!   the same 0..1 multiplier, positions round the same way, and filled
//!   triangles apply the same winding fix. That is the sync contract — a
//!   particle system written against `gfx.pxs` moves to the GPU by packing
//!   the same fields into a buffer, nothing else changes.
//! - **Image binding** (`gfx.sheet_bind` / `gfx.image_bind` /
//!   `gfx.image_unbind`): attaches an engine texture to an image unit so a
//!   compute shader can read/write texels GPU-side (image load/store) — the
//!   `rlBindImageTexture` path, with the GPU barrier widened to cover image
//!   and texture-fetch ordering.
//! - **Buffer staging overloads** (v2.1): every stock batch draw also accepts
//!   a `gfx.buffer` userdata in place of the SSBO — `gfx.gpu_pxs_draw(buf,
//!   count)` — where the game filled the buffer through the `buffer_addr`
//!   FFI pointer (or `buf:put` / `buf:pack` on Lua 5.5). The engine copies
//!   the floats into an internally managed staging SSBO and draws from it,
//!   so the game owns exactly one fill buffer per prim kind for the whole
//!   session instead of one array + SSBO pair per draw slot. Same row
//!   layout, same palette-slot contract as the SSBO form.
//!
//! Platform story (why the cfg gates look like this):
//! - rlgl compiles the compute pipeline only under `GRAPHICS_API_OPENGL_43`
//!   (`rlLoadShaderProgramCompute`, `rlComputeShaderDispatch`, the SSBO
//!   functions are `#if defined(GRAPHICS_API_OPENGL_43)` in rlgl.h), and glad
//!   populates its 4.3 entry points only for a 4.3+ context. The engine's
//!   sola-raylib fork builds raylib at 4.3 for desktop Windows/Linux by
//!   default (its build.rs picks `OPENGL_VERSION=4.3` there when no explicit
//!   GL feature is set; macOS stays 3.3, Android/Web stay GLES2). The
//!   engine's build.rs emits the matching `has_compute` cfg flag for those
//!   targets; everything here gates on it. Keep build.rs and the fork
//!   default in sync — DEVELOPING.md documents both sites.
//! - Every other target — macOS (GL tops out at 4.1), Android (raylib pins
//!   GLES2 there), the `gles` linux build, web (WebGL2 has no compute) —
//!   compiles the same Lua surface against stubs: `gfx.gpu_caps().compute` is
//!   `false` and each GPU call raises a catchable Lua error naming the
//!   backend, so a game degrades instead of crashing. The API surface is
//!   identical everywhere; only `compute` availability moves. The GL bodies
//!   are cfg-split per function so the stub targets never emit a reference to
//!   a GL 4.3 symbol — the Android/web link stays clean by construction.
//! - `gfx.gpu_points_draw` reads the SSBO in a vertex shader (vertex
//!   pulling), so it needs the same GL 4.3 story as compute and is gated the
//!   same way.
//!
//! SSBO layout contract for `gpu_points_draw` (binding 0, std430): six f32
//! per particle at `index * 6` — `x`, `y` (quad center, game-space pixels)
//! then `r`, `g`, `b`, `a` (0..1). Games may lay their compute data out any
//! way they like; this is the slice the stock draw program reads.
//!
//! Invariants:
//! - Handles are userdata with GC-drop unload: dropping the last Lua
//!   reference deletes the GL object. An explicit `*_unload` zeroes the id
//!   first, so a later GC drop is a no-op (never a double delete).
//! - Every GL path runs on the main thread only (the Lua VM and the GL
//!   context share it); `dispatch`/`draw` restore the program binding and
//!   unbind their SSBOs — the resting GL state after each call matches the
//!   state raylib's own draws leave behind.
//! - Draw order is painter's order: every GPU draw flushes raylib's pending
//!   batch before its own draw, exactly like the vb.rs batch path.
//! - Barriers sit between every compute write and its later consumers:
//!   dispatches barrier before AND after the dispatch (the second one orders
//!   the dispatch's image/SSBO writes against raylib's own draws, which never
//!   barrier), `ssbo_read` barriers before the readback, and every GPU draw
//!   barriers before the draw. Games never issue barriers from Lua.
//! - At most 8 SSBOs bind per dispatch (GL 4.3 guarantees
//!   `GL_MAX_SHADER_STORAGE_BUFFER_BINDINGS >= 8`) and at most 8 image units
//!   per session (`GL_MAX_IMAGE_UNITS >= 8`).
//! - The stock batch programs bake the ACTIVE palette into a `u_pal` uniform
//!   array at first-draw build time (the palette is fixed per session —
//!   `palette.png` loads before any Lua runs). The array is capped at 224
//!   vec4s, the GL 4.3 per-stage uniform-vector minimum, with margin for
//!   `u_mvp`; a longer palette errors on first draw with the CPU fallback
//!   named.

use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use mlua::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::GfxCtx;

// ---------------------------------------------------------------------------
// GL plumbing. Declared the same way gfx/rlgl.rs and gfx/vb.rs declare their
// rlgl primitives: the statically linked raylib library exports the rlgl API
// (src/rlgl.h), so the handful of primitives we need resolve at final link.
// Unreferenced declarations emit no symbol references, so declaring them on
// every target is link-neutral; every call site is cfg-gated to has_compute.
// On the stub targets the declarations are also never CALLED, which the
// dead_code lint would otherwise flag.
#[cfg_attr(not(has_compute), allow(dead_code))]
mod gl {
    use std::ffi::c_char;
    use std::ffi::c_void;

    unsafe extern "C" {
        // Shader programs (rlgl.h "Shader management").
        pub(super) fn rlLoadShaderProgram(vsCode: *const c_char, fsCode: *const c_char) -> u32;
        pub(super) fn rlLoadShaderProgramCompute(csId: u32) -> u32;
        pub(super) fn rlLoadShader(code: *const c_char, type_: i32) -> u32;
        pub(super) fn rlUnloadShader(id: u32);
        pub(super) fn rlUnloadShaderProgram(id: u32);
        pub(super) fn rlGetLocationUniform(id: u32, uniformName: *const c_char) -> i32;
        pub(super) fn rlSetUniform(locIndex: i32, value: *const c_void, type_: i32, count: i32);
        pub(super) fn rlSetUniformMatrix(locIndex: i32, mat: sola_raylib::ffi::Matrix);
        pub(super) fn rlEnableShader(id: u32);
        pub(super) fn rlGetShaderIdDefault() -> u32;

        // Compute pipeline (rlgl.h "Compute shader management") and SSBOs
        // (rlgl.h "Shader storage buffer object management"). All
        // GRAPHICS_API_OPENGL_43-only in rlgl.h — hence the has_compute gate on
        // every call site.
        pub(super) fn rlComputeShaderDispatch(groupX: u32, groupY: u32, groupZ: u32);
        pub(super) fn rlLoadShaderBuffer(size: u32, data: *const c_void, usageHint: i32) -> u32;
        pub(super) fn rlUnloadShaderBuffer(ssboId: u32);
        pub(super) fn rlUpdateShaderBuffer(
            id: u32,
            data: *const c_void,
            dataSize: u32,
            offset: u32,
        );
        pub(super) fn rlReadShaderBuffer(id: u32, dest: *mut c_void, count: u32, offset: u32);
        pub(super) fn rlBindShaderBuffer(id: u32, index: u32);
        pub(super) fn rlCopyShaderBuffer(
            destId: u32,
            srcId: u32,
            destOffset: u32,
            srcOffset: u32,
            count: u32,
        );
        /// Image load/store binding (rlgl.h "Buffer management", compiled only
        /// under `GRAPHICS_API_OPENGL_43`). `format` is a raylib
        /// `PIXELFORMAT_*` enum value — rlGetGlTextureFormats maps it to the
        /// GL internal format; `readonly` picks `GL_READ_ONLY` vs
        /// `GL_READ_WRITE`. `id == 0` unbinds the unit.
        pub(super) fn rlBindImageTexture(id: u32, index: u32, format: i32, readonly: bool);

        // Texture-binding protocol (rlgl.h "Texture management functions",
        // also used by vb.rs's batch flush): the tracker set + unit-0 bind
        // mirror DrawTexturePro's bookkeeping, so a GPU sprite draw followed
        // by raylib draws keeps the same texture-state discipline.
        pub(super) fn rlSetTexture(id: u32);
        pub(super) fn rlActiveTextureSlot(slot: i32);
        pub(super) fn rlEnableTexture(id: u32);

        // Vertex-array path for the instanced points draw (the reference
        // pattern: one static corner attribute, one particle per instance).
        pub(super) fn rlLoadVertexArray() -> u32;
        pub(super) fn rlEnableVertexArray(vaoId: u32) -> bool;
        pub(super) fn rlDisableVertexArray();
        pub(super) fn rlLoadVertexBuffer(buffer: *const c_void, size: i32, dynamic: bool) -> u32;
        pub(super) fn rlSetVertexAttribute(
            index: u32,
            compSize: i32,
            type_: i32,
            normalized: bool,
            stride: i32,
            offset: i32,
        );
        pub(super) fn rlEnableVertexAttribute(index: u32);
        pub(super) fn rlDrawVertexArrayInstanced(offset: i32, count: i32, instances: i32);
        pub(super) fn rlDrawRenderBatchActive();
        pub(super) fn rlGetMatrixModelview() -> sola_raylib::ffi::Matrix;
        pub(super) fn rlGetMatrixProjection() -> sola_raylib::ffi::Matrix;

        // glad data symbols for the few GL 4.3 entry points rlgl does not
        // wrap. Loaded by rlgl's glad loader when the context is 4.3+; NULL
        // otherwise, which the probe treats as "no compute".
        pub(super) static glad_glDispatchCompute: Option<unsafe extern "C" fn(u32, u32, u32)>;
        pub(super) static glad_glMemoryBarrier: Option<unsafe extern "C" fn(barriers: u32)>;
        /// GL 1.0 core, so present on every context glad loads. Used to
        /// attribute uniform-setting failures to the exact call (see
        /// set_compute_uniform) instead of leaving GL_INVALID_OPERATION
        /// pending and silently drawing nothing.
        pub(super) static glad_glGetError: Option<unsafe extern "C" fn() -> u32>;
        pub(super) static glad_glGetIntegerv:
            Option<unsafe extern "C" fn(pname: i32, data: *mut i32)>;
        pub(super) static glad_glGetIntegeri_v:
            Option<unsafe extern "C" fn(pname: u32, index: u32, data: *mut i32)>;

        // glDrawArraysInstanced with an EXPLICIT primitive mode (GL 3.3 core,
        // so the same glad loader populates it on the 4.3 context
        // has_compute requires). rlgl's rlDrawVertexArrayInstanced hardcodes
        // GL_TRIANGLES, which cannot draw the Lines family: 2 vertices per
        // instance never form a triangle, so GL rasterizes nothing (the
        // v2.3.0 bug where gfx.gpu_lines_draw silently drew zero lines while
        // every 3/6-vertex family worked). raylib's own batch renderer draws
        // RL_LINES records with glDrawArrays(GL_LINES, ...) — rlgl.h
        // rlDrawRenderBatchActive — so this is the primitive DrawLine's
        // immediate-mode path produces, and the CPU/GPU rasterization match.
        pub(super) static glad_glDrawArraysInstanced:
            Option<unsafe extern "C" fn(mode: u32, first: i32, count: i32, instances: i32)>;
    }
}

// GL / rlgl constants (values from glad.h / rlgl.h). The desktop-only ones
// carry the has_compute gate so the stub targets have no unused-constant
// warnings.
/// `RL_SHADER_UNIFORM_*` (rlShaderUniformDataType enum order) — used by the
/// uniform value parser on every target.
const RL_UNIFORM_FLOAT: i32 = 0;
const RL_UNIFORM_VEC2: i32 = 1;
const RL_UNIFORM_VEC3: i32 = 2;
const RL_UNIFORM_VEC4: i32 = 3;
/// Buffer usage hints (GL buffer usage enums, the `*_COPY` family rlgl's own
/// SSBO default uses — compute shaders rewrite these buffers GPU-side). Used
/// by the usage parser on every target.
const USAGE_STREAM: i32 = 0x88E2;
const USAGE_DYNAMIC: i32 = 0x88EA;
const USAGE_STATIC: i32 = 0x88E6;

/// raylib `PIXELFORMAT_*` values (raylib.h PixelFormat enum order) — the
/// uncompressed family only. `rlBindImageTexture` maps these to GL internal
/// formats via rlGetGlTextureFormats; the compressed formats (14+) have no
/// image-unit mapping, so they are rejected at parse time. Used by the image
/// format parser on every target.
const PF_GRAYSCALE: i32 = 1;
const PF_GRAY_ALPHA: i32 = 2;
const PF_R5G6B5: i32 = 3;
const PF_R8G8B8: i32 = 4;
const PF_R5G5B5A1: i32 = 5;
const PF_R4G4B4A4: i32 = 6;
const PF_R8G8B8A8: i32 = 7;
const PF_R32: i32 = 8;
const PF_R32G32B32: i32 = 9;
const PF_R32G32B32A32: i32 = 10;
const PF_R16: i32 = 11;
const PF_R16G16B16: i32 = 12;
const PF_R16G16B16A16: i32 = 13;

/// SSBO row length (f32s per entry) for each stock batch draw. The row IS
/// the Lua batch entry flattened, in the same field order:
/// `pxs`      {x, y, c, a}                          -> 4
/// `lines`    {x1, y1, x2, y2, c, a}                -> 6
/// `rects_fill` {x, y, w, h, c, a}                  -> 6
/// `circs_fill` {x, y, r, c, a}                     -> 5
/// `tris_fill`  {x1, y1, x2, y2, x3, y3, c, a}      -> 8
/// `sspr`     (x, y) — source rect/tint/alpha are   -> 2
///            per-call args, exactly like sspr_batch_buf
const STRIDE_PXS: usize = 4;
const STRIDE_LINES: usize = 6;
const STRIDE_RECTS: usize = 6;
const STRIDE_CIRCS: usize = 5;
const STRIDE_TRIS: usize = 8;
const STRIDE_SPRS: usize = 2;

/// Cap on the baked `u_pal` uniform array (slots, not floats). GL 4.3's
/// per-stage minimum is 224 uniform vectors in the fragment stage; 224 with
/// `u_mvp` (4 more) also stays under the vertex-stage minimum of 256. A
/// palette beyond this errors on first draw instead of failing to link.
#[cfg_attr(not(has_compute), allow(dead_code))]
pub(super) const MAX_PALETTE_SLOTS: usize = 224;

#[cfg(has_compute)]
mod consts {
    /// `GL_COMPUTE_SHADER` == rlgl's `RL_COMPUTE_SHADER`.
    pub(super) const GL_COMPUTE_SHADER: i32 = 0x91B9;
    /// `RL_SHADER_UNIFORM_INT` — only the desktop uniform setter reads it.
    pub(super) const RL_UNIFORM_INT: i32 = 4;
    /// `RL_FLOAT` — the corner attribute's component type.
    pub(super) const RL_FLOAT: i32 = 0x1406;
    /// `GL_LINES` — the Lines family's primitive (0x0001), the mode
    /// rlgl's RL_LINES batches draw with and DrawLine emits. Kept next to
    /// the glad symbol that needs it (see the extern-block comment).
    pub(super) const GL_LINES: u32 = 0x0001;
    /// `GL_SHADER_STORAGE_BARRIER_BIT | GL_SHADER_IMAGE_ACCESS_BARRIER_BIT |
    /// GL_TEXTURE_FETCH_BARRIER_BIT` — orders every compute-side write (SSBO
    /// stores AND image stores) against every later consumer this frame: SSBO
    /// reads, other dispatches, GPU draws, and raylib's own texture sampling
    /// (a compute-written image drawn with `gfx.img`). The extra bits are
    /// no-ops when no image work happened, so one barrier serves the whole
    /// GPU surface.
    pub(super) const GL_SHADER_STORAGE_BARRIER_BIT: u32 = 0x2000;
    pub(super) const GL_SHADER_IMAGE_ACCESS_BARRIER_BIT: u32 = 0x0004;
    pub(super) const GL_TEXTURE_FETCH_BARRIER_BIT: u32 = 0x0008;
    /// `GL_MAX_COMPUTE_WORK_GROUP_SIZE` / `..._INVOCATIONS` / version queries.
    pub(super) const GL_MAX_COMPUTE_WORK_GROUP_SIZE: u32 = 0x91BF;
    pub(super) const GL_MAX_COMPUTE_WORK_GROUP_INVOCATIONS: i32 = 0x90EB;
    pub(super) const GL_MAJOR_VERSION: i32 = 0x821B;
    pub(super) const GL_MINOR_VERSION: i32 = 0x821C;
}
#[cfg(has_compute)]
use consts::{
    GL_COMPUTE_SHADER, GL_LINES, GL_MAJOR_VERSION, GL_MAX_COMPUTE_WORK_GROUP_INVOCATIONS,
    GL_MAX_COMPUTE_WORK_GROUP_SIZE, GL_MINOR_VERSION, GL_SHADER_IMAGE_ACCESS_BARRIER_BIT,
    GL_SHADER_STORAGE_BARRIER_BIT, GL_TEXTURE_FETCH_BARRIER_BIT, RL_FLOAT, RL_UNIFORM_INT,
};

// ---------------------------------------------------------------------------
// Capability probe
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
pub(super) struct Caps {
    pub(super) backend: &'static str,
    /// `(major, minor)` when the context reports one; None where the
    /// compile-time backend makes the query pointless (ES2/web stubs).
    pub(super) gl: Option<(i32, i32)>,
    pub(super) compute: bool,
    invocations: i32,
    /// `GL_MAX_COMPUTE_WORK_GROUP_SIZE` per dimension (local workgroup).
    group: [i32; 3],
}

/// Compile-time backend name. The cfg chain mirrors the availability story:
/// web, Android, the `gles` build and macOS cannot run compute; the desktop
/// Windows/Linux build (the opengl_43 dependency gate) can.
fn backend_name() -> &'static str {
    #[cfg(target_os = "emscripten")]
    {
        "webgl2"
    }
    #[cfg(all(not(target_os = "emscripten"), target_os = "android"))]
    {
        "gles2"
    }
    #[cfg(all(
        not(target_os = "emscripten"),
        not(target_os = "android"),
        feature = "gles"
    ))]
    {
        "gles2"
    }
    #[cfg(all(
        not(target_os = "emscripten"),
        not(target_os = "android"),
        not(feature = "gles"),
        target_os = "macos"
    ))]
    {
        "gl33"
    }
    #[cfg(all(
        not(target_os = "emscripten"),
        not(target_os = "android"),
        not(feature = "gles"),
        not(target_os = "macos")
    ))]
    {
        "gl43"
    }
}

thread_local! {
    /// One probe per process: the GL context (and glad's loader state) is
    /// created once at window init and never changes underneath us.
    static CAPS: RefCell<Option<Caps>> = const { RefCell::new(None) };
}

/// Shared with the sibling `particles` module (the pool reads the backend
/// name and compute flag for its own error surfaces and the attractor gate).
pub(super) fn probe() -> Caps {
    CAPS.with(|c| {
        if let Some(caps) = c.borrow().as_ref() {
            return *caps;
        }
        let caps = Caps {
            backend: backend_name(),
            gl: query_gl_version(),
            compute: compute_available_raw(),
            invocations: 0,
            group: [0; 3],
        };
        let caps = finish_caps(caps);
        *c.borrow_mut() = Some(caps);
        caps
    })
}

/// Fills in the workgroup limits when compute is live. The GL queries only
/// compile on the has_compute targets (the constants are gated with them);
/// the stub targets keep the zeroed fields they never read.
#[cfg(has_compute)]
fn finish_caps(caps: Caps) -> Caps {
    if caps.compute {
        Caps {
            invocations: query_int(GL_MAX_COMPUTE_WORK_GROUP_INVOCATIONS).unwrap_or(0),
            group: query_int_indexed(GL_MAX_COMPUTE_WORK_GROUP_SIZE),
            ..caps
        }
    } else {
        caps
    }
}

#[cfg(not(has_compute))]
fn finish_caps(caps: Caps) -> Caps {
    caps
}

/// True when this build can reference the compute pipeline AND the context
/// actually provides it. On the stub targets this is compile-time false; on
/// desktop it is the glad pointer check (belt and braces — a GL 4.3 context
/// loads them, but the check costs nothing and keeps a GL33 desktop build
/// from dispatching into nothing). glDrawArraysInstanced is part of the same
/// check because the GPU batch family draws through it (the explicit-mode
/// call the Lines family needs); a context that cannot instance-draw cannot
/// run the GPU surface either.
#[cfg(has_compute)]
fn compute_available_raw() -> bool {
    // SAFETY: reading a C-exported data symbol; valid for the process
    // lifetime (the statically linked raylib defines it).
    unsafe { gl::glad_glDispatchCompute.is_some() && gl::glad_glDrawArraysInstanced.is_some() }
}

#[cfg(not(has_compute))]
fn compute_available_raw() -> bool {
    false
}

#[cfg(has_compute)]
fn query_gl_version() -> Option<(i32, i32)> {
    // SAFETY: inside a live GL context (the session runs after InitWindow);
    // the pointer is loaded for any 3.0+ context.
    unsafe {
        let get = gl::glad_glGetIntegerv?;
        let (mut major, mut minor) = (0, 0);
        get(GL_MAJOR_VERSION, &mut major);
        get(GL_MINOR_VERSION, &mut minor);
        if major <= 0 {
            None
        } else {
            Some((major, minor))
        }
    }
}

#[cfg(not(has_compute))]
fn query_gl_version() -> Option<(i32, i32)> {
    None
}

#[cfg(has_compute)]
fn query_int(pname: i32) -> Option<i32> {
    // SAFETY: as query_gl_version.
    unsafe {
        let get = gl::glad_glGetIntegerv?;
        let mut v = 0;
        get(pname, &mut v);
        Some(v)
    }
}

#[cfg(has_compute)]
fn query_int_indexed(pname: u32) -> [i32; 3] {
    // SAFETY: as query_gl_version.
    unsafe {
        let Some(get) = gl::glad_glGetIntegeri_v else {
            return [0; 3];
        };
        let mut out = [0; 3];
        for (i, slot) in out.iter_mut().enumerate() {
            get(pname, i as u32, slot);
        }
        out
    }
}

/// The shared guard for every GL-touching Lua call: a catchable error that
/// names the backend and the probe, so a game on GLES2/web gets one clear
/// message instead of a missing-symbol or GL error.
fn require_compute(fn_name: &str) -> LuaResult<()> {
    if !probe().compute {
        return Err(mlua::Error::external(format!(
            "{fn_name}: GPU compute is not available on this backend ({}). \
             Probe with gfx.gpu_caps().compute and keep a CPU fallback; \
             the platform matrix is in README.md (GPU compute section).",
            backend_name()
        )));
    }
    Ok(())
}

/// Maps a Lua uniform value to `(rl type, [f32; 4], count)` — a number is a
/// float, a 2/3/4-length numeric table is a vec2/3/4. Same contract as the
/// post-process `gfx.shader_uniform` value grammar (including Lua 5.5
/// integers landing as floats — an integer literal is `Value::Integer`, not
/// `Value::Number`, so both variants are checked). Pure and unit-tested.
fn parse_compute_uniform(value: &LuaValue) -> Result<(i32, [f32; 4], i32), String> {
    if let Some(n) = value.as_f64() {
        if !n.is_finite() {
            return Err("uniform value must be finite".to_string());
        }
        return Ok((RL_UNIFORM_FLOAT, [n as f32, 0.0, 0.0, 0.0], 1));
    }
    if let Some(n) = value.as_integer() {
        return Ok((RL_UNIFORM_FLOAT, [n as f32, 0.0, 0.0, 0.0], 1));
    }
    if let LuaValue::Table(t) = value {
        let len = t.raw_len();
        if !(2..=4).contains(&len) {
            return Err(format!(
                "uniform table must have 2, 3, or 4 numbers, got {len}"
            ));
        }
        let mut vals = [0f32; 4];
        for (i, slot) in vals.iter_mut().enumerate().take(len) {
            let v: f64 = t
                .raw_get(i + 1)
                .map_err(|e| format!("uniform index {}: {e}", i + 1))?;
            if !v.is_finite() {
                return Err(format!("uniform index {} must be finite", i + 1));
            }
            *slot = v as f32;
        }
        let kind = match len {
            2 => RL_UNIFORM_VEC2,
            3 => RL_UNIFORM_VEC3,
            _ => RL_UNIFORM_VEC4,
        };
        return Ok((kind, vals, 1));
    }
    Err("uniform value must be a number or a 2/3/4-length numeric table".to_string())
}

/// The GPU barrier, issued between a compute-side write (SSBO or image) and
/// any later consumer. Only referenced from the has_compute GL bodies.
#[cfg(has_compute)]
fn gpu_barrier() {
    // SAFETY: main thread with a live context; loaded on GL 4.3.
    unsafe {
        if let Some(barrier) = gl::glad_glMemoryBarrier {
            barrier(
                GL_SHADER_STORAGE_BARRIER_BIT
                    | GL_SHADER_IMAGE_ACCESS_BARRIER_BIT
                    | GL_TEXTURE_FETCH_BARRIER_BIT,
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Pure helpers (unit-tested without a GL context)
// ---------------------------------------------------------------------------

/// Validates `count` groups per dimension. Returns None for an all-zero
/// dispatch (the documented no-op), Ok(groups) otherwise.
fn validate_groups(
    fn_name: &str,
    gx: f64,
    gy: f64,
    gz: f64,
) -> Result<Option<(u32, u32, u32)>, String> {
    let dims = [gx, gy, gz];
    for (i, g) in dims.iter().enumerate() {
        if !g.is_finite() || *g < 0.0 {
            return Err(format!(
                "{fn_name}: group count {i} must be a finite number >= 0, got {g}"
            ));
        }
        if g.fract() != 0.0 {
            return Err(format!(
                "{fn_name}: group count {i} must be a whole number, got {g}"
            ));
        }
        if *g > u32::MAX as f64 {
            return Err(format!("{fn_name}: group count {i} exceeds u32 range"));
        }
    }
    if gx == 0.0 && gy == 0.0 && gz == 0.0 {
        return Ok(None);
    }
    Ok(Some((gx as u32, gy as u32, gz as u32)))
}

/// Maps the optional `usage` string to the GL usage enum. Strings match the
/// engine's naming style ("stream" | "dynamic" | "static"); nil defaults to
/// dynamic.
fn parse_usage(usage: Option<&str>) -> Result<i32, String> {
    match usage {
        None => Ok(USAGE_DYNAMIC),
        Some("stream") => Ok(USAGE_STREAM),
        Some("dynamic") => Ok(USAGE_DYNAMIC),
        Some("static") => Ok(USAGE_STATIC),
        Some(other) => Err(format!(
            "gfx.ssbo_create: usage must be \"stream\", \"dynamic\" or \"static\", got \"{other}\""
        )),
    }
}

/// Validates an `(offset, len)` byte span against the SSBO size. Both must be
/// 4-byte aligned (std430 float arrays) and inside the buffer.
fn validate_span(fn_name: &str, size: u32, offset: f64, len: usize) -> Result<(u32, u32), String> {
    if !offset.is_finite() || offset < 0.0 {
        return Err(format!(
            "{fn_name}: offset must be a finite number >= 0, got {offset}"
        ));
    }
    if offset.fract() != 0.0 {
        return Err(format!(
            "{fn_name}: offset must be a whole number, got {offset}"
        ));
    }
    let offset = offset as u64;
    if !offset.is_multiple_of(4) {
        return Err(format!(
            "{fn_name}: offset {offset} is not 4-byte aligned (pack floats; std430 layout)"
        ));
    }
    if !len.is_multiple_of(4) {
        return Err(format!(
            "{fn_name}: byte length {len} is not a multiple of 4 (pack whole floats)"
        ));
    }
    if offset + len as u64 > size as u64 {
        return Err(format!(
            "{fn_name}: span [{offset}, {}) exceeds the buffer size of {size} bytes",
            offset + len as u64
        ));
    }
    Ok((offset as u32, len as u32))
}

/// Validates a whole-number non-negative byte count (read/copy sizes).
fn validate_count(fn_name: &str, count: f64) -> Result<u32, String> {
    if !count.is_finite() || count < 0.0 {
        return Err(format!(
            "{fn_name}: count must be a finite number >= 0, got {count}"
        ));
    }
    if count.fract() != 0.0 {
        return Err(format!(
            "{fn_name}: count must be a whole number, got {count}"
        ));
    }
    if count % 4.0 != 0.0 {
        return Err(format!(
            "{fn_name}: count {count} is not a multiple of 4 (whole floats only)"
        ));
    }
    if count > u32::MAX as f64 {
        return Err(format!("{fn_name}: count exceeds the u32 byte range"));
    }
    Ok(count as u32)
}

/// Validates a stock batch draw's entry count against the buffer size and
/// the draw-call instance limit. The count grammar matches the existing GPU
/// surface (finite, whole, >= 0) and the byte math mirrors
/// `gpu_points_draw`'s 6-floats-per-particle check, generalized to the
/// family's stride + topology. Returns the entry count.
fn validate_batch_count(
    fn_name: &str,
    count: f64,
    stride: usize,
    verts_per_instance: usize,
    buf_size: u32,
) -> Result<usize, String> {
    if !count.is_finite() || count < 0.0 {
        return Err(format!(
            "{fn_name}: count must be a finite number >= 0, got {count}"
        ));
    }
    if count.fract() != 0.0 {
        return Err(format!(
            "{fn_name}: count must be a whole number of entries, got {count}"
        ));
    }
    let count = count as usize;
    let floats_needed = count * stride;
    if floats_needed > buf_size as usize / 4 {
        return Err(format!(
            "{fn_name}: {count} entries need {} bytes ({stride} floats each) \
             but the buffer holds {buf_size}",
            floats_needed * 4
        ));
    }
    // rlDrawVertexArrayInstanced takes an i32 instance count and an i32
    // first-vertex vertex count; both products must stay in range.
    if count as u64 > i32::MAX as u64 || count as u64 * verts_per_instance as u64 > i32::MAX as u64
    {
        return Err(format!(
            "{fn_name}: {count} entries exceed the draw-call instance limit"
        ));
    }
    Ok(count)
}

/// Maps the optional `access` string to `rlBindImageTexture`'s readonly
/// flag: "read" is GL_READ_ONLY (the safe default — a compute shader can
/// load texels but not store), "read_write" is GL_READ_WRITE (the write
/// path; GL has no write-only mode on this rlgl wrapper).
fn parse_access(fn_name: &str, access: Option<&str>) -> Result<bool, String> {
    match access {
        None => Ok(true),
        Some("read") => Ok(true),
        Some("read_write") => Ok(false),
        Some(other) => Err(format!(
            "{fn_name}: access must be \"read\" or \"read_write\", got \"{other}\""
        )),
    }
}

/// Maps an image format name to the raylib `PIXELFORMAT_*` value
/// rlBindImageTexture expects. "auto" resolves to the texture's own recorded
/// format at the call site. Only the uncompressed family is accepted: the
/// compressed formats have no GL image-unit mapping, so binding one would
/// silently produce an invalid image.
fn parse_pixel_format(fn_name: &str, format: &str) -> Result<i32, String> {
    let pf = match format {
        "grayscale" => PF_GRAYSCALE,
        "gray_alpha" => PF_GRAY_ALPHA,
        "r5g6b5" => PF_R5G6B5,
        "r8g8b8" => PF_R8G8B8,
        "r5g5b5a1" => PF_R5G5B5A1,
        "r4g4b4a4" => PF_R4G4B4A4,
        "r8g8b8a8" => PF_R8G8B8A8,
        "r32" => PF_R32,
        "r32g32b32" => PF_R32G32B32,
        "r32g32b32a32" => PF_R32G32B32A32,
        "r16" => PF_R16,
        "r16g16b16" => PF_R16G16B16,
        "r16g16b16a16" => PF_R16G16B16A16,
        other => {
            return Err(format!(
                "{fn_name}: format must be \"auto\" or an uncompressed pixel format \
                 (grayscale, gray_alpha, r5g6b5, r8g8b8, r5g5b5a1, r4g4b4a4, r8g8b8a8, \
                 r32, r32g32b32, r32g32b32a32, r16, r16g16b16, r16g16b16a16), got \"{other}\""
            ));
        }
    };
    Ok(pf)
}

/// The ACTIVE palette as normalized f32 RGBA, slot 1..=len in order — the
/// exact colors `palette::color` resolves for those slots (slot 0's true
/// white and the magenta out-of-range sentinel are resolved in the shader,
/// mirroring palette::lookup's branch order). GL-independent, so the unit
/// tests run it without a context.
#[cfg_attr(not(has_compute), allow(dead_code))]
pub(super) fn palette_f32() -> Vec<[f32; 4]> {
    let pal = crate::core::palette::active_snapshot();
    let len = pal.len();
    (1..=len as i32)
        .map(|slot| {
            let c = pal.lookup(slot);
            [
                c.r as f32 / 255.0,
                c.g as f32 / 255.0,
                c.b as f32 / 255.0,
                c.a as f32 / 255.0,
            ]
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Lua-facing handles
// ---------------------------------------------------------------------------

/// A compute shader program (`gfx.compute_load`). GC-drop unloads the GL
/// program; the id cell zeroes on explicit unload so a drop afterwards is a
/// no-op.
pub struct GpuProgram(Cell<u32>);

impl GpuProgram {
    fn id(&self) -> u32 {
        self.0.get()
    }

    fn take(&self) -> u32 {
        self.0.replace(0)
    }
}

impl Drop for GpuProgram {
    fn drop(&mut self) {
        #[cfg(has_compute)]
        {
            let id = self.0.get();
            if id != 0 {
                // SAFETY: main thread with a live context (Lua GC and the GL
                // context share it); the id came from a successful load.
                unsafe { gl::rlUnloadShaderProgram(id) };
            }
        }
    }
}

impl LuaUserData for GpuProgram {}

/// A shader storage buffer (`gfx.ssbo_create`). Same GC-drop / zero-on-unload
/// contract as `GpuProgram`.
pub struct Ssbo {
    id: Cell<u32>,
    size: u32,
}

impl Ssbo {
    fn id(&self) -> u32 {
        self.id.get()
    }

    fn take(&self) -> u32 {
        self.id.replace(0)
    }

    fn size(&self) -> u32 {
        self.size
    }
}

impl LuaUserData for Ssbo {}

impl Drop for Ssbo {
    fn drop(&mut self) {
        #[cfg(has_compute)]
        {
            let id = self.id.get();
            if id != 0 {
                // SAFETY: as GpuProgram::drop.
                unsafe { gl::rlUnloadShaderBuffer(id) };
            }
        }
    }
}

/// One `(id, binding)` pair resolved from the dispatch's optional SSBO array.
/// Ids are copied out while the borrow lives; nothing can unload mid-call
/// (single thread), so the copies are the handles to use.
#[cfg_attr(not(has_compute), allow(dead_code))]
struct BoundSsbo {
    id: u32,
    binding: u32,
}

/// Resolves and validates the SSBO array for a dispatch. Pure-ish (no GL):
/// bad entries error before any GL state moves.
fn parse_ssbo_list(fn_name: &str, buf_tbl: &LuaTable) -> LuaResult<Vec<BoundSsbo>> {
    let mut out = Vec::new();
    for (i, v) in buf_tbl.sequence_values::<LuaAnyUserData>().enumerate() {
        let ud = v.map_err(|e| {
            mlua::Error::external(format!(
                "{fn_name}: buffer entry {} must be an ssbo userdata: {e}",
                i + 1
            ))
        })?;
        let binding = i as u32;
        if binding >= 8 {
            return Err(mlua::Error::external(format!(
                "{fn_name}: at most 8 SSBO bindings per dispatch, got entry {}",
                i + 1
            )));
        }
        let s = ud.borrow::<Ssbo>().map_err(|_| {
            mlua::Error::external(format!(
                "{fn_name}: buffer entry {} is not an ssbo (got a different userdata type)",
                i + 1
            ))
        })?;
        let id = s.id();
        if id == 0 {
            return Err(mlua::Error::external(format!(
                "{fn_name}: the ssbo bound at index {binding} has been unloaded"
            )));
        }
        out.push(BoundSsbo { id, binding });
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// The stock points draw program (vertex pulling)
// ---------------------------------------------------------------------------

/// One unit-quad corner per vertex (the VAO's single static attribute), one
/// particle per instance: corner order matches the vb.rs quad emission
/// (TL, BL, BR, TL, BR, TR) so winding and triangles match every other
/// engine quad, and the per-particle state comes from the SSBO at
/// gl_InstanceID.
#[cfg(has_compute)]
const POINTS_VS: &[u8] = b"#version 430 core
layout(location = 0) in vec2 a_corner;
layout(std430, binding = 0) readonly restrict buffer Particles {
    float data[]; // 6 floats per particle: x, y, r, g, b, a
};
uniform mat4 u_mvp;
uniform float u_size; // quad edge in game-space pixels; particles center on x/y
out vec4 v_color;
out vec2 v_uv;
void main() {
    int p = gl_InstanceID;
    vec2 pos = vec2(data[p * 6 + 0], data[p * 6 + 1]);
    v_color = vec4(data[p * 6 + 2], data[p * 6 + 3], data[p * 6 + 4], data[p * 6 + 5]);
    vec2 world = pos + (a_corner - 0.5) * u_size;
    v_uv = a_corner;
    gl_Position = u_mvp * vec4(world, 0.0, 1.0);
}\0";

#[cfg(has_compute)]
const POINTS_FS: &[u8] = b"#version 430 core
in vec4 v_color;
in vec2 v_uv;
uniform int u_mode; // 0 = square, 1 = circle
out vec4 frag_color;
void main() {
    if (u_mode == 1 && dot(v_uv - 0.5, v_uv - 0.5) > 0.25) {
        discard;
    }
    frag_color = v_color;
}\0";

#[derive(Clone, Copy)]
#[cfg_attr(not(has_compute), allow(dead_code))]
struct PointsState {
    vao: u32,
    program: u32,
    loc_mvp: i32,
    loc_size: i32,
    loc_mode: i32,
}

/// The static unit-quad corner table (TL, BL, BR, TL, BR, TR) — one vec2 per
/// vertex, fed instanced with divisor 1.
#[cfg(has_compute)]
const CORNERS: [f32; 12] = [
    0.0, 0.0, // TL
    0.0, 1.0, // BL
    1.0, 1.0, // BR
    0.0, 0.0, // TL
    1.0, 1.0, // BR
    1.0, 0.0, // TR
];

thread_local! {
    /// The stock points program, created lazily inside the first draw (a GL
    /// context is required to compile shaders, so `_init` cannot pre-build
    /// it). One per process; the OS reclaims on exit like the other engine
    /// GL objects. Errors cache too: a program that failed to link once
    /// would fail every frame, and the error must reach Lua every call
    /// instead of silently drawing nothing.
    static POINTS: RefCell<Option<Result<PointsState, String>>> = const { RefCell::new(None) };
}

/// Loads (or returns the cached) stock points program.
fn ensure_points_program() -> Result<PointsState, String> {
    POINTS.with(|c| {
        if let Some(cached) = c.borrow().as_ref() {
            return cached.clone();
        }
        let built = build_points_program();
        *c.borrow_mut() = Some(built.clone());
        built
    })
}

#[cfg(has_compute)]
fn build_points_program() -> Result<PointsState, String> {
    // SAFETY: inside a render pass with a live context; sources are
    // NUL-terminated consts.
    unsafe {
        let program = gl::rlLoadShaderProgram(
            POINTS_VS.as_ptr().cast::<std::ffi::c_char>(),
            POINTS_FS.as_ptr().cast::<std::ffi::c_char>(),
        );
        if program == 0 {
            return Err(
                "gfx.gpu_points_draw: the stock particle program failed to compile/link \
                 (see the GL log above; GL 4.3 is required)"
                    .to_string(),
            );
        }
        let vao = gl::rlLoadVertexArray();
        if vao == 0 {
            gl::rlUnloadShaderProgram(program);
            return Err(
                "gfx.gpu_points_draw: vertex arrays are unavailable on this context".to_string(),
            );
        }
        // The corner attribute is set up while the VAO is bound (the
        // attribute captures the VBO binding), then editing stops: enable
        // the attribute index, load the static corner VBO, describe it,
        // mark it per-instance.
        gl::rlEnableVertexArray(vao);
        gl::rlEnableVertexAttribute(0);
        // The VBO id isn't retained: the VAO keeps the buffer alive, and the
        // program/VAO/VBO trio lives for the process like the other engine
        // GL singletons (vb.rs's VB, the font atlas) — the OS reclaims on
        // exit.
        let _vbo =
            gl::rlLoadVertexBuffer(CORNERS.as_ptr().cast(), (CORNERS.len() * 4) as i32, false);
        gl::rlSetVertexAttribute(0, 2, RL_FLOAT, false, 0, 0);
        // No divisor: with glDrawArraysInstanced(0, 6, count) the attribute
        // restarts from vertex 0 for every instance, so each instance sees
        // the whole corner table while gl_InstanceID picks the particle.
        gl::rlDisableVertexArray();
        let name = |n: &str| {
            let c = std::ffi::CString::new(n).expect("uniform names have no NULs");
            gl::rlGetLocationUniform(program, c.as_ptr())
        };
        let loc_mvp = name("u_mvp");
        let loc_size = name("u_size");
        let loc_mode = name("u_mode");
        // A driver may optimize a uniform out (e.g. when a game never
        // exercises one of the modes); missing locations are skipped at draw
        // time instead of treated as fatal.
        Ok(PointsState {
            vao,
            program,
            loc_mvp,
            loc_size,
            loc_mode,
        })
    }
}

#[cfg(not(has_compute))]
fn build_points_program() -> Result<PointsState, String> {
    Err("unreachable: require_compute gates every caller".to_string())
}

// ---------------------------------------------------------------------------
// GL bodies, cfg-split per function: the has_compute arm does the work, the stub
// arm is a reachable-only-if-guard-broke error. This split is what keeps the
// Android/web link free of GL 4.3 symbol references.
// ---------------------------------------------------------------------------

#[cfg(has_compute)]
fn load_compute_program(src: &[u8]) -> Result<u32, mlua::Error> {
    let csrc = std::ffi::CString::new(src).map_err(|e| {
        mlua::Error::external(format!(
            "gfx.compute_load: shader source contains a NUL byte: {e}"
        ))
    })?;
    // SAFETY: main thread, live context; the source outlives the call.
    let shader = unsafe { gl::rlLoadShader(csrc.as_ptr(), GL_COMPUTE_SHADER) };
    if shader == 0 {
        return Err(mlua::Error::external(
            "gfx.compute_load: compute shader failed to compile (see the GL log above)",
        ));
    }
    // SAFETY: as above; the shader id came from a successful compile.
    let program = unsafe { gl::rlLoadShaderProgramCompute(shader) };
    // The program owns the shader once linked (or the link failed and the
    // shader object is still ours to release).
    unsafe { gl::rlUnloadShader(shader) };
    if program == 0 {
        return Err(mlua::Error::external(
            "gfx.compute_load: compute program failed to link (see the GL log above)",
        ));
    }
    Ok(program)
}

#[cfg(not(has_compute))]
fn load_compute_program(_src: &[u8]) -> Result<u32, mlua::Error> {
    Err(mlua::Error::external(
        "gfx.compute_load: unreachable on this backend (require_compute gate failed)",
    ))
}

#[cfg(has_compute)]
fn unload_program(id: u32) {
    // SAFETY: main thread, live context; id came from a successful load.
    unsafe { gl::rlUnloadShaderProgram(id) };
}

#[cfg(not(has_compute))]
fn unload_program(_id: u32) {}

#[cfg(has_compute)]
fn set_compute_uniform(program: u32, name: &str, kind: i32, vals: [f32; 4]) -> Result<(), String> {
    let cname = std::ffi::CString::new(name)
        .map_err(|_| "gfx.compute_uniform: uniform name contains a NUL byte".to_string())?;
    // SAFETY: main thread, live context. glUniform* requires the program to
    // be bound, so bind, set, and restore the default — the resting state
    // matches raylib's own draws.
    unsafe {
        let loc = gl::rlGetLocationUniform(program, cname.as_ptr());
        if loc < 0 {
            return Err(format!(
                "gfx.compute_uniform: uniform \"{name}\" not found in the program \
                 (declared but optimized out?)"
            ));
        }
        gl::rlEnableShader(program);
        // GL errors are sticky: drain the flag before the set so the check
        // after it attributes the error to THIS call. A mismatched glUniform*
        // type — a float driven onto an `int` uniform, the classic silent
        // trap — raises GL_INVALID_OPERATION here, and without the check the
        // dispatch (and every later one) fails with 0x502 while the game
        // sees nothing.
        if let Some(get_error) = gl::glad_glGetError {
            let _ = get_error();
        }
        gl::rlSetUniform(loc, vals.as_ptr().cast(), kind, 1);
        if let Some(get_error) = gl::glad_glGetError {
            let e = get_error();
            if e != 0 {
                gl::rlEnableShader(gl::rlGetShaderIdDefault());
                return Err(format!(
                    "gfx.compute_uniform: GL error 0x{e:X} while setting uniform \"{name}\" \
                     (most often a type mismatch: the Lua surface sends floats, so the \
                     shader must declare float/vecN uniforms — an int/ivecN uniform \
                     rejects them)"
                ));
            }
        }
        gl::rlEnableShader(gl::rlGetShaderIdDefault());
    }
    Ok(())
}

#[cfg(not(has_compute))]
fn set_compute_uniform(
    _program: u32,
    _name: &str,
    _kind: i32,
    _vals: [f32; 4],
) -> Result<(), String> {
    Err("gfx.compute_uniform: unreachable on this backend (require_compute gate failed)".into())
}

#[cfg(has_compute)]
fn unload_ssbo(id: u32) {
    // SAFETY: main thread, live context; id came from a successful load.
    unsafe { gl::rlUnloadShaderBuffer(id) };
}

#[cfg(not(has_compute))]
fn unload_ssbo(_id: u32) {}

#[cfg(has_compute)]
fn create_ssbo(size: u32, init: Option<&[u8]>, hint: i32) -> Result<u32, mlua::Error> {
    // SAFETY: main thread, live context. data == NULL zeroes the buffer
    // (rlLoadShaderBuffer's documented NULL path).
    let id = unsafe {
        gl::rlLoadShaderBuffer(
            size,
            init.map_or(std::ptr::null(), |b| b.as_ptr().cast()),
            hint,
        )
    };
    if id == 0 {
        return Err(mlua::Error::external(format!(
            "gfx.ssbo_create: the GL driver refused a {size} byte storage buffer \
             (see the GL log above; the per-block size limit may be lower)"
        )));
    }
    Ok(id)
}

#[cfg(not(has_compute))]
fn create_ssbo(_size: u32, _init: Option<&[u8]>, _hint: i32) -> Result<u32, mlua::Error> {
    Err(mlua::Error::external(
        "gfx.ssbo_create: unreachable on this backend (require_compute gate failed)",
    ))
}

#[cfg(has_compute)]
fn write_ssbo(id: u32, bytes: &[u8], offset: u32, len: u32) -> LuaResult<()> {
    // SAFETY: main thread, live context; span validated against the buffer
    // size before this call.
    unsafe { gl::rlUpdateShaderBuffer(id, bytes.as_ptr().cast(), len, offset) };
    Ok(())
}

#[cfg(not(has_compute))]
fn write_ssbo(_id: u32, _bytes: &[u8], _offset: u32, _len: u32) -> LuaResult<()> {
    Err(mlua::Error::external(
        "gfx.ssbo_write: unreachable on this backend (require_compute gate failed)",
    ))
}

// ---- engine staging ring (buffer overloads) --------------------------------
//
// The DrawBuffer overloads of the stock batch family copy the buffer's
// floats into an engine-owned SSBO before drawing. Rotation is a latency
// affordance, not a correctness requirement: the copy rides
// `rlUpdateShaderBuffer` (glBufferSubData), which GL serializes against
// pending draws reading the same storage — a hot slot can stall a copy,
// never corrupt a draw. Eight slots keep even a bullet-hell frame's
// per-family flush count away from any stall, and the slots grow lazily
// to the largest draw seen so games with small batches never pay for
// the full-size storage. Compute-only: the const only feeds staging_take.
#[cfg(has_compute)]
const STAGING_SLOTS: usize = 8;

#[cfg(has_compute)]
struct StagingSlot {
    id: u32,
    bytes: u32,
}

#[cfg(has_compute)]
thread_local! {
    static STAGING: RefCell<(Vec<StagingSlot>, usize)> = const { RefCell::new((Vec::new(), 0)) };
}

/// Copies `bytes` into the next staging slot (growing every slot when a
/// draw exceeds the current size) and returns that slot's SSBO id for
/// `draw_batch`. Slots are process-lived, like `PINNED_BUFFERS`: an F5 hard
/// reset drops the VM but keeps the GL ids, which stay valid against the
/// same context and are simply reused.
#[cfg(has_compute)]
fn staging_take(bytes: &[u8]) -> LuaResult<u32> {
    STAGING.with(|cell| {
        let (slots, next) = &mut *cell.borrow_mut();
        if slots.is_empty() {
            slots.resize_with(STAGING_SLOTS, || StagingSlot { id: 0, bytes: 0 });
        }
        let need = bytes.len() as u32;
        if slots[0].bytes < need {
            // Grow: rebuild every slot at the new size. The caller's data
            // seeds the slot handed out below; the rest start zeroed — each
            // draw overwrites its own slot before issuing the call.
            let mut out = 0;
            for slot in slots.iter_mut() {
                if slot.id != 0 {
                    unload_ssbo(slot.id);
                }
                slot.id = create_ssbo(need, None, USAGE_STREAM).map_err(mlua::Error::external)?;
                slot.bytes = need;
                out = slot.id;
            }
            *next = 1 % slots.len();
            return write_ssbo(out, bytes, 0, need).map(|()| out);
        }
        let idx = *next % slots.len();
        let (id, result) = {
            let slot = &mut slots[idx];
            let id = slot.id;
            let result = write_ssbo(id, bytes, 0, need);
            (id, result)
        };
        *next = (idx + 1) % slots.len();
        result.map(|()| id)
    })
}

#[cfg(not(has_compute))]
fn staging_take(_bytes: &[u8]) -> LuaResult<u32> {
    Err(mlua::Error::external(
        "gfx.gpu draw: unreachable on this backend (require_compute gate failed)",
    ))
}

/// Byte view of an f32 slice for the staging copy. `f32` has no invalid bit
/// patterns and the alignment matches, so every byte of the view is valid.
fn f32_bytes(s: &[f32]) -> &[u8] {
    // SAFETY: same length in bytes (4 per element), same alignment (4), and
    // `u8` has no invalid values — the view can never be unsound to read.
    unsafe { std::slice::from_raw_parts(s.as_ptr().cast(), s.len() * 4) }
}

#[cfg(has_compute)]
fn read_ssbo(id: u32, offset: u32, len: u32) -> LuaResult<Vec<u8>> {
    let mut out = vec![0u8; len as usize];
    // SAFETY: main thread, live context; span validated. The barrier orders
    // this read after any compute write this frame.
    unsafe {
        gpu_barrier();
        gl::rlReadShaderBuffer(id, out.as_mut_ptr().cast(), len, offset);
    }
    Ok(out)
}

#[cfg(not(has_compute))]
fn read_ssbo(_id: u32, _offset: u32, _len: u32) -> LuaResult<Vec<u8>> {
    Err(mlua::Error::external(
        "gfx.ssbo_read: unreachable on this backend (require_compute gate failed)",
    ))
}

#[cfg(has_compute)]
fn copy_ssbo(src: u32, dst: u32, src_off: u32, dst_off: u32, count: u32) -> LuaResult<()> {
    // SAFETY: main thread, live context; both spans validated.
    unsafe { gl::rlCopyShaderBuffer(dst, src, dst_off, src_off, count) };
    Ok(())
}

#[cfg(not(has_compute))]
fn copy_ssbo(_src: u32, _dst: u32, _src_off: u32, _dst_off: u32, _count: u32) -> LuaResult<()> {
    Err(mlua::Error::external(
        "gfx.ssbo_copy: unreachable on this backend (require_compute gate failed)",
    ))
}

#[cfg(has_compute)]
fn dispatch_groups(program: u32, bufs: &[BoundSsbo], gx: u32, gy: u32, gz: u32) -> LuaResult<()> {
    // SAFETY: main thread, live context. The dispatch binds its program +
    // SSBOs, barriers, dispatches, then restores the default program and
    // unbinds — the resting state matches raylib's own draws.
    crate::core::diag::count_gpu_dispatch();
    unsafe {
        gl::rlEnableShader(program);
        for b in bufs {
            gl::rlBindShaderBuffer(b.id, b.binding);
        }
        // Orders the PREVIOUS compute's writes against this dispatch's reads
        // (the write-after-read hazard the GL spec requires the app to order).
        gpu_barrier();
        gl::rlComputeShaderDispatch(gx, gy, gz);
        // Orders THIS dispatch's writes (SSBO stores and image stores) against
        // everything that reads them later this frame — including raylib's
        // own draws, which never issue barriers themselves.
        gpu_barrier();
        for b in bufs {
            gl::rlBindShaderBuffer(0, b.binding);
        }
        gl::rlEnableShader(gl::rlGetShaderIdDefault());
    }
    Ok(())
}

#[cfg(not(has_compute))]
fn dispatch_groups(
    _program: u32,
    _bufs: &[BoundSsbo],
    _gx: u32,
    _gy: u32,
    _gz: u32,
) -> LuaResult<()> {
    Err(mlua::Error::external(
        "gfx.compute_dispatch: unreachable on this backend (require_compute gate failed)",
    ))
}

#[cfg(has_compute)]
fn draw_points(points: &PointsState, ssbo: u32, verts: i32, size: f32, mode: i32) {
    // SAFETY: inside a render pass (`with_draw` contract); every call below
    // is main thread with a live context, and the resting state (default
    // program rebound, SSBO unbound, VAO unbound) matches what raylib's own
    // draws leave behind.
    unsafe {
        // Painter's order: submit raylib's pending vertices first, exactly
        // like the vb.rs batch path.
        gl::rlDrawRenderBatchActive();
        // Orders this frame's compute writes against the draw that reads them.
        gpu_barrier();
        gl::rlBindShaderBuffer(ssbo, 0);
        gl::rlEnableVertexArray(points.vao);
        gl::rlEnableShader(points.program);
        gl::rlSetUniformMatrix(
            points.loc_mvp,
            super::vb::matrix_multiply(&gl::rlGetMatrixModelview(), &gl::rlGetMatrixProjection()),
        );
        gl::rlSetUniform(
            points.loc_size,
            std::ptr::from_ref(&size).cast(),
            RL_UNIFORM_FLOAT,
            1,
        );
        gl::rlSetUniform(
            points.loc_mode,
            std::ptr::from_ref(&mode).cast(),
            RL_UNIFORM_INT,
            1,
        );
        gl::rlDrawVertexArrayInstanced(0, 6, verts / 6);
        gl::rlDisableVertexArray();
        gl::rlBindShaderBuffer(0, 0);
        gl::rlEnableShader(gl::rlGetShaderIdDefault());
    }
}

#[cfg(not(has_compute))]
fn draw_points(_points: &PointsState, _ssbo: u32, _verts: i32, _size: f32, _mode: i32) {}

// ---------------------------------------------------------------------------
// The stock batch draw family (v2.0). The engine-syntax twins of the CPU
// geometric/sprite batches: one SSBO of flattened Lua batch entries in, one
// instanced draw call out, colors resolved through the ACTIVE palette.
//
// Structure notes:
// - One shared builder (`build_stock_program`) compiles a VS/FS pair and a
//   VAO whose only attribute is a per-vertex FLOAT INDEX into the instance's
//   record (0..6 for the quad families' corner table, 0..2 for triangles,
//   0..1 for line endpoints). Divisor stays 0 — the reference points draw
//   learned this the hard way (divisor 1 walks the corner table past its six
//   entries and every later instance draws degenerate), and attribute-LESS
//   vertex pulling draws nothing at all on llvmpipe.
// - The palette prelude (`batch_vs_prelude`) generates the SSBO binding, the
//   u_mvp/u_pal uniforms and the `batch_color` lookup — the shader-side twin
//   of palette::lookup + shape_color: slot 0 true white, out-of-range
//   magenta, alpha multiplies the slot's own alpha. u_pal is UPLOADED ONCE
//   at build time; the palette is fixed per session (palette.png loads
//   before any Lua runs).
// - Each family owns one thread-local cache via the `stock_slot!` macro,
//   mirroring the POINTS cache: errors cache too, so a program that failed
//   to link once reaches Lua as an error every call instead of silently
//   drawing nothing.
// ---------------------------------------------------------------------------

/// A stock batch program: VAO + program + the two shared uniform locations.
/// Extra per-family locations are resolved into `extra` by name at build
/// time (index-position semantics are the family's own; -1 = the driver
/// stripped the uniform, and the draw skips the set — the same tolerance the
/// points program applies to its u_mvp/u_size/u_mode).
#[cfg_attr(not(has_compute), allow(dead_code))]
#[derive(Clone)]
struct StockState {
    vao: u32,
    program: u32,
    loc_mvp: i32,
    extra: Vec<i32>,
}

/// The shared VS prelude for every stock batch program: the SSBO (binding 0,
/// std430 float array), the MVP and palette uniforms, and `batch_color` —
/// the shader twin of palette::lookup + shape_color's alpha multiply.
#[cfg_attr(not(has_compute), allow(dead_code))]
fn batch_vs_prelude(pal_len: usize) -> String {
    format!(
        "#version 430 core
layout(std430, binding = 0) readonly restrict buffer Batch {{
    float data[]; // the Lua batch entries, flattened to floats
}};
uniform mat4 u_mvp;
uniform vec4 u_pal[{pal_len}];
// palette::lookup + shape_color as one function: slot 0 is true white,
// out-of-range is the magenta sentinel, and the trailing alpha (0..1)
// multiplies the slot's own alpha.
vec4 batch_color(int slot, float alpha) {{
    vec4 c;
    if (slot == 0) {{
        c = vec4(1.0);
    }} else if (slot >= 1 && slot < {pal_len}) {{
        c = u_pal[slot - 1];
    }} else {{
        c = vec4(1.0, 0.0, 1.0, 1.0);
    }}
    c.a *= clamp(alpha, 0.0, 1.0);
    return c;
}}
layout(location = 0) in float a_vert; // the vertex's index within the instance
"
    )
}

/// The quad families' corner table, in vb.rs's quad emission order (TL, BL,
/// BR, TL, BR, TR) — same winding and triangle split as every other engine
/// quad.
#[cfg_attr(not(has_compute), allow(dead_code))]
const QUAD_CORNERS_GLSL: &str = "const vec2 CORNERS[6] = vec2[6](
    vec2(0.0, 0.0), vec2(0.0, 1.0), vec2(1.0, 1.0),
    vec2(0.0, 0.0), vec2(1.0, 1.0), vec2(1.0, 0.0));";

/// Fragment stages. The palette resolves in the vertex stage, so there are
/// only three shapes across the whole family: plain, circle-discard, and the
/// sprite's textured multiply (which matches raylib's default FS:
/// texelColor * vertexColor).
#[cfg_attr(not(has_compute), allow(dead_code))]
const PLAIN_FS: &[u8] = b"#version 430 core
in vec4 v_color;
out vec4 frag_color;
void main() {
    frag_color = v_color;
}\0";

#[cfg_attr(not(has_compute), allow(dead_code))]
const CIRCLE_FS: &[u8] = b"#version 430 core
in vec4 v_color;
in vec2 v_uv;
out vec4 frag_color;
void main() {
    if (dot(v_uv - 0.5, v_uv - 0.5) > 0.25) {
        discard;
    }
    frag_color = v_color;
}\0";

#[cfg_attr(not(has_compute), allow(dead_code))]
const SPRITE_FS: &[u8] = b"#version 430 core
in vec4 v_color;
in vec2 v_uv;
uniform sampler2D u_tex;
out vec4 frag_color;
void main() {
    frag_color = texture(u_tex, v_uv) * v_color;
}\0";

/// Builds a stock batch program: VS/FS from generated sources, a VAO whose
/// single attribute is the `verts_per_instance`-entry vertex-index float
/// table (divisor 0, the load-bearing lesson from the points draw), and the
/// palette uploaded once. `extras` names per-family uniforms resolved into
/// StockState::extra in order.
#[cfg(has_compute)]
fn build_stock_program(
    fn_name: &str,
    vs: &str,
    fs: &[u8],
    verts_per_instance: usize,
    extras: &[&str],
) -> Result<StockState, String> {
    let pal = palette_f32();
    if pal.is_empty() {
        return Err(format!("{fn_name}: the active palette has no slots"));
    }
    if pal.len() > MAX_PALETTE_SLOTS {
        return Err(format!(
            "{fn_name}: the active palette has {} colors but GPU batch draws \
             support up to {MAX_PALETTE_SLOTS} (the GL 4.3 uniform-array minimum); \
             keep a CPU fallback (gfx.pxs / gfx.lines / ...) for this palette",
            pal.len()
        ));
    }
    let cvs = std::ffi::CString::new(vs)
        .map_err(|e| format!("{fn_name}: generated vertex source contains a NUL byte: {e}"))?;
    let cfs = std::ffi::CString::new(&fs[..fs.len() - 1])
        .map_err(|e| format!("{fn_name}: fragment source contains an interior NUL byte: {e}"))?;
    // SAFETY: main thread with a live context (first draw ran after
    // InitWindow); the sources are NUL-terminated for the duration of the
    // call.
    let program = unsafe { gl::rlLoadShaderProgram(cvs.as_ptr(), cfs.as_ptr()) };
    if program == 0 {
        return Err(format!(
            "{fn_name}: the stock batch program failed to compile/link \
             (see the GL log above; GL 4.3 is required)"
        ));
    }
    let vao = unsafe { gl::rlLoadVertexArray() };
    if vao == 0 {
        // SAFETY: as above; the program id came from a successful link.
        unsafe { gl::rlUnloadShaderProgram(program) };
        return Err(format!(
            "{fn_name}: vertex arrays are unavailable on this context"
        ));
    }
    // The index table: one float per vertex, 0..verts_per_instance, restarted
    // from the first entry for every instance (divisor 0 — see the section
    // comment). The VAO captures the buffer binding like the points draw's
    // does; the VBO id is not retained (the VAO keeps it alive, and the
    // program/VAO/VBO trio lives for the process like the other engine GL
    // singletons).
    let indices: Vec<f32> = (0..verts_per_instance).map(|i| i as f32).collect();
    // SAFETY: as above; inside the VAO's bind scope.
    unsafe {
        gl::rlEnableVertexArray(vao);
        gl::rlEnableVertexAttribute(0);
        let _vbo =
            gl::rlLoadVertexBuffer(indices.as_ptr().cast(), (indices.len() * 4) as i32, false);
        gl::rlSetVertexAttribute(0, 1, RL_FLOAT, false, 0, 0);
        gl::rlDisableVertexArray();
    }
    let loc = |name: &str| {
        let c = std::ffi::CString::new(name).expect("uniform names have no NULs");
        // SAFETY: as above; program came from a successful link.
        unsafe { gl::rlGetLocationUniform(program, c.as_ptr()) }
    };
    let loc_mvp = loc("u_mvp");
    let loc_pal = loc("u_pal");
    let extra = extras.iter().map(|n| loc(n)).collect();
    // Upload the palette once. glUniform4fv with the array's base location
    // fills the whole u_pal[N] in one call; the location is not retained
    // (the upload happens at build time and the palette is fixed per
    // session).
    let mut flat = Vec::with_capacity(pal.len() * 4);
    for c in &pal {
        flat.extend_from_slice(c);
    }
    // SAFETY: as above; the program is bound for the uniform set and the
    // default program is restored right after (rlSetUniform requires the
    // program to be in use).
    unsafe {
        gl::rlEnableShader(program);
        gl::rlSetUniform(
            loc_pal,
            flat.as_ptr().cast(),
            RL_UNIFORM_VEC4,
            pal.len() as i32,
        );
        gl::rlEnableShader(gl::rlGetShaderIdDefault());
    }
    Ok(StockState {
        vao,
        program,
        loc_mvp,
        extra,
    })
}

/// Declares a family's lazily-built program slot: one thread-local cache and
/// an `ensure_*` loader, mirroring the POINTS cache above (a program that
/// failed to build once caches the error and reports it every call).
macro_rules! stock_slot {
    ($slot:ident, $ensure:ident, $variant:ident) => {
        thread_local! {
            static $slot: RefCell<Option<Result<StockState, String>>> =
                const { RefCell::new(None) };
        }
        fn $ensure() -> Result<StockState, String> {
            $slot.with(|c| {
                if let Some(cached) = c.borrow().as_ref() {
                    return cached.clone();
                }
                let built = build_batch_program(&Family::$variant);
                *c.borrow_mut() = Some(built.clone());
                built
            })
        }
    };
}

/// Per-family shader assembly and GL topology. One enum keeps the six
/// families' shared structure in one place; the `stock_slot!` slots carry
/// the matching thread-local (the macro reads `Family::$slot`, so slot names
/// and enum variants must stay paired).
#[cfg_attr(not(has_compute), allow(dead_code))]
enum Family {
    /// {x, y, c, a} per entry: a 1x1 quad anchored at the ROUNDED (x, y) —
    /// the pixel draw_pixel fills, not a centered particle quad.
    Pxs,
    /// {x1, y1, x2, y2, c, a}: one GL_LINES segment per entry with rounded
    /// endpoints — the exact primitives raylib's DrawLine submits, so
    /// rasterization (and its 1px diagonal artifacts) match the CPU path.
    Lines,
    /// {x, y, w, h, c, a}: a quad from the rounded top-left over the rounded
    /// size, matching draw_rectangle's [x, x+w) coverage.
    Rects,
    /// {x, y, r, c, a}: a 2r quad centered on the rounded (x, y), fragment
    /// stage discards outside the inscribed disc (the GPU side is a true
    /// disc where raylib's DrawCircle fans a 36-gon — sub-pixel edge
    /// differences are possible, coverage intent is identical).
    Circs,
    /// {x1, y1, x2, y2, x3, y3, c, a}: one GL_TRIANGLES per entry with
    /// rounded verts and the SAME winding fix as gfx.tri_fill (the two verts
    /// swap in the shader so callers pass points in any order).
    Tris,
    /// (x, y) per entry: a textured quad, tinted per CALL through
    /// batch_color (the sspr_batch_buf contract — one source rect, one
    /// tint, many destinations). Source-rect UVs are precomputed Rust-side
    /// with rlgl.rs's batch_uv, so negative source extents flip exactly like
    /// the CPU path.
    Sprs,
}

#[cfg_attr(not(has_compute), allow(dead_code))]
impl Family {
    /// (SSBO row stride, vertices per instance, uniform names resolved into
    /// StockState::extra).
    fn shape(&self) -> (usize, usize, &'static [&'static str]) {
        match self {
            Family::Pxs => (STRIDE_PXS, 6, &[]),
            Family::Lines => (STRIDE_LINES, 2, &[]),
            Family::Rects => (STRIDE_RECTS, 6, &[]),
            Family::Circs => (STRIDE_CIRCS, 6, &[]),
            Family::Tris => (STRIDE_TRIS, 3, &[]),
            Family::Sprs => (
                STRIDE_SPRS,
                6,
                &["u_uv", "u_size", "u_slot", "u_alpha", "u_tex"],
            ),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Family::Pxs => "gfx.gpu_pxs_draw",
            Family::Lines => "gfx.gpu_lines_draw",
            Family::Rects => "gfx.gpu_rects_fill_draw",
            Family::Circs => "gfx.gpu_circs_fill_draw",
            Family::Tris => "gfx.gpu_tris_fill_draw",
            Family::Sprs => "gfx.gpu_sspr_draw",
        }
    }

    fn vs(&self, pal_len: usize) -> String {
        let prelude = batch_vs_prelude(pal_len);
        match self {
            Family::Pxs => format!(
                "{prelude}{QUAD_CORNERS_GLSL}
out vec4 v_color;
void main() {{
    int b = gl_InstanceID * 4;
    vec2 pos = round(vec2(data[b + 0], data[b + 1]));
    v_color = batch_color(int(data[b + 2]), data[b + 3]);
    // 1x1 quad with its TOP-LEFT at the rounded position — draw_pixel's
    // exact coverage (a centered quad would straddle two pixels).
    vec2 world = pos + CORNERS[int(a_vert)];
    gl_Position = u_mvp * vec4(world, 0.0, 1.0);
}}"
            ),
            Family::Lines => format!(
                "{prelude}
out vec4 v_color;
void main() {{
    int b = gl_InstanceID * 6;
    vec2 p1 = round(vec2(data[b + 0], data[b + 1]));
    vec2 p2 = round(vec2(data[b + 2], data[b + 3]));
    v_color = batch_color(int(data[b + 4]), data[b + 5]);
    // GL_LINES, the same primitive DrawLine emits for gfx.line.
    vec2 world = int(a_vert) == 1 ? p2 : p1;
    gl_Position = u_mvp * vec4(world, 0.0, 1.0);
}}"
            ),
            Family::Rects => format!(
                "{prelude}{QUAD_CORNERS_GLSL}
out vec4 v_color;
void main() {{
    int b = gl_InstanceID * 6;
    vec2 pos = round(vec2(data[b + 0], data[b + 1]));
    vec2 size = round(vec2(data[b + 2], data[b + 3]));
    v_color = batch_color(int(data[b + 4]), data[b + 5]);
    vec2 world = pos + CORNERS[int(a_vert)] * size;
    gl_Position = u_mvp * vec4(world, 0.0, 1.0);
}}"
            ),
            Family::Circs => format!(
                "{prelude}{QUAD_CORNERS_GLSL}
out vec4 v_color;
out vec2 v_uv;
void main() {{
    int b = gl_InstanceID * 5;
    vec2 pos = round(vec2(data[b + 0], data[b + 1]));
    float r = data[b + 2];
    v_color = batch_color(int(data[b + 3]), data[b + 4]);
    vec2 c = CORNERS[int(a_vert)];
    v_uv = c;
    vec2 world = pos + (c - 0.5) * (2.0 * r);
    gl_Position = u_mvp * vec4(world, 0.0, 1.0);
}}"
            ),
            Family::Tris => format!(
                "{prelude}
out vec4 v_color;
void main() {{
    int b = gl_InstanceID * 8;
    vec2 p1 = round(vec2(data[b + 0], data[b + 1]));
    vec2 p2 = round(vec2(data[b + 2], data[b + 3]));
    vec2 p3 = round(vec2(data[b + 4], data[b + 5]));
    float slot = data[b + 6];
    float alpha = data[b + 7];
    // shape.rs's winding fix, shader-side: raylib culls back faces, so a
    // triangle whose screen-space cross is positive gets two verts swapped
    // and the caller may pass points in any order.
    float cr = (p2.x - p1.x) * (p3.y - p1.y) - (p3.x - p1.x) * (p2.y - p1.y);
    if (cr > 0.0) {{
        vec2 t = p2;
        p2 = p3;
        p3 = t;
    }}
    v_color = batch_color(int(slot), alpha);
    int vi = int(a_vert);
    vec2 world = vi == 0 ? p1 : (vi == 1 ? p2 : p3);
    gl_Position = u_mvp * vec4(world, 0.0, 1.0);
}}"
            ),
            Family::Sprs => format!(
                "{prelude}{QUAD_CORNERS_GLSL}
uniform vec4 u_uv;   // (u_left, u_right, v_top, v_bottom) — batch_uv's output
uniform vec2 u_size; // destination quad size (dw, dh)
uniform int u_slot;  // tint slot, resolved per CALL like sspr_batch_buf's tint
uniform float u_alpha;
out vec4 v_color;
out vec2 v_uv;
void main() {{
    int b = gl_InstanceID * 2;
    vec2 pos = round(vec2(data[b + 0], data[b + 1]));
    vec2 c = CORNERS[int(a_vert)];
    v_uv = vec2(mix(u_uv.x, u_uv.y, c.x), mix(u_uv.z, u_uv.w, c.y));
    v_color = batch_color(u_slot, u_alpha);
    vec2 world = pos + c * u_size;
    gl_Position = u_mvp * vec4(world, 0.0, 1.0);
}}"
            ),
        }
    }

    fn fs(&self) -> &'static [u8] {
        match self {
            Family::Circs => CIRCLE_FS,
            Family::Sprs => SPRITE_FS,
            _ => PLAIN_FS,
        }
    }
}

#[cfg(has_compute)]
fn build_batch_program(family: &Family) -> Result<StockState, String> {
    let (stride, verts, extras) = family.shape();
    let _ = stride;
    let pal_len = palette_f32().len().min(MAX_PALETTE_SLOTS);
    let vs = family.vs(pal_len.max(1));
    build_stock_program(family.name(), &vs, family.fs(), verts, extras)
}

#[cfg(not(has_compute))]
fn build_batch_program(_family: &Family) -> Result<StockState, String> {
    Err("unreachable: require_compute gates every caller".to_string())
}

stock_slot!(PXS, ensure_pxs, Pxs);
stock_slot!(LINES, ensure_lines, Lines);
stock_slot!(RECTS, ensure_rects, Rects);
stock_slot!(CIRCS, ensure_circs, Circs);
stock_slot!(TRIS, ensure_tris, Tris);
stock_slot!(SPRS, ensure_sprs, Sprs);

/// Shared draw prologue: painter's-order flush, barrier, SSBO at binding 0,
/// VAO, program, MVP. SAFETY: inside a render pass (`with_draw` contract),
/// main thread, live context.
#[cfg(has_compute)]
unsafe fn stock_draw_begin(st: &StockState, ssbo: u32) {
    // SAFETY: caller contract (render pass active, main thread, live
    // context); every call below is a plain rlgl state move.
    unsafe {
        gl::rlDrawRenderBatchActive();
        gpu_barrier();
        gl::rlBindShaderBuffer(ssbo, 0);
        gl::rlEnableVertexArray(st.vao);
        gl::rlEnableShader(st.program);
        gl::rlSetUniformMatrix(
            st.loc_mvp,
            super::vb::matrix_multiply(&gl::rlGetMatrixModelview(), &gl::rlGetMatrixProjection()),
        );
    }
}

/// Shared draw epilogue: the resting state matches what raylib's own draws
/// leave behind (default program rebound, SSBO unbound, VAO unbound).
#[cfg(has_compute)]
unsafe fn stock_draw_end(st: &StockState) {
    let _ = st;
    // SAFETY: caller contract; plain rlgl state moves restoring the resting
    // state raylib's own draws leave behind.
    unsafe {
        gl::rlDisableVertexArray();
        gl::rlBindShaderBuffer(0, 0);
        gl::rlEnableShader(gl::rlGetShaderIdDefault());
    }
}

/// Skips a uniform the driver optimized out (the points draw's tolerance,
/// GPU_NOTES finding 2).
#[cfg(has_compute)]
fn has_loc(loc: i32) -> bool {
    loc >= 0
}

/// Index positions into StockState::extra for the sprite family (see
/// Family::Sprs::shape's extras list).
#[cfg_attr(not(has_compute), allow(dead_code))]
mod sspr_loc {
    pub(super) const UV: usize = 0;
    pub(super) const SIZE: usize = 1;
    pub(super) const SLOT: usize = 2;
    pub(super) const ALPHA: usize = 3;
    pub(super) const TEX: usize = 4;
}

/// The sprite family's per-call uniforms (the sspr_batch_buf trailing args,
/// pre-resolved Rust-side). Geometric families pass the DEFAULT — draw_batch
/// only reads it on the Sprs variant.
#[cfg_attr(not(has_compute), allow(dead_code))]
#[derive(Clone, Copy)]
struct SprArgs {
    /// (u_left, u_right, v_top, v_bottom) — batch_uv's output.
    uv: [f32; 4],
    /// Destination quad size (dw, dh), already abs'd.
    size: [f32; 2],
    /// Tint palette slot.
    slot: i32,
    /// Tint alpha multiplier.
    alpha: f32,
    /// The sheet texture's GL id.
    tex_id: u32,
}

#[cfg_attr(not(has_compute), allow(dead_code))]
impl Default for SprArgs {
    fn default() -> Self {
        Self {
            uv: [0.0; 4],
            size: [0.0; 2],
            slot: 0,
            alpha: 0.0,
            tex_id: 0,
        }
    }
}

#[cfg(has_compute)]
fn draw_batch(family: &Family, st: &StockState, ssbo: u32, count: usize, spr: SprArgs) {
    let (_, verts, _) = family.shape();
    let verts = verts as i32;
    // SAFETY: stock_draw_begin/end carry the contract; the per-family sets
    // between them run with this program bound.
    unsafe {
        stock_draw_begin(st, ssbo);
        if family_matches(family, Family::Sprs) {
            if has_loc(st.extra[sspr_loc::UV]) {
                gl::rlSetUniform(
                    st.extra[sspr_loc::UV],
                    spr.uv.as_ptr().cast(),
                    RL_UNIFORM_VEC4,
                    1,
                );
            }
            if has_loc(st.extra[sspr_loc::SIZE]) {
                gl::rlSetUniform(
                    st.extra[sspr_loc::SIZE],
                    spr.size.as_ptr().cast(),
                    RL_UNIFORM_VEC2,
                    1,
                );
            }
            if has_loc(st.extra[sspr_loc::SLOT]) {
                gl::rlSetUniform(
                    st.extra[sspr_loc::SLOT],
                    std::ptr::from_ref(&spr.slot).cast(),
                    RL_UNIFORM_INT,
                    1,
                );
            }
            if has_loc(st.extra[sspr_loc::ALPHA]) {
                gl::rlSetUniform(
                    st.extra[sspr_loc::ALPHA],
                    std::ptr::from_ref(&spr.alpha).cast(),
                    RL_UNIFORM_FLOAT,
                    1,
                );
            }
            // The sampler reads unit 0; the texture protocol (tracker set,
            // explicit unit-0 bind, tracker reset after) mirrors vb.rs's
            // flush, which is what DrawTexturePro does per texture change.
            if has_loc(st.extra[sspr_loc::TEX]) {
                gl::rlSetUniform(
                    st.extra[sspr_loc::TEX],
                    std::ptr::from_ref(&RL_TEXTURE_UNIT0).cast(),
                    RL_UNIFORM_INT,
                    1,
                );
            }
            gl::rlSetTexture(spr.tex_id);
            gl::rlActiveTextureSlot(0);
            gl::rlEnableTexture(spr.tex_id);
        }
        if family_matches(family, Family::Lines) {
            // One GL_LINES segment per 2-vertex instance — the primitive
            // DrawLine emits. rlDrawVertexArrayInstanced cannot be used
            // here: it hardcodes GL_TRIANGLES, and 2 vertices never form a
            // triangle, so GL rasterizes nothing (the v2.3.0 bug that drew
            // zero lines). The glad symbol is guaranteed Some by the probe
            // (compute_available_raw checks it; every caller passed
            // require_compute), so the None arm is unreachable on a live
            // context.
            if let Some(draw) = gl::glad_glDrawArraysInstanced {
                draw(GL_LINES, 0, verts, count as i32);
            }
        } else {
            gl::rlDrawVertexArrayInstanced(0, verts, count as i32);
        }
        if family_matches(family, Family::Sprs) {
            gl::rlSetTexture(0);
        }
        stock_draw_end(st);
    }
}

/// Compares enum variants without PartialEq on the data-carrying enum (the
/// matcher only needs the variant tag).
#[cfg_attr(not(has_compute), allow(dead_code))]
fn family_matches(a: &Family, b: Family) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(&b)
}

#[cfg(not(has_compute))]
fn draw_batch(_family: &Family, _st: &StockState, _ssbo: u32, _count: usize, _spr: SprArgs) {}

/// Sampler uniform value: texture unit 0 (GL_TEXTURE0 == unit 0).
#[cfg(has_compute)]
const RL_TEXTURE_UNIT0: i32 = 0;

// ---------------------------------------------------------------------------
// Image binding (rlBindImageTexture): compute shaders read/write engine
// textures in place. Bindings persist until explicitly unbound (a
// ping-pong loop binds once and dispatches many times); the dispatch's
// post-barrier orders image writes against later consumers.
// ---------------------------------------------------------------------------

/// Resolves + validates one image-unit binding. GL-free until the final
/// call; every error names the calling Lua function.
fn bind_image(
    fn_name: &str,
    tex_id: u32,
    tex_format: i32,
    unit: f64,
    access: Option<&str>,
    format: Option<&str>,
) -> LuaResult<()> {
    if !unit.is_finite() || unit.fract() != 0.0 || !(0.0..=7.0).contains(&unit) {
        return Err(mlua::Error::external(format!(
            "{fn_name}: unit must be a whole number in 0..=7 \
             (GL 4.3 guarantees 8 image units), got {unit}"
        )));
    }
    let unit = unit as u32;
    let readonly = parse_access(fn_name, access).map_err(mlua::Error::external)?;
    let pf = match format {
        None | Some("auto") => tex_format,
        Some(name) => parse_pixel_format(fn_name, name).map_err(mlua::Error::external)?,
    };
    // SAFETY: main thread, live context (require_compute gate above);
    // rlBindImageTexture maps `pf` through rlGetGlTextureFormats and binds
    // (or unbinds, for id 0).
    #[cfg(has_compute)]
    unsafe {
        gl::rlBindImageTexture(tex_id, unit, pf, readonly);
    }
    #[cfg(not(has_compute))]
    let _ = (tex_id, unit, pf, readonly);
    Ok(())
}

// ---------------------------------------------------------------------------
// Lua surface
// ---------------------------------------------------------------------------

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    let gpu_caps = lua.create_function(|lua_, ()| {
        let caps = probe();
        let tbl = lua_.create_table()?;
        tbl.raw_set("backend", caps.backend)?;
        tbl.raw_set("gl", caps.gl.map(|(maj, min)| format!("{maj}.{min}")))?;
        tbl.raw_set("compute", caps.compute)?;
        // The shader particle pool: desktop GL 3.3+ (see particles.rs for the
        // platform story — every stub target reports false).
        tbl.raw_set("particles", super::particles::available())?;
        if caps.compute {
            tbl.raw_set("compute_invocations", caps.invocations)?;
            let grp = lua_.create_table()?;
            grp.raw_set(1, caps.group[0])?;
            grp.raw_set(2, caps.group[1])?;
            grp.raw_set(3, caps.group[2])?;
            tbl.raw_set("compute_group", grp)?;
        }
        Ok(tbl)
    })?;
    gfx_tbl.set("gpu_caps", wrap(lua, gpu_caps, "gfx.gpu_caps", &[])?)?;

    let compute_load = lua.create_function(|lua_, source: LuaString| {
        require_compute("gfx.compute_load")?;
        let src = source.to_str().map_err(mlua::Error::external)?;
        let program = load_compute_program(src.as_bytes())?;
        let ud = lua_.create_userdata(GpuProgram(Cell::new(program)))?;
        Ok(ud)
    })?;
    gfx_tbl.set(
        "compute_load",
        wrap(lua, compute_load, "gfx.compute_load", &["string"])?,
    )?;

    let compute_unload = lua.create_function(|_, prog: LuaAnyUserData| {
        let p = prog.borrow::<GpuProgram>()?;
        let id = p.take();
        if id != 0 {
            unload_program(id);
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "compute_unload",
        wrap(lua, compute_unload, "gfx.compute_unload", &["userdata"])?,
    )?;

    let compute_uniform = lua.create_function(
        |_, (prog, name, value): (LuaAnyUserData, LuaString, LuaValue)| {
            require_compute("gfx.compute_uniform")?;
            let p = prog.borrow::<GpuProgram>()?;
            let program = p.id();
            if program == 0 {
                return Err(mlua::Error::external(
                    "gfx.compute_uniform: the program has been unloaded",
                ));
            }
            let name = name.to_str().map_err(mlua::Error::external)?;
            let (kind, vals, _count) =
                parse_compute_uniform(&value).map_err(mlua::Error::external)?;
            set_compute_uniform(program, &name, kind, vals).map_err(mlua::Error::external)
        },
    )?;
    gfx_tbl.set(
        "compute_uniform",
        wrap(
            lua,
            compute_uniform,
            "gfx.compute_uniform",
            &["userdata", "string", "any"],
        )?,
    )?;

    let compute_dispatch = lua.create_function(
        |_, (prog, gx, gy, gz, bufs): (LuaAnyUserData, f64, f64, f64, Option<LuaTable>)| {
            require_compute("gfx.compute_dispatch")?;
            let groups = validate_groups("gfx.compute_dispatch", gx, gy, gz)
                .map_err(mlua::Error::external)?;
            let Some((gx, gy, gz)) = groups else {
                return Ok(()); // all-zero dispatch: documented no-op
            };
            let p = prog.borrow::<GpuProgram>()?;
            let program = p.id();
            if program == 0 {
                return Err(mlua::Error::external(
                    "gfx.compute_dispatch: the program has been unloaded",
                ));
            }
            let bufs = match &bufs {
                Some(t) => parse_ssbo_list("gfx.compute_dispatch", t)?,
                None => Vec::new(),
            };
            dispatch_groups(program, &bufs, gx, gy, gz)
        },
    )?;
    gfx_tbl.set(
        "compute_dispatch",
        wrap(
            lua,
            compute_dispatch,
            "gfx.compute_dispatch",
            &["userdata", "number", "number", "number"],
        )?,
    )?;

    let ssbo_create = lua.create_function(
        |lua_, (size, init, usage): (f64, Option<LuaString>, Option<String>)| {
            require_compute("gfx.ssbo_create")?;
            if !size.is_finite() || size < 0.0 {
                return Err(mlua::Error::external(format!(
                    "gfx.ssbo_create: size must be a finite number >= 0, got {size}"
                )));
            }
            if size.fract() != 0.0 {
                return Err(mlua::Error::external(format!(
                    "gfx.ssbo_create: size must be a whole number of bytes, got {size}"
                )));
            }
            if size % 4.0 != 0.0 {
                return Err(mlua::Error::external(format!(
                    "gfx.ssbo_create: size {size} is not a multiple of 4 (std430 float arrays)"
                )));
            }
            let size = size as u32;
            let hint = parse_usage(usage.as_deref()).map_err(mlua::Error::external)?;
            // Raw bytes, not UTF-8: the init blob is packed floats.
            let init_bytes: Option<Vec<u8>> = init.as_ref().map(|s| s.as_bytes().to_vec());
            if let Some(ref bytes) = init_bytes {
                if bytes.len() as u64 > size as u64 {
                    return Err(mlua::Error::external(format!(
                        "gfx.ssbo_create: {} init bytes exceed the {} byte buffer",
                        bytes.len(),
                        size
                    )));
                }
                if bytes.len() % 4 != 0 {
                    return Err(mlua::Error::external(format!(
                        "gfx.ssbo_create: {} init bytes is not a multiple of 4 (pack whole floats)",
                        bytes.len()
                    )));
                }
            }
            let id = create_ssbo(size, init_bytes.as_deref(), hint)?;
            let ud = lua_.create_userdata(Ssbo {
                id: Cell::new(id),
                size,
            })?;
            Ok(ud)
        },
    )?;
    gfx_tbl.set(
        "ssbo_create",
        wrap(
            lua,
            ssbo_create,
            "gfx.ssbo_create",
            &["number", "any", "any"],
        )?,
    )?;

    let ssbo_write =
        lua.create_function(|_, (buf, offset, data): (LuaAnyUserData, f64, LuaString)| {
            require_compute("gfx.ssbo_write")?;
            let s = buf.borrow::<Ssbo>()?;
            let id = s.id();
            if id == 0 {
                return Err(mlua::Error::external(
                    "gfx.ssbo_write: the ssbo has been unloaded",
                ));
            }
            let bytes = data.as_bytes();
            let (off, len) = validate_span("gfx.ssbo_write", s.size(), offset, bytes.len())
                .map_err(mlua::Error::external)?;
            write_ssbo(id, &bytes, off, len)
        })?;
    gfx_tbl.set(
        "ssbo_write",
        wrap(
            lua,
            ssbo_write,
            "gfx.ssbo_write",
            &["userdata", "number", "string"],
        )?,
    )?;

    let ssbo_read = lua.create_function(
        |lua_, (buf, count, offset): (LuaAnyUserData, f64, Option<f64>)| {
            require_compute("gfx.ssbo_read")?;
            let s = buf.borrow::<Ssbo>()?;
            let id = s.id();
            if id == 0 {
                return Err(mlua::Error::external(
                    "gfx.ssbo_read: the ssbo has been unloaded",
                ));
            }
            let count = validate_count("gfx.ssbo_read", count).map_err(mlua::Error::external)?;
            let (off, len) = validate_span(
                "gfx.ssbo_read",
                s.size(),
                offset.unwrap_or(0.0),
                count as usize,
            )
            .map_err(mlua::Error::external)?;
            let out = read_ssbo(id, off, len)?;
            lua_.create_string(&out)
        },
    )?;
    gfx_tbl.set(
        "ssbo_read",
        wrap(
            lua,
            ssbo_read,
            "gfx.ssbo_read",
            &["userdata", "number", "any"],
        )?,
    )?;

    let ssbo_copy = lua.create_function(
        |_,
         (src, dst, count, src_off, dst_off): (
            LuaAnyUserData,
            LuaAnyUserData,
            f64,
            Option<f64>,
            Option<f64>,
        )| {
            require_compute("gfx.ssbo_copy")?;
            let src = src.borrow::<Ssbo>()?;
            let dst = dst.borrow::<Ssbo>()?;
            let (src_id, dst_id) = (src.id(), dst.id());
            if src_id == 0 || dst_id == 0 {
                return Err(mlua::Error::external(
                    "gfx.ssbo_copy: an ssbo has been unloaded",
                ));
            }
            let count = validate_count("gfx.ssbo_copy", count).map_err(mlua::Error::external)?;
            let src_off = validate_span(
                "gfx.ssbo_copy",
                src.size(),
                src_off.unwrap_or(0.0),
                count as usize,
            )
            .map_err(mlua::Error::external)?;
            let dst_off = validate_span(
                "gfx.ssbo_copy",
                dst.size(),
                dst_off.unwrap_or(0.0),
                count as usize,
            )
            .map_err(mlua::Error::external)?;
            copy_ssbo(src_id, dst_id, src_off.0, dst_off.0, count)
        },
    )?;
    gfx_tbl.set(
        "ssbo_copy",
        wrap(
            lua,
            ssbo_copy,
            "gfx.ssbo_copy",
            &["userdata", "userdata", "number"],
        )?,
    )?;

    let ssbo_size = lua.create_function(|_, buf: LuaAnyUserData| {
        let s = buf.borrow::<Ssbo>()?;
        Ok(s.size())
    })?;
    gfx_tbl.set(
        "ssbo_size",
        wrap(lua, ssbo_size, "gfx.ssbo_size", &["userdata"])?,
    )?;

    let ssbo_unload = lua.create_function(|_, buf: LuaAnyUserData| {
        let s = buf.borrow::<Ssbo>()?;
        let id = s.take();
        if id != 0 {
            unload_ssbo(id);
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "ssbo_unload",
        wrap(lua, ssbo_unload, "gfx.ssbo_unload", &["userdata"])?,
    )?;

    let gpu_points_draw = lua.create_function(
        |_, (buf, count, size, mode): (LuaAnyUserData, f64, f64, Option<i64>)| {
            require_compute("gfx.gpu_points_draw")?;
            if !count.is_finite() || count < 0.0 {
                return Err(mlua::Error::external(format!(
                    "gfx.gpu_points_draw: count must be a finite number >= 0, got {count}"
                )));
            }
            if !size.is_finite() || !(0.0..=1e9).contains(&size) {
                return Err(mlua::Error::external(format!(
                    "gfx.gpu_points_draw: size must be a finite number in 0..1e9, got {size}"
                )));
            }
            if size == 0.0 {
                return Ok(()); // degenerate quads draw nothing; skip the work
            }
            let mode = mode.unwrap_or(0);
            if !(0..=1).contains(&mode) {
                return Err(mlua::Error::external(format!(
                    "gfx.gpu_points_draw: mode must be 0 (square) or 1 (circle), got {mode}"
                )));
            }
            let s = buf.borrow::<Ssbo>()?;
            let id = s.id();
            if id == 0 {
                return Err(mlua::Error::external(
                    "gfx.gpu_points_draw: the ssbo has been unloaded",
                ));
            }
            // The draw reads 6 floats per particle; the buffer only needs to
            // be large enough for the drawn prefix, so a 100k-capacity buffer
            // can draw 1k particles without erroring.
            let floats_needed = (count as usize) * 6;
            if floats_needed > s.size() as usize / 4 {
                return Err(mlua::Error::external(format!(
                    "gfx.gpu_points_draw: {count} particles need {} bytes (6 floats each) \
                     but the buffer holds {}",
                    floats_needed * 4,
                    s.size()
                )));
            }
            let verts = count as usize * 6;
            if verts > i32::MAX as usize {
                return Err(mlua::Error::external(format!(
                    "gfx.gpu_points_draw: {count} particles exceed the draw-call vertex limit"
                )));
            }
            let points = ensure_points_program().map_err(mlua::Error::external)?;
            with_draw(|_| {
                draw_points(&points, id, verts as i32, size as f32, mode as i32);
            })
        },
    )?;
    gfx_tbl.set(
        "gpu_points_draw",
        wrap(
            lua,
            gpu_points_draw,
            "gfx.gpu_points_draw",
            &["userdata", "number", "number"],
        )?,
    )?;

    // ---- stock batch draw family -------------------------------------------
    // One closure shape per topology; the sprite family additionally pulls
    // the sheet texture + batch_uv (the sspr_batch_buf contract, minus
    // rotation — the GPU sprite batch is the homogeneous rotation-0 field).
    // v2.1: the first argument accepts either the SSBO form (the game fills
    // GL storage itself) or a `gfx.buffer` userdata (the engine stages the
    // buffer's floats into its own rotating SSBO) — the latter lets a game
    // keep exactly one fill buffer per kind for the session.
    macro_rules! batch_draw {
        ($key:literal, $fname:literal, $variant:ident, $ensure:ident, $stride:expr, $verts:expr) => {{
            let f = lua.create_function(|_, (src, count): (LuaAnyUserData, f64)| {
                require_compute($fname)?;
                if let Ok(s) = src.borrow::<Ssbo>() {
                    let id = s.id();
                    if id == 0 {
                        return Err(mlua::Error::external(format!(
                            "{}: the ssbo has been unloaded",
                            $fname
                        )));
                    }
                    let n = validate_batch_count($fname, count, $stride, $verts, s.size())
                        .map_err(mlua::Error::external)?;
                    if n == 0 {
                        return Ok(()); // nothing to draw; skip the program build too
                    }
                    let st = $ensure().map_err(mlua::Error::external)?;
                    return with_draw(|_| {
                        draw_batch(&Family::$variant, &st, id, n, SprArgs::default());
                    });
                }
                // gfx.buffer staging form: copy the buffer's floats into an
                // engine-owned slot and draw from it — inside the validated
                // borrow, so no transient copy is needed. Capacity is
                // validated before any draw so a bad call errors without
                // touching the render pass.
                let n = validate_batch_count($fname, count, $stride, $verts, u32::MAX)
                    .map_err(mlua::Error::external)?;
                if n == 0 {
                    return Ok(()); // nothing to draw; skip the program build too
                }
                super::buffer::with_floats(&src, (n * $stride) as f64, $fname, |data| {
                    let id = staging_take(f32_bytes(&data[..n * $stride]))?;
                    let st = $ensure().map_err(mlua::Error::external)?;
                    with_draw(|_| {
                        draw_batch(&Family::$variant, &st, id, n, SprArgs::default());
                    })
                })
            })?;
            gfx_tbl.set($key, wrap(lua, f, $fname, &["userdata", "number"])?)?;
        }};
    }
    batch_draw!(
        "gpu_pxs_draw",
        "gfx.gpu_pxs_draw",
        Pxs,
        ensure_pxs,
        STRIDE_PXS,
        6
    );
    batch_draw!(
        "gpu_lines_draw",
        "gfx.gpu_lines_draw",
        Lines,
        ensure_lines,
        STRIDE_LINES,
        2
    );
    batch_draw!(
        "gpu_rects_fill_draw",
        "gfx.gpu_rects_fill_draw",
        Rects,
        ensure_rects,
        STRIDE_RECTS,
        6
    );
    batch_draw!(
        "gpu_circs_fill_draw",
        "gfx.gpu_circs_fill_draw",
        Circs,
        ensure_circs,
        STRIDE_CIRCS,
        6
    );
    batch_draw!(
        "gpu_tris_fill_draw",
        "gfx.gpu_tris_fill_draw",
        Tris,
        ensure_tris,
        STRIDE_TRIS,
        3
    );

    let spr_rc = Rc::clone(ctx.sprites);
    let gpu_sspr_draw = lua.create_function(
        move |_,
              (buf, count, sx, sy, sw, sh, dw, dh, flip_x, flip_y, tint_idx, alpha): (
            LuaAnyUserData,
            f64,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            bool,
            bool,
            i32,
            f32,
        )| {
            require_compute("gfx.gpu_sspr_draw")?;
            // v2.1: SSBO form (game fills GL storage) or gfx.buffer staging
            // form (engine copies the buffer's floats into its own slot).
            let (id, n) = if let Ok(s) = buf.borrow::<Ssbo>() {
                let id = s.id();
                if id == 0 {
                    return Err(mlua::Error::external(
                        "gfx.gpu_sspr_draw: the ssbo has been unloaded",
                    ));
                }
                let n = validate_batch_count("gfx.gpu_sspr_draw", count, STRIDE_SPRS, 6, s.size())
                    .map_err(mlua::Error::external)?;
                (id, n)
            } else {
                let n = validate_batch_count("gfx.gpu_sspr_draw", count, STRIDE_SPRS, 6, u32::MAX)
                    .map_err(mlua::Error::external)?;
                if n == 0 {
                    return Ok(());
                }
                let mut id = 0;
                super::buffer::with_floats(
                    &buf,
                    (n * STRIDE_SPRS) as f64,
                    "gfx.gpu_sspr_draw",
                    |data| {
                        id = staging_take(f32_bytes(&data[..n * STRIDE_SPRS]))?;
                        Ok(())
                    },
                )?;
                (id, n)
            };
            if n == 0 {
                return Ok(());
            }
            // Missing sheet is a silent no-op, exactly like sspr_batch_buf's
            // empty branch (an asset state, not an API misuse).
            let (tex_id, uv) = {
                let sprites = spr_rc.borrow();
                match sprites.texture() {
                    None => return Ok(()),
                    Some(tex) => (
                        tex.id,
                        super::rlgl::batch_uv(
                            tex.width as f32,
                            tex.height as f32,
                            sx,
                            sy,
                            if flip_x { -sw } else { sw },
                            if flip_y { -sh } else { sh },
                        ),
                    ),
                }
            };
            let st = ensure_sprs().map_err(mlua::Error::external)?;
            with_draw(|_| {
                draw_batch(
                    &Family::Sprs,
                    &st,
                    id,
                    n,
                    SprArgs {
                        uv: [uv.0, uv.1, uv.2, uv.3],
                        size: [dw.abs(), dh.abs()],
                        slot: tint_idx,
                        alpha,
                        tex_id,
                    },
                );
            })
        },
    )?;
    gfx_tbl.set(
        "gpu_sspr_draw",
        wrap(
            lua,
            gpu_sspr_draw,
            "gfx.gpu_sspr_draw",
            &[
                "userdata", "number", "number", "number", "number", "number", "number", "number",
                "boolean", "boolean", "number", "number",
            ],
        )?,
    )?;

    // ---- image binding (rlBindImageTexture) ---------------------------------
    let spr_rc = Rc::clone(ctx.sprites);
    let sheet_bind = lua.create_function(
        move |_, (unit, access, format): (f64, Option<String>, Option<String>)| {
            require_compute("gfx.sheet_bind")?;
            let sprites = spr_rc.borrow();
            let tex = sprites.texture().ok_or_else(|| {
                mlua::Error::external("gfx.sheet_bind: the sprite sheet is not loaded")
            })?;
            bind_image(
                "gfx.sheet_bind",
                tex.id,
                tex.format,
                unit,
                access.as_deref(),
                format.as_deref(),
            )
        },
    )?;
    gfx_tbl.set(
        "sheet_bind",
        wrap(lua, sheet_bind, "gfx.sheet_bind", &["number", "any", "any"])?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let image_bind = lua.create_function(
        move |_, (name, unit, access, format): (LuaString, f64, Option<String>, Option<String>)| {
            require_compute("gfx.image_bind")?;
            let name = name.to_string_lossy();
            let images = img_rc.borrow();
            let tex = &images
                .get(&name)
                .ok_or_else(|| {
                    mlua::Error::external(format!(
                        "gfx.image_bind: no image named \"{name}\" (gfx.img silently \
                         skips a missing image; a bind cannot — it would leave the \
                         unit stale)"
                    ))
                })?
                .texture;
            bind_image(
                "gfx.image_bind",
                tex.id,
                tex.format,
                unit,
                access.as_deref(),
                format.as_deref(),
            )
        },
    )?;
    gfx_tbl.set(
        "image_bind",
        wrap(
            lua,
            image_bind,
            "gfx.image_bind",
            &["string", "number", "any", "any"],
        )?,
    )?;

    let image_unbind = lua.create_function(|_, unit: f64| {
        require_compute("gfx.image_unbind")?;
        // Texture id 0 unbinds the unit; the format/access args only need to
        // parse (the GL call ignores them for id 0).
        bind_image("gfx.image_unbind", 0, PF_R8G8B8A8, unit, Some("read"), None)
    })?;
    gfx_tbl.set(
        "image_unbind",
        wrap(lua, image_unbind, "gfx.image_unbind", &["number"])?,
    )?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests — pure validation layers only (no GL context in `cargo test`)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::{
        STRIDE_CIRCS, STRIDE_LINES, STRIDE_PXS, STRIDE_RECTS, STRIDE_SPRS, STRIDE_TRIS,
        palette_f32, parse_access, parse_compute_uniform, parse_pixel_format, parse_usage,
        validate_batch_count, validate_count, validate_groups, validate_span,
    };
    use mlua::prelude::*;

    /// The uniform value grammar matches the post-process shader_uniform:
    /// number → float, 2/3/4-table → vec2/3/4, everything else errors.
    #[test]
    fn uniform_parsing() {
        let lua = unsafe { Lua::unsafe_new() };
        let (kind, vals, n) = parse_compute_uniform(&LuaValue::Number(1.25)).unwrap();
        assert_eq!((kind, n), (super::RL_UNIFORM_FLOAT, 1));
        assert_eq!(vals[0], 1.25);
        // Lua 5.5 integer literals arrive as Value::Integer, not Number.
        let (kind, vals, n) = parse_compute_uniform(&LuaValue::Integer(4000000)).unwrap();
        assert_eq!((kind, n), (super::RL_UNIFORM_FLOAT, 1));
        assert_eq!(vals[0], 4000000.0);
        let t = lua.create_table().unwrap();
        t.raw_set(1, 1.0).unwrap();
        t.raw_set(2, 2.0).unwrap();
        t.raw_set(3, 3.0).unwrap();
        let (kind, vals, n) = parse_compute_uniform(&LuaValue::Table(t)).unwrap();
        assert_eq!((kind, n), (super::RL_UNIFORM_VEC3, 1));
        assert_eq!(&vals[..3], &[1.0, 2.0, 3.0]);
        // 1-length and 5-length tables error.
        let t = lua.create_table().unwrap();
        t.raw_set(1, 1.0).unwrap();
        let err = parse_compute_uniform(&LuaValue::Table(t)).unwrap_err();
        assert!(err.contains("2, 3, or 4"), "{err}");
        // Non-numeric.
        let err = parse_compute_uniform(&LuaValue::Boolean(true)).unwrap_err();
        assert!(err.contains("number or a 2/3/4"), "{err}");
        // Non-finite.
        let err = parse_compute_uniform(&LuaValue::Number(f64::NAN)).unwrap_err();
        assert!(err.contains("finite"), "{err}");
    }

    /// Group counts: whole non-negative triples pass, all-zero is the
    /// documented no-op (None), fractional/negative/non-finite error.
    #[test]
    fn group_validation() {
        let ok = validate_groups("t", 4.0, 1.0, 1.0).unwrap();
        assert_eq!(ok, Some((4, 1, 1)));
        assert_eq!(validate_groups("t", 0.0, 0.0, 0.0).unwrap(), None);
        assert_eq!(
            validate_groups("t", 0.0, 2.0, 0.0).unwrap(),
            Some((0, 2, 0))
        );
        // Fractional.
        let err = validate_groups("t", 1.5, 1.0, 1.0).unwrap_err();
        assert!(err.contains("whole number"), "{err}");
        // Negative.
        let err = validate_groups("t", -1.0, 1.0, 1.0).unwrap_err();
        assert!(err.contains(">= 0"), "{err}");
        // Non-finite.
        let err = validate_groups("t", f64::NAN, 1.0, 1.0).unwrap_err();
        assert!(err.contains("finite"), "{err}");
        // Overflow.
        let err = validate_groups("t", 1e10, 1.0, 1.0).unwrap_err();
        assert!(err.contains("u32 range"), "{err}");
    }

    /// Usage strings map to the GL enum family rlgl's SSBO default uses; an
    /// unknown string errors with the accepted values named.
    #[test]
    fn usage_parsing() {
        assert_eq!(parse_usage(None).unwrap(), super::USAGE_DYNAMIC);
        assert_eq!(parse_usage(Some("stream")).unwrap(), super::USAGE_STREAM);
        assert_eq!(parse_usage(Some("dynamic")).unwrap(), super::USAGE_DYNAMIC);
        assert_eq!(parse_usage(Some("static")).unwrap(), super::USAGE_STATIC);
        let err = parse_usage(Some("pinned")).unwrap_err();
        assert!(err.contains("gfx.ssbo_create"), "{err}");
        assert!(err.contains("stream"), "{err}");
    }

    /// Byte spans: 4-byte alignment on both offset and length, bounds checked
    /// against the buffer size, precise errors.
    #[test]
    fn span_validation() {
        // In-bounds aligned span passes.
        let (off, len) = validate_span("t", 2400, 48.0, 96).unwrap();
        assert_eq!((off, len), (48, 96));
        // Offset at the very end with zero length is valid.
        let (off, len) = validate_span("t", 2400, 2400.0, 0).unwrap();
        assert_eq!((off, len), (2400, 0));
        // Unaligned offset.
        let err = validate_span("t", 2400, 2.0, 8).unwrap_err();
        assert!(err.contains("4-byte aligned"), "{err}");
        // Unaligned length.
        let err = validate_span("t", 2400, 0.0, 6).unwrap_err();
        assert!(err.contains("multiple of 4"), "{err}");
        // Past the end.
        let err = validate_span("t", 2400, 2304.0, 128).unwrap_err();
        assert!(err.contains("exceeds the buffer size"), "{err}");
        // Fractional offset.
        let err = validate_span("t", 2400, 4.5, 8).unwrap_err();
        assert!(err.contains("whole number"), "{err}");
        // Negative offset.
        let err = validate_span("t", 2400, -4.0, 8).unwrap_err();
        assert!(err.contains(">= 0"), "{err}");
        // Non-finite offset.
        let err = validate_span("t", 2400, f64::INFINITY, 8).unwrap_err();
        assert!(err.contains("finite"), "{err}");
    }

    /// Byte counts (read/copy sizes): whole, non-negative, 4-aligned.
    #[test]
    fn count_validation() {
        assert_eq!(validate_count("t", 24.0).unwrap(), 24);
        assert_eq!(validate_count("t", 0.0).unwrap(), 0);
        let err = validate_count("t", 25.0).unwrap_err();
        assert!(err.contains("multiple of 4"), "{err}");
        let err = validate_count("t", -1.0).unwrap_err();
        assert!(err.contains(">= 0"), "{err}");
        let err = validate_count("t", 1e11).unwrap_err();
        assert!(err.contains("u32 byte range"), "{err}");
    }

    /// Batch entry counts: whole non-negative counts inside the buffer and
    /// instance limit pass; fractional/negative/non-finite error; the byte
    /// math multiplies the family stride; zero passes (the documented
    /// skip-the-draw no-op).
    #[test]
    fn batch_count_validation() {
        // 100 pxs entries into a 4-float-per-entry buffer of 1600 bytes.
        assert_eq!(
            validate_batch_count("t", 100.0, STRIDE_PXS, 6, 1600).unwrap(),
            100
        );
        // Zero is valid (no-op).
        assert_eq!(
            validate_batch_count("t", 0.0, STRIDE_PXS, 6, 1600).unwrap(),
            0
        );
        // A prefix of a bigger buffer draws fine.
        assert_eq!(
            validate_batch_count("t", 10.0, STRIDE_TRIS, 3, 1600).unwrap(),
            10
        );
        // Fractional.
        let err = validate_batch_count("t", 1.5, STRIDE_PXS, 6, 1600).unwrap_err();
        assert!(err.contains("whole number"), "{err}");
        // Negative.
        let err = validate_batch_count("t", -2.0, STRIDE_PXS, 6, 1600).unwrap_err();
        assert!(err.contains(">= 0"), "{err}");
        // Non-finite.
        let err = validate_batch_count("t", f64::NAN, STRIDE_PXS, 6, 1600).unwrap_err();
        assert!(err.contains("finite"), "{err}");
        // Over the buffer: 100 lines need 6*100*4 = 2400 bytes > 1600.
        let err = validate_batch_count("t", 100.0, STRIDE_LINES, 2, 1600).unwrap_err();
        assert!(err.contains("6 floats each"), "{err}");
        assert!(err.contains("but the buffer holds 1600"), "{err}");
        // Instance limit: 400M sprite positions fit a max-size SSBO
        // (400M * 2 * 4 bytes <= u32::MAX) but their 6-vert quads exceed the
        // i32 instance math.
        let err = validate_batch_count("t", 4e8, STRIDE_SPRS, 6, u32::MAX).unwrap_err();
        assert!(err.contains("instance limit"), "{err}");
    }

    /// Image access strings: "read" and "read_write" pass, nil defaults to
    /// read, anything else errors naming the caller.
    #[test]
    fn access_parsing() {
        assert!(parse_access("gfx.image_bind", None).unwrap());
        assert!(parse_access("gfx.image_bind", Some("read")).unwrap());
        assert!(!parse_access("gfx.sheet_bind", Some("read_write")).unwrap());
        let err = parse_access("gfx.sheet_bind", Some("write")).unwrap_err();
        assert!(err.contains("gfx.sheet_bind"), "{err}");
        assert!(err.contains("read_write"), "{err}");
    }

    /// Image format strings: the uncompressed raylib PixelFormat names map to
    /// their enum values; compressed/unknown names error with the accepted
    /// list named.
    #[test]
    fn pixel_format_parsing() {
        assert_eq!(
            parse_pixel_format("t", "r8g8b8a8").unwrap(),
            super::PF_R8G8B8A8
        );
        assert_eq!(
            parse_pixel_format("t", "grayscale").unwrap(),
            super::PF_GRAYSCALE
        );
        assert_eq!(parse_pixel_format("t", "r32").unwrap(), super::PF_R32);
        let err = parse_pixel_format("t", "dxt5").unwrap_err();
        assert!(err.contains("auto"), "{err}");
        assert!(err.contains("r16g16b16a16"), "{err}");
    }

    /// The SSBO row strides are the Lua batch entries flattened: one float
    /// per field, in the documented field order. Locked so the shader code
    /// (which indexes rows by these strides) cannot drift from the docs.
    #[test]
    fn stride_contract() {
        // pxs {x, y, c, a}
        assert_eq!(STRIDE_PXS, 4);
        // lines {x1, y1, x2, y2, c, a}
        assert_eq!(STRIDE_LINES, 6);
        // rects_fill {x, y, w, h, c, a}
        assert_eq!(STRIDE_RECTS, 6);
        // circs_fill {x, y, r, c, a}
        assert_eq!(STRIDE_CIRCS, 5);
        // tris_fill {x1, y1, x2, y2, x3, y3, c, a}
        assert_eq!(STRIDE_TRIS, 8);
        // sspr (x, y)
        assert_eq!(STRIDE_SPRS, 2);
    }

    /// The palette snapshot normalizes the ACTIVE palette's slots 1..=len to
    /// 0..1 RGBA (default: the 16-color Pico-8 palette; slot 1 is black).
    #[test]
    fn palette_snapshot() {
        let pal = palette_f32();
        assert_eq!(pal.len(), 16);
        assert_eq!(pal[0], [0.0, 0.0, 0.0, 1.0]);
        // Slot 8 is the Pico-8 "WHITE" (255, 241, 232) — true white lives in
        // slot 0, which the shader resolves itself, not via this array.
        assert_eq!(pal[7], [1.0, 241.0 / 255.0, 232.0 / 255.0, 1.0]);
    }
}
