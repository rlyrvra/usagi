//! core/api/gfx/gpu.rs (v1.0)
//!
//! The GPU compute surface: `gfx.gpu_caps`, the compute-shader API
//! (`gfx.compute_load` / `gfx.compute_unload` / `gfx.compute_dispatch`), the
//! shader-storage-buffer API (`gfx.ssbo_create` / `ssbo_write` / `ssbo_read`
//! / `ssbo_copy` / `ssbo_size` / `ssbo_unload`) and `gfx.gpu_points_draw` —
//! the one-draw-call point batch the compute output lands in.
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
//! - Draw order is painter's order: `gpu_points_draw` flushes raylib's
//!   pending batch before its own draw, exactly like the vb.rs batch path.
//! - Barriers sit between every compute write and its later consumers:
//!   dispatches barrier before reading, `ssbo_read` barriers before the
//!   readback, and `gpu_points_draw` barriers before the draw. Games never
//!   issue barriers from Lua.
//! - At most 8 SSBOs bind per dispatch (GL 4.3 guarantees
//!   `GL_MAX_SHADER_STORAGE_BUFFER_BINDINGS >= 8`).

use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use mlua::prelude::*;
use std::cell::{Cell, RefCell};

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
        pub(super) static glad_glGetIntegerv:
            Option<unsafe extern "C" fn(pname: i32, data: *mut i32)>;
        pub(super) static glad_glGetIntegeri_v:
            Option<unsafe extern "C" fn(pname: u32, index: u32, data: *mut i32)>;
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

#[cfg(has_compute)]
mod consts {
    /// `GL_COMPUTE_SHADER` == rlgl's `RL_COMPUTE_SHADER`.
    pub(super) const GL_COMPUTE_SHADER: i32 = 0x91B9;
    /// `RL_SHADER_UNIFORM_INT` — only the desktop uniform setter reads it.
    pub(super) const RL_UNIFORM_INT: i32 = 4;
    /// `RL_FLOAT` — the corner attribute's component type.
    pub(super) const RL_FLOAT: i32 = 0x1406;
    /// `GL_SHADER_STORAGE_BARRIER_BIT` — orders compute SSBO writes against
    /// later SSBO reads/draws.
    pub(super) const GL_SHADER_STORAGE_BARRIER_BIT: u32 = 0x2000;
    /// `GL_MAX_COMPUTE_WORK_GROUP_SIZE` / `..._INVOCATIONS` / version queries.
    pub(super) const GL_MAX_COMPUTE_WORK_GROUP_SIZE: u32 = 0x91BF;
    pub(super) const GL_MAX_COMPUTE_WORK_GROUP_INVOCATIONS: i32 = 0x90EB;
    pub(super) const GL_MAJOR_VERSION: i32 = 0x821B;
    pub(super) const GL_MINOR_VERSION: i32 = 0x821C;
}
#[cfg(has_compute)]
use consts::{
    GL_COMPUTE_SHADER, GL_MAJOR_VERSION, GL_MAX_COMPUTE_WORK_GROUP_INVOCATIONS,
    GL_MAX_COMPUTE_WORK_GROUP_SIZE, GL_MINOR_VERSION, GL_SHADER_STORAGE_BARRIER_BIT, RL_FLOAT,
    RL_UNIFORM_INT,
};

// ---------------------------------------------------------------------------
// Capability probe
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug)]
struct Caps {
    backend: &'static str,
    /// `(major, minor)` when the context reports one; None where the
    /// compile-time backend makes the query pointless (ES2/web stubs).
    gl: Option<(i32, i32)>,
    compute: bool,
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

fn probe() -> Caps {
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
/// from dispatching into nothing).
#[cfg(has_compute)]
fn compute_available_raw() -> bool {
    // SAFETY: reading a C-exported data symbol; valid for the process
    // lifetime (the statically linked raylib defines it).
    unsafe { gl::glad_glDispatchCompute.is_some() }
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

/// The storage barrier, issued between a compute write and any later
/// consumer. Only referenced from the has_compute GL bodies.
#[cfg(has_compute)]
fn storage_barrier() {
    // SAFETY: main thread with a live context; loaded on GL 4.3.
    unsafe {
        if let Some(barrier) = gl::glad_glMemoryBarrier {
            barrier(GL_SHADER_STORAGE_BARRIER_BIT);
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
        gl::rlSetUniform(loc, vals.as_ptr().cast(), kind, 1);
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

#[cfg(has_compute)]
fn read_ssbo(id: u32, offset: u32, len: u32) -> LuaResult<Vec<u8>> {
    let mut out = vec![0u8; len as usize];
    // SAFETY: main thread, live context; span validated. The barrier orders
    // this read after any compute write this frame.
    unsafe {
        storage_barrier();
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
    unsafe {
        gl::rlEnableShader(program);
        for b in bufs {
            gl::rlBindShaderBuffer(b.id, b.binding);
        }
        // Orders the PREVIOUS compute's writes against this dispatch's reads
        // (the write-after-read hazard the GL spec requires the app to order).
        storage_barrier();
        gl::rlComputeShaderDispatch(gx, gy, gz);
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
        storage_barrier();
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
// Lua surface
// ---------------------------------------------------------------------------

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable) -> LuaResult<()> {
    let gpu_caps = lua.create_function(|lua_, ()| {
        let caps = probe();
        let tbl = lua_.create_table()?;
        tbl.raw_set("backend", caps.backend)?;
        tbl.raw_set("gl", caps.gl.map(|(maj, min)| format!("{maj}.{min}")))?;
        tbl.raw_set("compute", caps.compute)?;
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
            if !size.is_finite() || size < 0.0 || size > 1e9 {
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

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests — pure validation layers only (no GL context in `cargo test`)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::{
        parse_compute_uniform, parse_usage, validate_count, validate_groups, validate_span,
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
}
