//! core/api/gfx/particles.rs (v2.0)
//!
//! The shader particle pool: `gfx.gpu_part_init` / `gpu_part_spawn` /
//! `gpu_part_count` / `gpu_part_clear` / `gpu_part_draw` /
//! `gpu_part_attractor` / `gpu_part_attractor_set` /
//! `gpu_part_attractor_remove` / `gpu_part_attractor_clear` /
//! `gpu_part_time_scale` / `gpu_part_free`, plus a
//! `gfx.gpu_caps().particles` flag. v2.0 (the expansion proposal): MULTIPLE
//! POOLS (init returns a handle; every other call takes a trailing optional
//! handle, defaulting to the pool init'd last), per-pool ADDITIVE BLEND
//! and TIME SCALE (pause = 0, slow-mo = 0.5), id-stable MOVABLE ATTRACTORS
//! (set/remove), and the SPAWN HELPERS (count, angle/spread cones, speed
//! and life RANGES, delay) so a burst is one call. Turbulence rides the
//! per-particle kin record (v2 layout below). Sprite particles and 4-stop
//! color gradients are DESIGNED, not built - docs/0110-gpu-part-expansion.md
//! carries both designs plus the Android compute plan. A spawn-and-forget particle system whose
//! simulation runs in the VERTEX SHADER, so every desktop GL 3.3+ context
//! gets GPU particles — including macOS (GL 3.3) — with zero per-frame CPU
//! work after spawn and no compute requirement.
//!
//! How it works:
//! - One persistent VBO holds per-particle kinematics as instance attributes
//!   (one particle per instance, divisor 1; a static corner-index attribute
//!   with divisor 0 feeds the quad expansion — the same construction the
//!   stock batch family uses, minus the SSBO). `gpu_part_spawn` writes the
//!   attribute slice for the new slots; nothing else touches the CPU path
//!   again.
//! - The vertex shader integrates each particle in CLOSED FORM from spawn
//!   state: position = x0 + v0*delay(drag,t) + a*..., with linear drag
//!   solved analytically (k > 0: v(t) = v0*e^-kt + (a/k)(1-e^-kt),
//!   x(t) = x0 + v0*(1-e^-kt)/k + (a/k)*(t - (1-e^-kt)/k); k = 0 collapses
//!   to the usual x0 + v0*t + a*t²/2). Size, rotation, color (two palette
//!   slots mixed over life) and alpha all lerp on the same normalized age.
//!   A particle past its life collapses to an off-screen degenerate, so the
//!   draw never needs per-frame bookkeeping.
//! - `gpu_part_draw` issues ONE instanced draw call for the whole pool
//!   (cost scales with the pool cap, not the alive count — dead slots are
//!   degenerate). Draw is explicit so games keep painter's-order control:
//!   call it where dandelion-style layering wants the particles.
//! - GL 4.3 targets (has_compute) get the compute enhancement: up to 8
//!   attractor force fields, integrated per frame by a compute shader into
//!   a per-particle displacement SSBO (dx, dy, dvx, dvy) that the draw's
//!   vertex shader adds on top of the closed-form base. Attractors are an
//!   ADDITIVE displacement — position-dependent forces cannot be baked into
//!   closed form, so the base kinematics ignore the force's reaction (the
//!   same additivity dandelion's mx/my motion chunks have over dx/dy).
//!   The dispatch runs inside `gpu_part_draw` only when attractors are
//!   active; with none set, the GL 4.3 path behaves exactly like the GL 3.3
//!   path.
//!
//! Platform story (mirrors gpu.rs's, minus compute):
//! - Desktop Windows/Linux (GL 4.3 by default via the sola fork) and macOS
//!   (GL 3.3) compile the real pool. `has_compute` targets additionally get
//!   the attractor layer. The same Lua surface compiles on Android/web/the
//!   `gles` build against stubs: every call raises a catchable Lua error
//!   naming the backend and `gfx.gpu_caps().particles` is false, so a game
//!   degrades instead of crashing (the identical contract the compute
//!   surface uses). Bodies are cfg-split per function so stub targets never
//!   reference a desktop GL entry point.
//! - The GL 3.3 floor means `#version 330 core` shaders, `gl_InstanceID`
//!   for per-instance reads, and dynamic uniform-array indexing — all core
//!   at 3.3. No SSBOs, no compute, no GL 4.x features on the base path.
//! - Shader time is the engine clock (the `usagi.elapsed` source), passed
//!   as one `u_time` uniform per draw. Births are clock stamps taken at
//!   spawn, so particles freeze exactly when the engine clock freezes and
//!   stay consistent with `usagi.elapsed` in Lua.
//!
//! Shapes: "square" (filled, rotates), "disc" (filled circle), "ring"
//! (outline stroke, `ring_w` px wide), "spark" (quad stretched along the
//! current velocity with a soft core). Colors are palette slots resolved
//! through the ACTIVE palette exactly like `gfx.px` (slot 0 true white,
//! out-of-range magenta), with per-particle from/to slots mixed over life —
//! the same palette contract the stock batch family bakes into its programs.
//!
//! Invariants (shared with gpu.rs — see its header for the full list):
//! - All GL paths run on the main thread inside the frame's render pass
//!   (`with_draw` contract); the resting state after `gpu_part_draw` matches
//!   what raylib's own draws leave behind (default shader rebound, VAO and
//!   SSBO bindings cleared).
//! - Painter's order: the draw flushes raylib's pending batch first, like
//!   every other engine GPU draw.
//! - Barriers sit between the attractor dispatch and both of its consumers
//!   (the draw that reads the displacement, and the next dispatch that
//!   overwrites it) — games never issue barriers from Lua.
//! - The pool lives in a thread-local like the stock programs; re-init
//!   unloads the previous pool's GL objects explicitly (Drop), errors cache
//!   nothing across a successful rebuild.
//! - Spawn overwrites the OLDEST slot when the pool is full (ring, dandelion
//!   "evict_oldest"); `gpu_part_spawn` still reports the count it accepted,
//!   and refuses a batch larger than the pool (it would only overwrite
//!   itself mid-call).

use crate::core::lua::wrap;
use mlua::prelude::*;
use std::cell::Cell;
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
use std::cell::RefCell;
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
use std::mem::ManuallyDrop;
use std::rc::Rc;

use super::GfxCtx;
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
use super::vb::matrix_multiply;
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
use crate::core::draw_context::with_draw;

// Desktop GL cfg (the pool's real body). has_compute targets are a subset.
// Mirrors gpu.rs's backend_name chain; no new build.rs cfg flag is emitted
// for this module. The gl extern block below references sola_raylib::ffi
// fully qualified, so no import is needed at file scope.

#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
mod gl {
    use std::ffi::c_char;
    use std::ffi::c_void;

    unsafe extern "C" {
        // Programs + uniforms (rlgl.h "Shader management"), the same set
        // gpu.rs's draw paths use.
        pub(super) fn rlLoadShaderProgram(vsCode: *const c_char, fsCode: *const c_char) -> u32;
        pub(super) fn rlUnloadShaderProgram(id: u32);
        pub(super) fn rlGetLocationUniform(id: u32, uniformName: *const c_char) -> i32;
        pub(super) fn rlSetUniform(locIndex: i32, value: *const c_void, type_: i32, count: i32);
        pub(super) fn rlSetUniformMatrix(locIndex: i32, mat: sola_raylib::ffi::Matrix);
        pub(super) fn rlEnableShader(id: u32);
        pub(super) fn rlGetShaderIdDefault() -> u32;

        // Vertex arrays + buffers (rlgl.h "Vertex data management"). All
        // compiled for GL 3.3+ and ES2 alike; the pool's call sites are
        // desktop-gated, so the stub targets never call them.
        pub(super) fn rlLoadVertexArray() -> u32;
        pub(super) fn rlEnableVertexArray(vaoId: u32) -> bool;
        pub(super) fn rlDisableVertexArray();
        pub(super) fn rlUnloadVertexArray(vaoId: u32);
        pub(super) fn rlLoadVertexBuffer(buffer: *const c_void, size: i32, dynamic: bool) -> u32;
        pub(super) fn rlUpdateVertexBuffer(
            bufferId: u32,
            data: *const c_void,
            dataSize: i32,
            offset: i32,
        );
        pub(super) fn rlUnloadVertexBuffer(bufferId: u32);
        pub(super) fn rlSetVertexAttribute(
            index: u32,
            compSize: i32,
            type_: i32,
            normalized: bool,
            stride: i32,
            offset: i32,
        );
        pub(super) fn rlEnableVertexAttribute(index: u32);
        pub(super) fn rlSetVertexAttributeDivisor(index: u32, divisor: i32);
        pub(super) fn rlDrawVertexArrayInstanced(offset: i32, count: i32, instances: i32);

        // Batch-flush choreography (same as vb.rs / gpu.rs draw paths).
        pub(super) fn rlDrawRenderBatchActive();
        // Per-pool blend state (the v2 expansion): additive glow in, the
        // default alpha blend back out. rlgl core, desktop-gated here.
        pub(super) fn rlSetBlendMode(mode: i32);
        pub(super) fn rlGetMatrixModelview() -> sola_raylib::ffi::Matrix;
        pub(super) fn rlGetMatrixProjection() -> sola_raylib::ffi::Matrix;

        // glad data symbols: GL version query (GL 1.0 core, populated on
        // every desktop context) for the `gpu_caps().particles` flag.
        pub(super) static glad_glGetIntegerv:
            Option<unsafe extern "C" fn(pname: i32, data: *mut i32)>;

        // Compute pipeline pieces — GL 4.3 only, hence the has_compute gate
        // on the declarations themselves (the base pool never references
        // them, even on macOS where has_compute is off).
        #[cfg(has_compute)]
        pub(super) fn rlLoadShader(code: *const c_char, type_: i32) -> u32;
        #[cfg(has_compute)]
        pub(super) fn rlLoadShaderProgramCompute(csId: u32) -> u32;
        #[cfg(has_compute)]
        pub(super) fn rlLoadShaderBuffer(size: u32, data: *const c_void, usageHint: i32) -> u32;
        #[cfg(has_compute)]
        pub(super) fn rlUnloadShaderBuffer(ssboId: u32);
        #[cfg(has_compute)]
        pub(super) fn rlUpdateShaderBuffer(
            id: u32,
            data: *const c_void,
            dataSize: u32,
            offset: u32,
        );
        #[cfg(has_compute)]
        pub(super) fn rlBindShaderBuffer(id: u32, index: u32);
        #[cfg(has_compute)]
        pub(super) fn rlComputeShaderDispatch(groupX: u32, groupY: u32, groupZ: u32);
        #[cfg(has_compute)]
        pub(super) static glad_glMemoryBarrier: Option<unsafe extern "C" fn(barriers: u32)>;
    }
}

// GL / rlgl constants (values from glad.h / rlgl.h, same as gpu.rs).
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
mod glconsts {
    pub(super) const RL_FLOAT: i32 = 0x1406;
    pub(super) const RL_UNIFORM_FLOAT: i32 = 0;
    /// `RL_SHADER_UNIFORM_INT` — only the has_compute attractor-uniform
    /// setter reads it (the `u_att_n` int uniform).
    #[cfg(has_compute)]
    pub(super) const RL_UNIFORM_INT: i32 = 4;
    pub(super) const RL_UNIFORM_VEC4: i32 = 3;
    /// `GL_MAJOR_VERSION` / `GL_MINOR_VERSION` (GL 3.0 core) — the desktop
    /// `available()` query.
    pub(super) const GL_MAJOR_VERSION: i32 = 0x821B;
    pub(super) const GL_MINOR_VERSION: i32 = 0x821C;
    /// `RL_BLEND_ADDITIVE` / `RL_BLEND_ALPHA` (rlgl.h enum: ALPHA is 0,
    /// the default blend; ADDITIVE is 1).
    pub(super) const RL_BLEND_ALPHA: i32 = 0;
    pub(super) const RL_BLEND_ADDITIVE: i32 = 1;
    /// `GL_COMPUTE_SHADER` == rlgl's `RL_COMPUTE_SHADER` (has_compute only).
    #[cfg(has_compute)]
    pub(super) const GL_COMPUTE_SHADER: i32 = 0x91B9;
    /// The `*_STREAM` usage hint: the spawn path rewrites whole slots.
    #[cfg(has_compute)]
    pub(super) const USAGE_STREAM: i32 = 0x88E2;
    /// `GL_SHADER_STORAGE_BARRIER_BIT | GL_SHADER_IMAGE_ACCESS_BARRIER_BIT |
    /// GL_TEXTURE_FETCH_BARRIER_BIT` — the same one-barrier-serves-all bits
    /// gpu.rs uses, so the attractor dispatch orders against every consumer.
    #[cfg(has_compute)]
    pub(super) const GL_SHADER_STORAGE_BARRIER_BIT: u32 = 0x2000;
    #[cfg(has_compute)]
    pub(super) const GL_SHADER_IMAGE_ACCESS_BARRIER_BIT: u32 = 0x0004;
    #[cfg(has_compute)]
    pub(super) const GL_TEXTURE_FETCH_BARRIER_BIT: u32 = 0x0008;
}
#[cfg(all(
    has_compute,
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
use glconsts::{
    GL_COMPUTE_SHADER, GL_SHADER_IMAGE_ACCESS_BARRIER_BIT, GL_SHADER_STORAGE_BARRIER_BIT,
    GL_TEXTURE_FETCH_BARRIER_BIT, RL_UNIFORM_INT, USAGE_STREAM,
};
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
use glconsts::{GL_MAJOR_VERSION, GL_MINOR_VERSION, RL_FLOAT, RL_UNIFORM_FLOAT, RL_UNIFORM_VEC4};

/// The desktop predicate as a const bool, so the cfg soup reads once.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
const DESKTOP: bool = true;
#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
const DESKTOP: bool = false;

/// Pool cap ceiling: the attribute VBO (96 B/particle) plus the compute
/// buffers (64 B/particle) stay comfortably under the GL 4.3 minimum
/// SSBO block size (16 MB) and the draw stays one reasonable call.
const MAX_CAP: usize = 100_000;
/// `u_att` slots (GL 4.3 guarantees far more than 8 vec4s). Desktop-only:
/// the stub attractor paths never read it (the runtime gate refuses first).
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
const MAX_ATTRACTORS: usize = 8;
/// Compute workgroup size — must match `layout(local_size_x = ...)` in
/// PART_COMPUTE.
#[cfg(has_compute)]
const WORKGROUP: u32 = 64;
/// f32s per particle in the kin attribute buffer (and the canonical record).
/// v2 layout (7 vec4s): [x0, y0, birth, life, vx0, vy0, ax, ay, drag,
/// size0, size1, rot0, rot1, color_from, color_to, shape, alpha_from,
/// alpha_to, ring_w, flicker, turb, turb_freq, seed, ease, delay, ..pad].
/// `delay` is CONSUMED at spawn (birth = now + delay, then zeroed) so the
/// record itself stays the single source of truth.
const KIN_FLOATS: usize = 28;
/// f32s per particle in the compute params SSBO.
#[cfg(has_compute)]
const PARAMS_FLOATS: usize = 12;
/// One `u_time` jump larger than this clamps the attractor integration step
/// (a tab wake or a hitch must not explode the semi-implicit Euler).
#[cfg(has_compute)]
const MAX_DT: f32 = 0.1;

/// Smoke hook: build the pool with the GLSL 330 base draw shader (the exact
/// variant macOS GL 3.3 compiles) — no displacement read even on a has_compute build, so the base
/// shader source gets real driver validation on the desktop smoke rig
/// (DEVELOPING.md runs the example twice — with and without this set).
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn force_vs_150() -> bool {
    std::env::var_os("USAGI_GPUPART_150").is_some()
}

// ---------------------------------------------------------------------------
// Shaders
// ---------------------------------------------------------------------------

/// The vertex shader. One source, two compile-time variants: the base GLSL
/// 330 core form (any GL 3.3 context — macOS included — supports it) and — under has_compute — the same
/// body with a displacement SSBO read added (a `#version 430 core` header
/// and `binding = 1`). The attributes carry the whole spawn state; see the
/// module header for the integration math and KIN_FLOATS for the layout.
/// Desktop-only: the stub targets never build a pool, so no shader source.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn particle_vs(pal_len: usize) -> String {
    particle_vs_body(pal_len, disp_variant())
}

/// Whether the draw shader reads the displacement SSBO: only on has_compute
/// builds that did not force the base GLSL 330 variant for the smoke rig.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn disp_variant() -> bool {
    cfg!(has_compute) && !force_vs_150()
}

/// The shared body builder — desktop-only like its only caller.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn particle_vs_body(pal_len: usize, disp: bool) -> String {
    let version = if disp { "430 core" } else { "330 core" };
    let disp_decl = if disp {
        "layout(std430, binding = 1) readonly restrict buffer PartDisp {\n    float dsp[]; // 4 floats per particle: dx, dy, dvx, dvy\n};\n"
    } else {
        ""
    };
    let disp_add = if disp {
        "    pos += vec2(dsp[pi * 4], dsp[pi * 4 + 1]);\n"
    } else {
        ""
    };
    format!(
        "#version {version}
layout(location = 0) in vec4 a_kin0; // x0, y0, birth, life
layout(location = 1) in vec4 a_kin1; // vx0, vy0, ax, ay
layout(location = 2) in vec4 a_kin2; // drag, size0, size1, rot0
layout(location = 3) in vec4 a_kin3; // rot1, color_from, color_to, shape
layout(location = 4) in vec4 a_kin4; // alpha_from, alpha_to, ring_w, flicker
layout(location = 5) in vec4 a_kin5; // turb, turb_freq, seed, ease
layout(location = 6) in vec4 a_kin6; // delay (consumed at spawn), pad
layout(location = 7) in float a_idx; // quad corner id, 0..3 (TL BL BR TR)
uniform mat4 u_mvp;
uniform float u_time;
uniform float u_tscale; // per-pool time scale (0 = frozen, 1 = live)
uniform vec4 u_pal[{pal_len}]; // palette slots 1..={pal_len}; slot 0 resolves in pal()
{disp_decl}out vec2 v_uv;
out vec4 v_color;
out float v_shape;
out float v_ring;

// The shader twin of palette::lookup + shape_color: slot 0 is true white,
// out-of-range slots resolve magenta, exactly like the stock batch family.
vec4 pal(float slot) {{
    if (slot < 0.5) {{
        return vec4(1.0, 1.0, 1.0, 1.0);
    }}
    int s = int(slot + 0.5);
    if (s < 1 || s > {pal_len}) {{
        return vec4(1.0, 0.0, 1.0, 1.0);
    }}
    return u_pal[s - 1];
}}

// Corner offsets in game-space pixels: TL BL BR TR around the particle
// center (matches the vb.rs quad emission order).
vec2 corner_of(float i) {{
    if (i < 0.5) {{
        return vec2(-0.5, -0.5);
    }}
    if (i < 1.5) {{
        return vec2(-0.5, 0.5);
    }}
    if (i < 2.5) {{
        return vec2(0.5, 0.5);
    }}
    return vec2(0.5, -0.5);
}}

// Eased age: 0 linear, 1 smoothstep, 2 ease-out quad, 3 ease-in quad.
float easef(float t, float mode) {{
    if (mode > 0.5 && mode < 1.5) {{
        return t * t * (3.0 - 2.0 * t);
    }}
    if (mode > 1.5 && mode < 2.5) {{
        return 1.0 - (1.0 - t) * (1.0 - t);
    }}
    if (mode > 2.5) {{
        return t * t;
    }}
    return t;
}}

void main() {{
    float age = (u_time - a_kin0.z) * u_tscale;
    float life = a_kin0.w;
    bool dead = life <= 0.0 || age < 0.0 || age > life;
    float t = (life > 0.0) ? clamp(age / life, 0.0, 1.0) : 1.0;
    float te = easef(t, a_kin5.w);
    float k = a_kin2.x;
    vec2 v0 = a_kin1.xy;
    vec2 acc = a_kin1.zw;
    vec2 disp;
    vec2 vel;
    if (k > 1e-5) {{
        float e = exp(-k * age);
        float f = (1.0 - e) / k;
        disp = v0 * f + (acc / k) * (age - f);
        vel = v0 * e + (acc / k) * (1.0 - e);
    }} else {{
        disp = v0 * age + 0.5 * acc * age * age;
        vel = v0 + acc * age;
    }}
    vec2 pos = a_kin0.xy + disp;
    // Turbulence: a stateless sine swirl keyed on age + seed (the proposal's
    // vertex-shader-safe model), ramped in over the first quarter of life so
    // a burst does not pop sideways at birth.
    float turb = a_kin5.x;
    if (turb > 0.001) {{
        float tf = max(a_kin5.y, 0.1);
        float sd = a_kin5.z * 6.2831853;
        float ramp = min(age * 4.0, 1.0);
        pos += turb * ramp * vec2(sin(age * tf + sd), cos(age * tf * 1.31 + sd * 1.7));
    }}
    int pi = gl_InstanceID;
{disp_add}    float size = mix(a_kin2.y, a_kin2.z, te);
    float rot = mix(a_kin2.w, a_kin3.x, te);
    float shape = a_kin3.w;
    vec2 c = corner_of(a_idx);
    vec2 ofs;
    if (shape > 2.5) {{
        // spark: stretch the quad along the CURRENT velocity, soft core in
        // the fragment shader below
        float spd = length(vel);
        vec2 dir = (spd > 1e-6) ? vel / spd : vec2(1.0, 0.0);
        float half_len = 0.5 * size + 0.08 * spd;
        float half_wid = max(0.5, 0.30 * size);
        ofs = dir * (c.x * 2.0 * half_len) + vec2(-dir.y, dir.x) * (c.y * 2.0 * half_wid);
    }} else {{
        float cr = cos(rot);
        float sr = sin(rot);
        ofs = vec2(c.x * cr - c.y * sr, c.x * sr + c.y * cr) * size;
    }}
    vec3 rgb = mix(pal(a_kin3.y).rgb, pal(a_kin3.z).rgb, te);
    float al = mix(a_kin4.x, a_kin4.y, te) * pal(a_kin3.y).a;
    float flick = a_kin4.w;
    if (flick > 0.001) {{
        // cheap per-instance hash over time: alpha dips at a different
        // phase per particle (sparkle without any CPU work)
        float h = fract(sin(u_time * 13.0 + float(pi) * 7.13) * 43758.5453);
        al *= 1.0 - flick * h;
    }}
    v_uv = c + 0.5;
    v_color = vec4(rgb, al);
    v_shape = shape;
    // ring stroke half-width in UV units (>= 0.5 px of the particle's size)
    v_ring = 0.5 * max(1.0, a_kin4.z) / max(size, 1.0);
    if (dead) {{
        gl_Position = vec4(-2.0, -2.0, 0.0, 1.0);
        v_uv = vec2(0.5);
        v_color = vec4(0.0);
        v_shape = 0.0;
        v_ring = 0.0;
    }} else {{
        gl_Position = u_mvp * vec4(pos + ofs, 0.0, 1.0);
    }}
}}
"
    )
}

/// The fragment shader (GLSL 330 core — fine on every desktop GL the pool
/// supports). Shape discrimination rides on the per-particle `v_shape`:
/// 0 square, 1 disc, 2 ring, 3 spark. Straight alpha out, matching the
/// default shader and the stock batch family's output convention.
/// Desktop-only: the stub targets never build a pool, so no shader source.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
const PART_FS: &[u8] = b"#version 330 core
in vec2 v_uv;
in vec4 v_color;
in float v_shape;
in float v_ring;
out vec4 frag_color;
void main() {
    vec2 d = v_uv - 0.5;
    float r2 = dot(d, d);
    if (v_shape > 0.5 && v_shape < 1.5 && r2 > 0.25) {
        discard; // disc
    } else if (v_shape > 1.5 && v_shape < 2.5) {
        float r = sqrt(r2);
        if (abs(r - 0.5) > v_ring) {
            discard; // ring
        }
    } else if (v_shape > 2.5) {
        float ax = abs(d.x) * 2.0;
        float ay = abs(d.y) * 2.0;
        vec4 c = v_color;
        c.a *= exp(-3.0 * ax * ax) * max(0.0, 1.0 - ay * ay);
        frag_color = c;
        return;
    }
    frag_color = v_color;
}
\0";

/// The attractor compute shader (GL 4.3 only). One thread per particle:
/// recompute the closed-form base position from the params SSBO, integrate
/// the attractor forces into the displacement SSBO with semi-implicit Euler.
/// The displacement is additive on top of the base (see module header).
#[cfg(has_compute)]
const PART_COMPUTE: &[u8] = b"#version 430 core
layout(local_size_x = 64) in;
layout(std430, binding = 0) readonly restrict buffer PartParams {
    float prm[]; // 12 floats per particle: x0, y0, birth, life, vx0, vy0, ax, ay, drag, size0, size1, shape
};
layout(std430, binding = 1) buffer PartDisp {
    float dsp[]; // 4 floats per particle: dx, dy, dvx, dvy
};
uniform vec4 u_att[8]; // x, y, strength, radius (0 radius = infinite range)
uniform int u_att_n;
uniform float u_dt;
uniform float u_time;
void main() {
    uint p = gl_GlobalInvocationID.x;
    uint i = p * 12u;
    float life = prm[i + 3u];
    float age = u_time - prm[i + 2u];
    if (life <= 0.0 || age < 0.0 || age > life || u_dt <= 0.0) {
        return;
    }
    vec2 x0 = vec2(prm[i], prm[i + 1u]);
    vec2 v0 = vec2(prm[i + 4u], prm[i + 5u]);
    vec2 acc = vec2(prm[i + 6u], prm[i + 7u]);
    float k = prm[i + 8u];
    vec2 base;
    if (k > 1e-5) {
        float e = exp(-k * age);
        float f = (1.0 - e) / k;
        base = x0 + v0 * f + (acc / k) * (age - f);
    } else {
        base = x0 + v0 * age + 0.5 * acc * age * age;
    }
    uint j = p * 4u;
    vec2 d = vec2(dsp[j], dsp[j + 1u]);
    vec2 dv = vec2(dsp[j + 2u], dsp[j + 3u]);
    vec2 cur = base + d;
    vec2 force = vec2(0.0);
    for (int a = 0; a < 8; a++) {
        if (a >= u_att_n) {
            break;
        }
        vec4 att = u_att[a];
        vec2 delta = att.xy - cur;
        float dist = length(delta);
        float fall = (att.w > 0.0) ? clamp(1.0 - dist / att.w, 0.0, 1.0) : 1.0;
        if (dist > 1e-4) {
            force += (delta / dist) * att.z * fall;
        }
    }
    dv += force * u_dt;
    d += dv * u_dt;
    dsp[j] = d.x;
    dsp[j + 1u] = d.y;
    dsp[j + 2u] = dv.x;
    dsp[j + 3u] = dv.y;
}
\0";

/// The static corner-index table (TL, BL, BR, TL, BR, TR) — one float per
/// vertex, divisor 0 so every instance restarts the sequence (the exact
/// construction the stock batch family uses; divisor 1 walks the table past
/// its six entries and every later instance draws degenerate — the lesson
/// the reference points draw already paid for).
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
const CORNER_IDX: [f32; 6] = [0.0, 1.0, 2.0, 0.0, 2.0, 3.0];

// ---------------------------------------------------------------------------
// Pool state
// ---------------------------------------------------------------------------

/// One GL particle pool: the attribute VBO (the draw source), the stock
/// program, and — under has_compute — the attractor layer's compute program
/// plus its two SSBOs. The canonical kin records live in `kin` (the CPU
/// mirror the spawn path writes slices from); the GPU buffer is the only
/// consumer of their values after that.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
struct Pool {
    cap: usize,
    /// Next slot the ring writes; overwriting the oldest slot on full.
    cursor: usize,
    /// CPU mirror of the kin attribute buffer, `cap * KIN_FLOATS` f32s.
    kin: Vec<f32>,
    vao: u32,
    vbo_kin: u32,
    vbo_idx: u32,
    prog: u32,
    loc_mvp: i32,
    loc_time: i32,
    /// Per-pool time scale (the v2 expansion): 0 freezes, 0.5 slow-mo.
    time_scale: f32,
    loc_tscale: i32,
    /// Per-pool additive blend (the v2 expansion): (src_alpha, one) glow.
    blend_add: bool,
    #[cfg(has_compute)]
    comp_prog: u32,
    #[cfg(has_compute)]
    loc_att: i32,
    #[cfg(has_compute)]
    loc_attn: i32,
    #[cfg(has_compute)]
    loc_dt: i32,
    #[cfg(has_compute)]
    loc_ctime: i32,
    /// Per-particle spawn state the attractor sim reads (binding 0).
    #[cfg(has_compute)]
    params_ssbo: u32,
    /// Per-particle attractor displacement (binding 1): dx, dy, dvx, dvy.
    #[cfg(has_compute)]
    disp_ssbo: u32,
    /// Attractor slots with REMOVED holes: ids stay stable across removal
    /// (the v2 expansion); the dispatch uploads only the alive entries.
    attractors: Vec<Option<[f32; 4]>>,
    /// Engine-clock stamp of the previous draw; drives the attractor dt.
    #[cfg(has_compute)]
    last_time: f64,
}

#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
impl Drop for Pool {
    fn drop(&mut self) {
        // SAFETY: main thread with a live context; every id here came from a
        // successful load. Dropping the pool (re-init or process exit) is the
        // only unload path — the pool has no Lua handle to double-free.
        unsafe {
            gl::rlUnloadVertexArray(self.vao);
            // The VAO kept the VBOs alive; unloading them by id after the
            // VAO is gone is the documented order (rlUnloadVertexArray
            // unbinds, so the buffer ids are deletable here).
            gl::rlUnloadVertexBuffer(self.vbo_kin);
            gl::rlUnloadVertexBuffer(self.vbo_idx);
            gl::rlUnloadShaderProgram(self.prog);
            #[cfg(has_compute)]
            {
                gl::rlUnloadShaderProgram(self.comp_prog);
                gl::rlUnloadShaderBuffer(self.params_ssbo);
                gl::rlUnloadShaderBuffer(self.disp_ssbo);
            }
        }
    }
}

#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
thread_local! {
    /// The pool registry (the v2 expansion): init PUSHES a pool and returns
    /// its 1-based handle; every other call takes a trailing optional handle
    /// that defaults to the pool init'd last (ACTIVE). Holes hold None after
    /// gpu_part_free. Errors do NOT cache here (unlike the stock program
    /// slots): a failed init leaves no pool, so the next init retries from
    /// scratch — pool creation is a heavy explicit call, not a per-frame one.
    /// ManuallyDrop because the pool's Drop unloads GL objects, and at thread
    /// teardown the context is already gone (the segfault the first build hit):
    /// free unloads explicitly while the context is alive, and process exit
    /// lets the OS reclaim — the engine's own GL-singleton contract (vb.rs,
    /// the font atlas, the stock programs).
    static POOLS: RefCell<Vec<Option<ManuallyDrop<Pool>>>> = const { RefCell::new(Vec::new()) };
    /// The default handle (1-based): the most recent successful init.
    static ACTIVE: Cell<usize> = const { Cell::new(0) };
}

/// Highest number of live pools. Eight covers every layering pattern the
/// proposal sketches (dust behind, sparks in front, per-emitter pools).
/// Desktop-only: the stub pool_init refuses before the count matters.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
const MAX_POOLS: usize = 8;

/// Resolves the optional trailing handle: None -> the active pool, Some ->
/// the named pool (1-based, holes error). Names the fn in every error.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn resolve_pool(fn_name: &str, handle: Option<usize>) -> Result<usize, String> {
    let idx = match handle {
        None => {
            let a = ACTIVE.get();
            if a == 0 {
                return Err(format!("{fn_name}: no pool — call gfx.gpu_part_init first"));
            }
            a
        }
        Some(h) => h,
    };
    if idx == 0 || idx > MAX_POOLS {
        return Err(format!(
            "{fn_name}: pool handle {idx} is out of range 1..={MAX_POOLS}"
        ));
    }
    let live = POOLS.with(|p| {
        p.borrow()
            .get(idx - 1)
            .map(|slot| slot.is_some())
            .unwrap_or(false)
    });
    if !live {
        return Err(format!(
            "{fn_name}: no pool #{idx} (freed already? init returns the handle)"
        ));
    }
    Ok(idx - 1)
}

// The mobile/gles stub: the register closures run through the resolve on
// every backend (the compile must succeed everywhere), the runtime gate
// above is what actually refuses the call. Mirrors the pool_* stub pair
// convention in this file.
#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn resolve_pool(fn_name: &str, _handle: Option<usize>) -> Result<usize, String> {
    require_pool_backend(fn_name).map_err(|e| e.to_string())?;
    unreachable!("require_pool_backend errors on every stub target")
}

// The engine clock, shared with the session (the same `usagi.elapsed`
// source, one home for the fact). Set once at registration.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
thread_local! {
    static CLOCK: RefCell<Option<Rc<Cell<f64>>>> = const { RefCell::new(None) };
}

fn clock_now() -> f64 {
    #[cfg(all(
        not(target_os = "emscripten"),
        not(target_os = "android"),
        not(feature = "gles")
    ))]
    {
        CLOCK.with(|c| c.borrow().as_ref().map_or(0.0, |clock| clock.get()))
    }
    #[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
    {
        0.0
    }
}

/// Memory barrier with gpu.rs's bit set, so the attractor dispatch orders
/// against every later consumer (the draw's SSBO read, raylib's texture
/// sampling, the next dispatch).
#[cfg(all(
    has_compute,
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn gpu_barrier() {
    // SAFETY: main thread with a live context; the pointer is loaded on a
    // GL 4.3 context (the only one a has_compute build can create).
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

/// True when the running context can host the pool: the compile-time desktop
/// gate AND a live GL 3.3+ version query. Surfaced through
/// `gfx.gpu_caps().particles` and used as the Lua error gate for every call.
pub(super) fn available() -> bool {
    if !DESKTOP {
        return false;
    }
    #[cfg(all(
        not(target_os = "emscripten"),
        not(target_os = "android"),
        not(feature = "gles")
    ))]
    {
        // SAFETY: called from Lua after InitWindow (same contract as
        // gpu.rs's probe); the pointer is populated on any desktop context.
        unsafe {
            let Some(get) = gl::glad_glGetIntegerv else {
                return false;
            };
            let (mut major, mut minor) = (0, 0);
            get(GL_MAJOR_VERSION, &mut major);
            get(GL_MINOR_VERSION, &mut minor);
            (major, minor) >= (3, 3)
        }
    }
    #[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
    {
        false
    }
}

/// The shared Lua-facing gate: every particle call names the backend it
/// refused on, exactly like gpu.rs's require_compute.
fn require_pool_backend(fn_name: &str) -> LuaResult<()> {
    if available() {
        Ok(())
    } else {
        Err(mlua::Error::external(format!(
            "{fn_name}: this build runs {} — the shader particle pool needs \
             desktop GL 3.3+ (gfx.gpu_caps().particles is false; use the CPU \
             fallback there, e.g. dandelion.lua or gfx.pxs)",
            super::gpu::probe().backend
        )))
    }
}

// ---------------------------------------------------------------------------
// Pool construction (desktop only)
// ---------------------------------------------------------------------------

/// The v2 init options: `gfx.gpu_part_init(cap, {{ blend = "add",
/// time_scale = 0.5 }})`. Unknown keys error (the target_new convention).
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct PoolOpts {
    pub blend_add: bool,
    pub time_scale: f32,
}

/// Validates one init-opts table. `time_scale` clamps to >= 0 (negative is
/// a game bug; freeze with 0).
pub(crate) fn parse_pool_opts(fn_name: &str, tbl: &LuaTable) -> Result<PoolOpts, String> {
    let mut opts = PoolOpts {
        blend_add: false,
        time_scale: 1.0,
    };
    for pair in tbl.pairs::<String, LuaValue>() {
        let (k, v) = pair.map_err(|e| format!("{fn_name}: opts: {e}"))?;
        match k.as_str() {
            "blend" => {
                let LuaValue::String(sv) = v else {
                    return Err(format!("{fn_name}: opts.blend must be a string"));
                };
                let mode_owned = sv.to_str().map_err(|e| e.to_string())?.to_string();
                match mode_owned.as_str() {
                    "alpha" => opts.blend_add = false,
                    "add" => opts.blend_add = true,
                    other => {
                        return Err(format!(
                            "{fn_name}: opts.blend must be \"alpha\" or \"add\", got \"{other}\""
                        ));
                    }
                }
            }
            "time_scale" => {
                let nv = match v {
                    LuaValue::Number(n) => n,
                    LuaValue::Integer(i) => i as f64,
                    _ => {
                        return Err(format!("{fn_name}: opts.time_scale must be a number"));
                    }
                };
                if !(nv.is_finite()) || nv < 0.0 {
                    return Err(format!(
                        "{fn_name}: opts.time_scale must be a finite number >= 0, got {nv}"
                    ));
                }
                opts.time_scale = nv as f32;
            }
            other => {
                return Err(format!(
                    "{fn_name}: unknown opt '{other}' (v2 accepts blend and time_scale)"
                ));
            }
        }
    }
    Ok(opts)
}

#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn build_pool(cap: usize, opts: PoolOpts) -> Result<Pool, String> {
    let pal = super::gpu::palette_f32();
    if pal.is_empty() {
        return Err("gfx.gpu_part_init: the active palette has no slots".to_string());
    }
    if pal.len() > super::gpu::MAX_PALETTE_SLOTS {
        return Err(format!(
            "gfx.gpu_part_init: the active palette has {} colors but the \
             particle pool supports up to {} (keep a CPU fallback for this \
             palette)",
            pal.len(),
            super::gpu::MAX_PALETTE_SLOTS
        ));
    }
    // SAFETY: inside a render pass with a live context (init runs from Lua
    // after the window exists); sources are NUL-terminated consts below.
    unsafe {
        let vs = particle_vs(pal.len());
        let cvs = std::ffi::CString::new(vs).expect("generated VS has no NULs");
        let cfs = std::ffi::CString::new(&PART_FS[..PART_FS.len() - 1])
            .expect("PART_FS has no interior NULs");
        let prog = gl::rlLoadShaderProgram(cvs.as_ptr(), cfs.as_ptr());
        if prog == 0 {
            return Err(
                "gfx.gpu_part_init: the particle program failed to compile/link \
                 (see the GL log above)"
                    .to_string(),
            );
        }
        let vao = gl::rlLoadVertexArray();
        if vao == 0 {
            gl::rlUnloadShaderProgram(prog);
            return Err(
                "gfx.gpu_part_init: vertex arrays are unavailable on this context".to_string(),
            );
        }
        // Instance attribute layout: locations 0..4 carry the kin record
        // (divisor 1, one particle per instance), location 5 the static
        // corner index (divisor 0). Everything is described inside the VAO's
        // bind scope, like the stock family's build.
        gl::rlEnableVertexArray(vao);
        let kin_bytes = (cap * KIN_FLOATS * 4) as i32;
        let vbo_kin = gl::rlLoadVertexBuffer(std::ptr::null(), kin_bytes, true);
        for loc in 0..7u32 {
            gl::rlEnableVertexAttribute(loc);
            gl::rlSetVertexAttribute(
                loc,
                4,
                RL_FLOAT,
                false,
                (KIN_FLOATS * 4) as i32,
                (loc * 16) as i32,
            );
            gl::rlSetVertexAttributeDivisor(loc, 1);
        }
        gl::rlEnableVertexAttribute(7);
        let vbo_idx = gl::rlLoadVertexBuffer(
            CORNER_IDX.as_ptr().cast(),
            (CORNER_IDX.len() * 4) as i32,
            false,
        );
        gl::rlSetVertexAttribute(7, 1, RL_FLOAT, false, 0, 0);
        gl::rlSetVertexAttributeDivisor(7, 0);
        gl::rlDisableVertexArray();
        if vbo_kin == 0 || vbo_idx == 0 {
            gl::rlUnloadVertexArray(vao);
            return Err(format!(
                "gfx.gpu_part_init: the GL driver refused a {kin_bytes} byte \
                 vertex buffer (see the GL log above)"
            ));
        }
        let loc = |name: &str| {
            let c = std::ffi::CString::new(name).expect("uniform names have no NULs");
            gl::rlGetLocationUniform(prog, c.as_ptr())
        };
        let loc_mvp = loc("u_mvp");
        let loc_time = loc("u_time");
        let loc_tscale = loc("u_tscale");
        // Palette baked once at build (the palette is fixed per session —
        // the same contract as the stock batch programs).
        let loc_pal = loc("u_pal");
        let mut flat = Vec::with_capacity(pal.len() * 4);
        for c in &pal {
            flat.extend_from_slice(c);
        }
        gl::rlEnableShader(prog);
        gl::rlSetUniform(
            loc_pal,
            flat.as_ptr().cast(),
            RL_UNIFORM_VEC4,
            pal.len() as i32,
        );
        gl::rlEnableShader(gl::rlGetShaderIdDefault());

        #[cfg(has_compute)]
        let (comp_prog, params_ssbo, disp_ssbo, loc_att, loc_attn, loc_dt, loc_ctime) = {
            let ccs = std::ffi::CString::new(&PART_COMPUTE[..PART_COMPUTE.len() - 1])
                .expect("PART_COMPUTE has no interior NULs");
            // SAFETY: as above; the compute shader id is consumed by the
            // program loader (rlLoadShaderProgramCompute).
            let cs = gl::rlLoadShader(ccs.as_ptr(), GL_COMPUTE_SHADER);
            let comp_prog = if cs == 0 {
                0
            } else {
                gl::rlLoadShaderProgramCompute(cs)
            };
            let params_bytes = (cap * PARAMS_FLOATS * 4) as u32;
            let disp_bytes = (cap * 4 * 4) as u32;
            let params_ssbo = gl::rlLoadShaderBuffer(params_bytes, std::ptr::null(), USAGE_STREAM);
            let disp_ssbo = gl::rlLoadShaderBuffer(disp_bytes, std::ptr::null(), USAGE_STREAM);
            let cloc = |name: &str| {
                let c = std::ffi::CString::new(name).expect("uniform names have no NULs");
                gl::rlGetLocationUniform(comp_prog, c.as_ptr())
            };
            (
                comp_prog,
                params_ssbo,
                disp_ssbo,
                cloc("u_att"),
                cloc("u_att_n"),
                cloc("u_dt"),
                cloc("u_time"),
            )
        };

        Ok(Pool {
            cap,
            cursor: 0,
            kin: vec![0.0; cap * KIN_FLOATS],
            vao,
            vbo_kin,
            vbo_idx,
            prog,
            loc_mvp,
            loc_time,
            loc_tscale,
            time_scale: opts.time_scale,
            blend_add: opts.blend_add,
            #[cfg(has_compute)]
            comp_prog,
            #[cfg(has_compute)]
            loc_att,
            #[cfg(has_compute)]
            loc_attn,
            #[cfg(has_compute)]
            loc_dt,
            #[cfg(has_compute)]
            loc_ctime,
            #[cfg(has_compute)]
            params_ssbo,
            #[cfg(has_compute)]
            disp_ssbo,
            attractors: Vec::new(),
            #[cfg(has_compute)]
            last_time: 0.0,
        })
    }
}

/// Replaces the current pool (unloading the previous one via Drop) and
/// stores the clock the pool reads births and draw time from. Defined once,
/// at the bottom of the file (it also mirrors the cap for the spawn guard).

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn pool_init(_cap: usize, _opts: PoolOpts, _clock: Rc<Cell<f64>>) -> LuaResult<u32> {
    require_pool_backend("gfx.gpu_part_init")?;
    unreachable!("require_pool_backend errors on every stub target")
}

// ---------------------------------------------------------------------------
// Spawn (desktop body + stub)
// ---------------------------------------------------------------------------

/// Writes one spawned particle into the CPU mirror, the attribute VBO and —
/// under has_compute — the params SSBO, zeroing the slot's attractor
/// displacement (a respawned slot starts force-free).
#[cfg(all(
    has_compute,
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn upload_slot(
    vbo_kin: u32,
    params_ssbo: u32,
    disp_ssbo: u32,
    slot: usize,
    kin: &[f32; KIN_FLOATS],
    params: &[f32; PARAMS_FLOATS],
) {
    // SAFETY: main thread, live context; the offsets land inside the buffers
    // (slot < cap, enforced by the spawn path).
    unsafe {
        gl::rlUpdateVertexBuffer(
            vbo_kin,
            kin.as_ptr().cast(),
            (KIN_FLOATS * 4) as i32,
            (slot * KIN_FLOATS * 4) as i32,
        );
        gl::rlUpdateShaderBuffer(
            params_ssbo,
            params.as_ptr().cast(),
            (PARAMS_FLOATS * 4) as u32,
            (slot * PARAMS_FLOATS * 4) as u32,
        );
        let zero = [0.0f32; 4];
        gl::rlUpdateShaderBuffer(disp_ssbo, zero.as_ptr().cast(), 16, (slot * 16) as u32);
    }
}

#[cfg(all(
    not(has_compute),
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn upload_slot(vbo_kin: u32, slot: usize, kin: &[f32; KIN_FLOATS]) {
    // SAFETY: as the has_compute arm above.
    unsafe {
        gl::rlUpdateVertexBuffer(
            vbo_kin,
            kin.as_ptr().cast(),
            (KIN_FLOATS * 4) as i32,
            (slot * KIN_FLOATS * 4) as i32,
        );
    }
}

#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn pool_spawn(idx: usize, specs: Vec<[f32; KIN_FLOATS]>) -> LuaResult<u32> {
    let now = clock_now() as f32;
    let mut spawned = 0u32;
    POOLS.with(|p| {
        let mut slot = p.borrow_mut();
        let Some(pool) = slot[idx].as_deref_mut() else {
            return Err(mlua::Error::external(
                "gfx.gpu_part_spawn: no pool — call gfx.gpu_part_init first",
            ));
        };
        for kin in &specs {
            let mut rec = *kin;
            // Birth = the engine clock at spawn, plus the spec's delay
            // (slot 24, consumed here and zeroed): the particle waits
            // (age < 0 reads dead in the shader) until the clock passes
            // the stamp.
            rec[2] = now + rec[24];
            rec[24] = 0.0;
            let slot = pool.cursor;
            pool.kin[slot * KIN_FLOATS..(slot + 1) * KIN_FLOATS].copy_from_slice(&rec);
            #[cfg(has_compute)]
            upload_slot(
                pool.vbo_kin,
                pool.params_ssbo,
                pool.disp_ssbo,
                slot,
                &rec,
                &params_of(&rec),
            );
            #[cfg(not(has_compute))]
            upload_slot(pool.vbo_kin, slot, &rec);
            pool.cursor = (pool.cursor + 1) % pool.cap;
            spawned += 1;
        }
        Ok(spawned)
    })
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn pool_spawn(_idx: usize, _specs: Vec<[f32; KIN_FLOATS]>) -> LuaResult<u32> {
    require_pool_backend("gfx.gpu_part_spawn")?;
    unreachable!("require_pool_backend errors on every stub target")
}

/// The compute params SSBO slice for a particle: the base-kinematics prefix
/// of the kin record (the attractor sim only needs the closed-form inputs).
#[cfg(all(
    has_compute,
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn params_of(kin: &[f32; KIN_FLOATS]) -> [f32; PARAMS_FLOATS] {
    let mut out = [0.0f32; PARAMS_FLOATS];
    out[..10].copy_from_slice(&kin[..10]);
    out[11] = kin[15]; // shape
    out
}

#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn pool_count(idx: usize) -> LuaResult<u32> {
    let now = clock_now();
    let n = POOLS.with(|p| {
        p.borrow()[idx].as_ref().map_or(0, |pool| {
            pool.kin
                .as_chunks::<KIN_FLOATS>()
                .0
                .iter()
                .filter(|r| {
                    let life = r[3] as f64;
                    life > 0.0 && (r[2] as f64) + life > now
                })
                .count()
        })
    });
    Ok(n as u32)
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn pool_count(_idx: usize) -> LuaResult<u32> {
    require_pool_backend("gfx.gpu_part_count")?;
    unreachable!("require_pool_backend errors on every stub target")
}

#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn pool_clear(idx: usize) -> LuaResult<()> {
    POOLS.with(|p| {
        let mut slot = p.borrow_mut();
        let Some(pool) = slot[idx].as_mut() else {
            return Err(mlua::Error::external(
                "gfx.gpu_part_clear: no pool — call gfx.gpu_part_init first",
            ));
        };
        pool.kin.fill(0.0);
        pool.cursor = 0;
        // SAFETY: main thread, live context; the whole-buffer spans are exact.
        #[cfg(has_compute)]
        unsafe {
            let zero = vec![0.0f32; pool.cap * 4];
            gl::rlUpdateShaderBuffer(
                pool.disp_ssbo,
                zero.as_ptr().cast(),
                (pool.cap * 4 * 4) as u32,
                0,
            );
            let zero_params = vec![0.0f32; pool.cap * PARAMS_FLOATS];
            gl::rlUpdateShaderBuffer(
                pool.params_ssbo,
                zero_params.as_ptr().cast(),
                (pool.cap * PARAMS_FLOATS * 4) as u32,
                0,
            );
        }
        unsafe {
            gl::rlUpdateVertexBuffer(
                pool.vbo_kin,
                pool.kin.as_ptr().cast(),
                (pool.kin.len() * 4) as i32,
                0,
            );
        }
        Ok(())
    })
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn pool_clear(_idx: usize) -> LuaResult<()> {
    require_pool_backend("gfx.gpu_part_clear")?;
    unreachable!("require_pool_backend errors on every stub target")
}

#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn pool_attractor(idx: usize, x: f32, y: f32, strength: f32, radius: f32) -> LuaResult<u32> {
    if !super::gpu::probe().compute {
        return Err(mlua::Error::external(format!(
            "gfx.gpu_part_attractor: attractors ride the compute layer, which \
             this build runs without ({}; gfx.gpu_caps().compute is false) — \
             the base pool still works, it just integrates no force fields",
            super::gpu::probe().backend
        )));
    }
    POOLS.with(|p| {
        let mut slot = p.borrow_mut();
        let Some(pool) = slot[idx].as_mut() else {
            return Err(mlua::Error::external(
                "gfx.gpu_part_attractor: no pool — call gfx.gpu_part_init first",
            ));
        };
        if pool.attractors.len() >= MAX_ATTRACTORS {
            return Err(mlua::Error::external(format!(
                "gfx.gpu_part_attractor: at most {MAX_ATTRACTORS} attractors \
                 are active at once (free one with \
                 gfx.gpu_part_attractor_remove first)"
            )));
        }
        pool.attractors.push(Some([x, y, strength, radius]));
        Ok(pool.attractors.len() as u32)
    })
}

/// The v2 movable attractors: `set` re-aims an existing id (follow the
/// cursor or a player without rebuilding the set), `remove` frees the slot
/// while later ids keep their numbers (holes; the dispatch uploads only the
/// alive entries).
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn pool_attractor_set(
    idx: usize,
    id: usize,
    x: f32,
    y: f32,
    strength: f32,
    radius: f32,
) -> LuaResult<()> {
    if !super::gpu::probe().compute {
        return Err(mlua::Error::external(format!(
            "gfx.gpu_part_attractor_set: attractors ride the compute layer \
             ({}; gfx.gpu_caps().compute is false)",
            super::gpu::probe().backend
        )));
    }
    POOLS.with(|p| {
        let mut slot = p.borrow_mut();
        let Some(pool) = slot[idx].as_mut() else {
            return Err(mlua::Error::external(
                "gfx.gpu_part_attractor_set: no pool — call gfx.gpu_part_init first",
            ));
        };
        let Some(cell) = pool.attractors.get_mut(id - 1) else {
            return Err(mlua::Error::external(format!(
                "gfx.gpu_part_attractor_set: no attractor #{id} (ids come from \
                 gpu_part_attractor's return)"
            )));
        };
        *cell = Some([x, y, strength, radius]);
        Ok(())
    })
}

#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn pool_attractor_remove(idx: usize, id: usize) -> LuaResult<()> {
    if !super::gpu::probe().compute {
        return Err(mlua::Error::external(format!(
            "gfx.gpu_part_attractor_remove: attractors ride the compute layer \
             ({}; gfx.gpu_caps().compute is false)",
            super::gpu::probe().backend
        )));
    }
    POOLS.with(|p| {
        let mut slot = p.borrow_mut();
        let Some(pool) = slot[idx].as_mut() else {
            return Err(mlua::Error::external(
                "gfx.gpu_part_attractor_remove: no pool — call gfx.gpu_part_init first",
            ));
        };
        let Some(cell) = pool.attractors.get_mut(id - 1) else {
            return Err(mlua::Error::external(format!(
                "gfx.gpu_part_attractor_remove: no attractor #{id}"
            )));
        };
        if cell.is_none() {
            return Err(mlua::Error::external(format!(
                "gfx.gpu_part_attractor_remove: attractor #{id} is already removed"
            )));
        }
        *cell = None;
        Ok(())
    })
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn pool_attractor(_idx: usize, _x: f32, _y: f32, _strength: f32, _radius: f32) -> LuaResult<u32> {
    require_pool_backend("gfx.gpu_part_attractor")?;
    unreachable!("require_pool_backend errors on every stub target")
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn pool_attractor_set(
    _idx: usize,
    _id: usize,
    _x: f32,
    _y: f32,
    _strength: f32,
    _radius: f32,
) -> LuaResult<()> {
    require_pool_backend("gfx.gpu_part_attractor_set")?;
    unreachable!("require_pool_backend errors on every stub target")
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn pool_attractor_remove(_idx: usize, _id: usize) -> LuaResult<()> {
    require_pool_backend("gfx.gpu_part_attractor_remove")?;
    unreachable!("require_pool_backend errors on every stub target")
}

#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn pool_attractor_clear(idx: usize) -> LuaResult<()> {
    POOLS.with(|p| {
        if let Some(pool) = p.borrow_mut()[idx].as_mut() {
            pool.attractors.clear();
        }
        Ok(())
    })
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn pool_attractor_clear(_idx: usize) -> LuaResult<()> {
    require_pool_backend("gfx.gpu_part_attractor_clear")?;
    unreachable!("require_pool_backend errors on every stub target")
}

/// The per-frame draw: one barrier + attractor dispatch (when active), then
/// one instanced draw of the whole pool. Runs inside the render pass via the
/// `with_draw` contract; the resting GL state matches raylib's own draws.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn pool_draw(idx: usize) -> LuaResult<()> {
    let time = clock_now();
    POOLS.with(|p| {
        let mut slot = p.borrow_mut();
        let Some(pool) = slot[idx].as_mut() else {
            return Err(mlua::Error::external(
                "gfx.gpu_part_draw: no pool — call gfx.gpu_part_init first",
            ));
        };
        let t32 = time as f32;
        // Attractor integration dt: engine-clock delta between draws,
        // clamped so a tab wake or hitch cannot explode the Euler step.
        #[cfg(has_compute)]
        let dt = if pool.last_time > 0.0 && time > pool.last_time {
            (time - pool.last_time) as f32
        } else {
            0.0
        }
        .clamp(0.0, MAX_DT);
        #[cfg(has_compute)]
        {
            pool.last_time = time;
        }
        with_draw(|_| {
            // SAFETY: inside a render pass (with_draw contract); main thread
            // with a live context. Resting state: default shader rebound, VAO
            // and SSBO bindings cleared — what raylib's own draws leave
            // behind.
            unsafe {
                gl::rlDrawRenderBatchActive();
                #[cfg(has_compute)]
                if !pool.attractors.is_empty() && pool.comp_prog != 0 {
                    gpu_barrier();
                    gl::rlBindShaderBuffer(pool.params_ssbo, 0);
                    gl::rlBindShaderBuffer(pool.disp_ssbo, 1);
                    gl::rlEnableShader(pool.comp_prog);
                    // Only the ALIVE slots upload (removed ids leave holes).
                    let alive: Vec<[f32; 4]> = pool.attractors.iter().filter_map(|a| *a).collect();
                    let att_flat: Vec<f32> = alive.iter().flat_map(|a| a.iter().copied()).collect();
                    gl::rlSetUniform(
                        pool.loc_att,
                        att_flat.as_ptr().cast(),
                        RL_UNIFORM_VEC4,
                        alive.len() as i32,
                    );
                    let att_n = alive.len() as i32;
                    gl::rlSetUniform(
                        pool.loc_attn,
                        std::ptr::from_ref(&att_n).cast(),
                        RL_UNIFORM_INT,
                        1,
                    );
                    gl::rlSetUniform(
                        pool.loc_dt,
                        std::ptr::from_ref(&dt).cast(),
                        RL_UNIFORM_FLOAT,
                        1,
                    );
                    gl::rlSetUniform(
                        pool.loc_ctime,
                        std::ptr::from_ref(&t32).cast(),
                        RL_UNIFORM_FLOAT,
                        1,
                    );
                    // The displacement integration steps in SCALED time so a
                    // slow-mo pool slows its force fields too.
                    let sdt = dt * pool.time_scale;
                    gl::rlSetUniform(
                        pool.loc_dt,
                        std::ptr::from_ref(&sdt).cast(),
                        RL_UNIFORM_FLOAT,
                        1,
                    );
                    let groups = (pool.cap as u32).div_ceil(WORKGROUP);
                    gl::rlComputeShaderDispatch(groups, 1, 1);
                    gl::rlEnableShader(gl::rlGetShaderIdDefault());
                    gpu_barrier();
                    gl::rlBindShaderBuffer(0, 0);
                    gl::rlBindShaderBuffer(0, 1);
                }
                gl::rlEnableVertexArray(pool.vao);
                gl::rlEnableShader(pool.prog);
                gl::rlSetUniformMatrix(
                    pool.loc_mvp,
                    matrix_multiply(&gl::rlGetMatrixModelview(), &gl::rlGetMatrixProjection()),
                );
                gl::rlSetUniform(
                    pool.loc_time,
                    std::ptr::from_ref(&t32).cast(),
                    RL_UNIFORM_FLOAT,
                    1,
                );
                gl::rlSetUniform(
                    pool.loc_tscale,
                    std::ptr::from_ref(&pool.time_scale).cast(),
                    RL_UNIFORM_FLOAT,
                    1,
                );
                // Per-pool blend: additive glow enters and the default alpha
                // blend leaves, so raylib's own draws rest untouched.
                if pool.blend_add {
                    gl::rlSetBlendMode(glconsts::RL_BLEND_ADDITIVE);
                }
                #[cfg(has_compute)]
                gl::rlBindShaderBuffer(pool.disp_ssbo, 1);
                gl::rlDrawVertexArrayInstanced(0, 6, pool.cap as i32);
                #[cfg(has_compute)]
                gl::rlBindShaderBuffer(0, 1);
                gl::rlDisableVertexArray();
                gl::rlEnableShader(gl::rlGetShaderIdDefault());
                if pool.blend_add {
                    gl::rlSetBlendMode(glconsts::RL_BLEND_ALPHA);
                }
            }
        })
    })
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn pool_draw(_idx: usize) -> LuaResult<()> {
    require_pool_backend("gfx.gpu_part_draw")?;
    unreachable!("require_pool_backend errors on every stub target")
}

// ---------------------------------------------------------------------------
// Spec parsing (pure, unit-tested without a GL context)
// ---------------------------------------------------------------------------

/// Shape ids the shaders discriminate on (see PART_FS / particle_vs).
pub(crate) const SHAPE_SQUARE: f32 = 0.0;
pub(crate) const SHAPE_DISC: f32 = 1.0;
pub(crate) const SHAPE_RING: f32 = 2.0;
pub(crate) const SHAPE_SPARK: f32 = 3.0;

/// Reads one optional named number field, mapping a wrong Lua type to a
/// field-named error (the validator convention the batch draws use).
fn num_field(fn_name: &str, tbl: &LuaTable, key: &str, default: f64) -> Result<f64, String> {
    match tbl.get::<Option<f64>>(key) {
        Ok(Some(v)) => Ok(v),
        Ok(None) => Ok(default),
        Err(e) => Err(format!("{fn_name}: field '{key}' must be a number: {e}")),
    }
}

/// Validates one spawn spec table into the canonical kin record (birth left
/// 0 — the spawn path stamps it from the engine clock). Field order matches
/// the KIN_FLOATS layout documented on `particle_vs`.
pub(crate) fn parse_spec(
    fn_name: &str,
    tbl: &LuaTable,
    pal_len: usize,
) -> Result<[f32; KIN_FLOATS], String> {
    let get = |key: &str, default: f64| num_field(fn_name, tbl, key, default);
    let x = get("x", 0.0)?;
    let y = get("y", 0.0)?;
    let vx = get("vx", 0.0)?;
    let vy = get("vy", 0.0)?;
    let ax = get("ax", 0.0)?;
    let ay = get("ay", 0.0)?;
    let drag = get("drag", 0.0)?;
    let life = get("life", 1.0)?;
    let size = get("size", 3.0)?;
    let size_end = get("size_end", size)?;
    let rot = get("rot", 0.0)?;
    let rot_end = get("rot_end", rot)?;
    let ring_w = get("ring_w", 1.0)?;
    let flicker = get("flicker", 0.0)?;
    let color = get("color", 0.0)?;
    let color_end = get("color_end", color)?;
    let alpha = get("alpha", 1.0)?;
    let alpha_end = get("alpha_end", alpha)?;
    let turb = get("turb", 0.0)?;
    let turb_freq = get("turb_freq", 2.0)?;
    let ease = get("ease", 0.0)?;
    let delay = get("delay", 0.0)?;

    let finite = |name: &str, v: f64| -> Result<f64, String> {
        if v.is_finite() {
            Ok(v)
        } else {
            Err(format!("{fn_name}: field '{name}' must be finite, got {v}"))
        }
    };
    for (name, v) in [
        ("x", x),
        ("y", y),
        ("vx", vx),
        ("vy", vy),
        ("ax", ax),
        ("ay", ay),
        ("size", size),
        ("size_end", size_end),
        ("rot", rot),
        ("rot_end", rot_end),
    ] {
        finite(name, v)?;
    }
    if !life.is_finite() || life <= 0.0 {
        return Err(format!(
            "{fn_name}: field 'life' must be a finite number > 0, got {life}"
        ));
    }
    if !drag.is_finite() || drag < 0.0 {
        return Err(format!(
            "{fn_name}: field 'drag' must be a finite number >= 0, got {drag}"
        ));
    }
    if size < 0.0 || size_end < 0.0 {
        return Err(format!(
            "{fn_name}: fields 'size'/'size_end' must be >= 0, got {size}..{size_end}"
        ));
    }
    if !ring_w.is_finite() || ring_w < 0.0 {
        return Err(format!(
            "{fn_name}: field 'ring_w' must be a finite number >= 0, got {ring_w}"
        ));
    }
    if !flicker.is_finite() || !(0.0..=1.0).contains(&flicker) {
        return Err(format!(
            "{fn_name}: field 'flicker' must be a number in 0..1, got {flicker}"
        ));
    }
    let slot = |name: &str, v: f64| -> Result<f32, String> {
        if !v.is_finite() || v.fract() != 0.0 || v < 0.0 || v > pal_len as f64 {
            return Err(format!(
                "{fn_name}: field '{name}' must be a whole palette slot in \
                 0..={pal_len} (0 is COLOR_TRUE_WHITE), got {v}"
            ));
        }
        Ok(v as f32)
    };
    let color = slot("color", color)?;
    let color_end = slot("color_end", color_end)?;
    if !(0.0..=1.0).contains(&alpha) || !(0.0..=1.0).contains(&alpha_end) {
        return Err(format!(
            "{fn_name}: fields 'alpha'/'alpha_end' must be in 0..1, got {alpha}..{alpha_end}"
        ));
    }
    if !turb.is_finite() || turb < 0.0 {
        return Err(format!(
            "{fn_name}: field 'turb' must be a finite number >= 0 (px amplitude), got {turb}"
        ));
    }
    if !turb_freq.is_finite() || turb_freq < 0.0 {
        return Err(format!(
            "{fn_name}: field 'turb_freq' must be a finite number >= 0, got {turb_freq}"
        ));
    }
    if !ease.is_finite() || ease < 0.0 || ease > 3.0 || ease.fract() != 0.0 {
        return Err(format!(
            "{fn_name}: field 'ease' must be a whole number in 0..=3 \
             (0 linear, 1 smoothstep, 2 ease-out, 3 ease-in), got {ease}"
        ));
    }
    if !delay.is_finite() || delay < 0.0 {
        return Err(format!(
            "{fn_name}: field 'delay' must be a finite number >= 0 (seconds \
             before birth), got {delay}"
        ));
    }
    let shape = match tbl.get::<Option<String>>("shape") {
        Ok(None) => SHAPE_SQUARE,
        Ok(Some(s)) => match s.as_str() {
            "square" => SHAPE_SQUARE,
            "disc" => SHAPE_DISC,
            "ring" => SHAPE_RING,
            "spark" => SHAPE_SPARK,
            other => {
                return Err(format!(
                    "{fn_name}: field 'shape' must be \"square\", \"disc\", \
                     \"ring\" or \"spark\", got \"{other}\""
                ));
            }
        },
        Err(e) => return Err(format!("{fn_name}: field 'shape' must be a string: {e}")),
    };

    Ok([
        x as f32,
        y as f32,
        0.0, // birth: stamped from the engine clock at spawn
        life as f32,
        vx as f32,
        vy as f32,
        ax as f32,
        ay as f32,
        drag as f32,
        size as f32,
        size_end as f32,
        rot as f32,
        rot_end as f32,
        color,
        color_end,
        shape,
        alpha as f32,
        alpha_end as f32,
        ring_w as f32,
        flicker as f32,
        turb as f32,
        turb_freq as f32,
        0.0, // seed: randomized by the spawn-helper expansion when turb > 0
        ease as f32,
        delay as f32,
        0.0,
        0.0,
        0.0,
    ])
}

/// Random f32 in `0..1` from a xorshift32 seeded by the engine clock - the
/// spawn helpers jitter speed/life ranges without pulling in a rand dep or
/// promising cross-run determinism (particles are visual noise).
pub(crate) fn spawn_rand(state: &mut u32) -> f32 {
    let mut x = *state;
    x ^= x << 13;
    x ^= x >> 17;
    x ^= x << 5;
    *state = x;
    (x >> 8) as f32 / 16_777_216.0
}

/// One number-or-{min,max} range field. Returns (lo, hi).
pub(crate) fn parse_range(fn_name: &str, key: &str, v: LuaValue) -> Result<(f64, f64), String> {
    let as_f64 = match &v {
        LuaValue::Number(n) => Some(*n),
        LuaValue::Integer(i) => Some(*i as f64),
        _ => None,
    };
    if let Some(n) = as_f64 {
        if !n.is_finite() || n < 0.0 {
            return Err(format!("{fn_name}: field '{key}' must be >= 0, got {n}"));
        }
        return Ok((n, n));
    }
    match v {
        LuaValue::Table(t) => {
            let lo: f64 = t
                .get(1)
                .map_err(|e| format!("{fn_name}: field '{key}' needs {{min, max}}: {e}"))?;
            let hi: f64 = t
                .get(2)
                .map_err(|e| format!("{fn_name}: field '{key}' needs {{min, max}}: {e}"))?;
            if !lo.is_finite() || !hi.is_finite() || lo < 0.0 || hi < lo {
                return Err(format!(
                    "{fn_name}: field '{key}' needs 0 <= min <= max, got {lo}..{hi}"
                ));
            }
            Ok((lo, hi))
        }
        other => Err(format!(
            "{fn_name}: field '{key}' must be a number or {{min, max}}, got {}",
            other.type_name()
        )),
    }
}

/// Parses ONE spec table and expands the spawn helpers into per-particle
/// records: `count` clones the spec, `angle`/`spread` sweep the direction
/// cone evenly across the clones, `speed` (number or {min, max}) and a
/// {min, max} `life` jitter per clone, and `delay` rides the record's slot
/// 24 (consumed at spawn). When `speed`/`angle` are present they DERIVE the
/// velocity; a spec that sets vx/vy directly and no speed keeps them.
pub(crate) fn expand_spec(
    fn_name: &str,
    tbl: &LuaTable,
    pal_len: usize,
    out: &mut Vec<[f32; KIN_FLOATS]>,
) -> Result<(), String> {
    let get = |key: &str, default: f64| num_field(fn_name, tbl, key, default);
    let count = get("count", 1.0)?;
    if !count.is_finite() || count.fract() != 0.0 || count < 1.0 || count > 10_000.0 {
        return Err(format!(
            "{fn_name}: field 'count' must be a whole number in 1..=10000, got {count}"
        ));
    }
    let count = count as usize;
    let has_angle = tbl
        .get::<Option<f64>>("angle")
        .map_err(|e| e.to_string())?
        .is_some();
    let angle = get("angle", 0.0)?;
    let spread = get("spread", 0.0)?;
    if !spread.is_finite() || spread < 0.0 {
        return Err(format!(
            "{fn_name}: field 'spread' must be a finite number >= 0 (radians), got {spread}"
        ));
    }
    let has_speed = tbl
        .get::<Option<LuaValue>>("speed")
        .map_err(|e| e.to_string())?
        .is_some();
    let speed_lohi = match tbl
        .get::<Option<LuaValue>>("speed")
        .map_err(|e| e.to_string())?
    {
        None => (0.0, 0.0),
        Some(v) => parse_range(fn_name, "speed", v)?,
    };
    let life_lohi = match tbl
        .get::<Option<LuaValue>>("life")
        .map_err(|e| e.to_string())?
    {
        None => (0.0, 0.0),
        Some(v) => parse_range(fn_name, "life", v)?,
    };
    let has_life_range = tbl
        .get::<Option<LuaValue>>("life")
        .map_err(|e| e.to_string())?
        .is_some();

    let mut rng = (clock_now().to_bits() as u32) ^ (out.len() as u32).wrapping_mul(0x9E37_79B9);
    if rng == 0 {
        rng = 0xDEADBEEF;
    }
    // A {min, max} `life` would fail parse_spec's number check, so
    // materialize one jittered value into the table for the base parse
    // (restored after), then re-jitter per clone below.
    let saved_life: Option<LuaValue> = tbl
        .get("life")
        .map_err(|e| format!("{fn_name}: field 'life': {e}"))?;
    if has_life_range {
        let l = life_lohi.0 + (life_lohi.1 - life_lohi.0) * spawn_rand(&mut rng) as f64;
        if l <= 0.0 {
            return Err(format!("{fn_name}: field 'life' must be > 0"));
        }
        tbl.raw_set("life", l)
            .map_err(|e| format!("{fn_name}: field 'life': {e}"))?;
    }
    let base = parse_spec(fn_name, tbl, pal_len)?;
    if has_life_range {
        match saved_life {
            Some(v) => tbl
                .raw_set("life", v)
                .map_err(|e| format!("{fn_name}: field 'life': {e}"))?,
            None => tbl
                .raw_set("life", LuaValue::Nil)
                .map_err(|e| format!("{fn_name}: field 'life': {e}"))?,
        }
    }
    for i in 0..count {
        let mut rec = base;
        // Cone sweep: even angles across the spread; a single particle sits
        // dead-center at `angle`.
        let frac = if count > 1 {
            i as f64 / (count - 1) as f64
        } else {
            0.5
        };
        let a = angle - spread / 2.0 + spread * frac;
        if has_speed {
            let lo = speed_lohi.0;
            let hi = speed_lohi.1;
            let s = lo + (hi - lo) * spawn_rand(&mut rng) as f64;
            rec[4] = (a.cos() * s) as f32;
            rec[5] = (a.sin() * s) as f32;
        } else if has_angle && spread > 0.0 {
            // An angle with no speed still rotates an existing (vx, vy).
            let spd = (rec[4] * rec[4] + rec[5] * rec[5]).sqrt() as f64;
            rec[4] = (a.cos() * spd) as f32;
            rec[5] = (a.sin() * spd) as f32;
        }
        if has_life_range {
            let lo = life_lohi.0;
            let hi = life_lohi.1;
            let l = lo + (hi - lo) * spawn_rand(&mut rng) as f64;
            if l <= 0.0 {
                return Err(format!("{fn_name}: field 'life' must be > 0"));
            }
            rec[3] = l as f32;
        }
        // Per-particle turbulence phase: a random seed when turb is on, so
        // clones do not swirl in lockstep.
        if rec[20] > 0.0 && rec[22] == 0.0 {
            rec[22] = spawn_rand(&mut rng);
        }
        out.push(rec);
    }
    Ok(())
}

/// Parses the spawn argument: one spec table or an array of spec tables.
pub(crate) fn parse_specs(
    fn_name: &str,
    value: LuaValue,
    pal_len: usize,
) -> Result<Vec<[f32; KIN_FLOATS]>, mlua::Error> {
    let LuaValue::Table(tbl) = value else {
        return Err(mlua::Error::external(format!(
            "{fn_name}: expected a spec table or an array of spec tables, got {}",
            value.type_name()
        )));
    };
    // Array mode when slot 1 is itself a table; otherwise the table IS the
    // spec. A COMPLETELY empty table is the classic "empty particle list"
    // bug (an array the producer filled with nothing) and is rejected with
    // a hint instead of spawning one all-default particle.
    let array_mode = tbl
        .get::<Option<LuaTable>>(1)
        .map_err(mlua::Error::external)?
        .is_some();
    let mut specs = Vec::new();
    if array_mode {
        for pair in tbl.sequence_values::<LuaTable>() {
            let entry = pair.map_err(mlua::Error::external)?;
            expand_spec(fn_name, &entry, pal_len, &mut specs).map_err(mlua::Error::external)?;
        }
    } else if tbl.pairs::<LuaValue, LuaValue>().next().is_some() {
        expand_spec(fn_name, &tbl, pal_len, &mut specs).map_err(mlua::Error::external)?;
    }
    if specs.is_empty() {
        return Err(mlua::Error::external(format!(
            "{fn_name}: got an empty table — pass one spec {{...}} or an \
             array of specs {{{{...}}, {{...}}}}"
        )));
    }
    Ok(specs)
}

// ---------------------------------------------------------------------------
// Registration
// ---------------------------------------------------------------------------

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    let clock = Rc::clone(ctx.clock);
    let pal_len = super::gpu::palette_f32().len();

    let gpu_part_init = lua.create_function(move |_, (cap, opts): (f64, Option<LuaTable>)| {
        require_pool_backend("gfx.gpu_part_init")?;
        if !cap.is_finite() || cap.fract() != 0.0 || cap < 1.0 || cap > MAX_CAP as f64 {
            return Err(mlua::Error::external(format!(
                "gfx.gpu_part_init: cap must be a whole number in 1..={MAX_CAP}, got {cap}"
            )));
        }
        let parsed = match &opts {
            None => PoolOpts::default(),
            Some(tbl) => {
                parse_pool_opts("gfx.gpu_part_init", tbl).map_err(mlua::Error::external)?
            }
        };
        pool_init(cap as usize, parsed, Rc::clone(&clock))
    })?;
    gfx_tbl.set(
        "gpu_part_init",
        wrap(lua, gpu_part_init, "gfx.gpu_part_init", &["number", "any"])?,
    )?;

    let gpu_part_spawn =
        lua.create_function(move |_, (value, handle): (LuaValue, Option<f64>)| {
            require_pool_backend("gfx.gpu_part_spawn")?;
            let specs = parse_specs("gfx.gpu_part_spawn", value, pal_len)?;
            let idx = resolve_pool("gfx.gpu_part_spawn", handle.map(|h| h as usize))
                .map_err(mlua::Error::external)?;
            let cap = POOL_CAP.with(|c| c.get());
            if cap > 0 && specs.len() > cap {
                return Err(mlua::Error::external(format!(
                    "gfx.gpu_part_spawn: {} specs exceed the pool cap {cap} — the \
                 ring would overwrite the batch with itself; init a bigger \
                 pool or spawn per frame",
                    specs.len()
                )));
            }
            let n = pool_spawn(idx, specs)?;
            Ok(n)
        })?;
    gfx_tbl.set(
        "gpu_part_spawn",
        wrap(lua, gpu_part_spawn, "gfx.gpu_part_spawn", &["table", "any"])?,
    )?;

    let gpu_part_count = lua.create_function(|_, handle: Option<f64>| {
        require_pool_backend("gfx.gpu_part_count")?;
        let idx = resolve_pool("gfx.gpu_part_count", handle.map(|h| h as usize))
            .map_err(mlua::Error::external)?;
        pool_count(idx)
    })?;
    gfx_tbl.set(
        "gpu_part_count",
        wrap(lua, gpu_part_count, "gfx.gpu_part_count", &["any"])?,
    )?;

    let gpu_part_clear = lua.create_function(|_, handle: Option<f64>| {
        require_pool_backend("gfx.gpu_part_clear")?;
        let idx = resolve_pool("gfx.gpu_part_clear", handle.map(|h| h as usize))
            .map_err(mlua::Error::external)?;
        pool_clear(idx)
    })?;
    gfx_tbl.set(
        "gpu_part_clear",
        wrap(lua, gpu_part_clear, "gfx.gpu_part_clear", &["any"])?,
    )?;

    let gpu_part_draw = lua.create_function(|_, handle: Option<f64>| {
        require_pool_backend("gfx.gpu_part_draw")?;
        let idx = resolve_pool("gfx.gpu_part_draw", handle.map(|h| h as usize))
            .map_err(mlua::Error::external)?;
        pool_draw(idx)
    })?;
    gfx_tbl.set(
        "gpu_part_draw",
        wrap(lua, gpu_part_draw, "gfx.gpu_part_draw", &["any"])?,
    )?;

    let gpu_part_time_scale = lua.create_function(|_, (scale, handle): (f64, Option<f64>)| {
        require_pool_backend("gfx.gpu_part_time_scale")?;
        if !scale.is_finite() || scale < 0.0 {
            return Err(mlua::Error::external(format!(
                "gfx.gpu_part_time_scale: scale must be a finite number >= 0 \
                 (0 freezes, 1 runs live), got {scale}"
            )));
        }
        let idx = resolve_pool("gfx.gpu_part_time_scale", handle.map(|h| h as usize))
            .map_err(mlua::Error::external)?;
        pool_time_scale(idx, scale as f32)
    })?;
    gfx_tbl.set(
        "gpu_part_time_scale",
        wrap(
            lua,
            gpu_part_time_scale,
            "gfx.gpu_part_time_scale",
            &["number", "any"],
        )?,
    )?;

    let gpu_part_free = lua.create_function(|_, handle: Option<f64>| {
        require_pool_backend("gfx.gpu_part_free")?;
        let idx = resolve_pool("gfx.gpu_part_free", handle.map(|h| h as usize))
            .map_err(mlua::Error::external)?;
        pool_free(idx)
    })?;
    gfx_tbl.set(
        "gpu_part_free",
        wrap(lua, gpu_part_free, "gfx.gpu_part_free", &["any"])?,
    )?;

    let gpu_part_attractor = lua.create_function(
        |_, (x, y, strength, radius, handle): (f32, f32, f32, f32, Option<f64>)| {
            require_pool_backend("gfx.gpu_part_attractor")?;
            for (name, v) in [
                ("x", x),
                ("y", y),
                ("strength", strength),
                ("radius", radius),
            ] {
                if !v.is_finite() {
                    return Err(mlua::Error::external(format!(
                        "gfx.gpu_part_attractor: {name} must be finite, got {v}"
                    )));
                }
            }
            if strength == 0.0 {
                return Err(mlua::Error::external(
                    "gfx.gpu_part_attractor: strength must not be 0 (positive \
                 attracts, negative repels)",
                ));
            }
            if radius < 0.0 {
                return Err(mlua::Error::external(format!(
                    "gfx.gpu_part_attractor: radius must be >= 0 (0 = infinite \
                 range), got {radius}"
                )));
            }
            let idx = resolve_pool("gfx.gpu_part_attractor", handle.map(|h| h as usize))
                .map_err(mlua::Error::external)?;
            pool_attractor(idx, x, y, strength, radius)
        },
    )?;
    gfx_tbl.set(
        "gpu_part_attractor",
        wrap(
            lua,
            gpu_part_attractor,
            "gfx.gpu_part_attractor",
            &["number", "number", "number", "number", "any"],
        )?,
    )?;

    let gpu_part_attractor_set = lua.create_function(
        |_, (id, x, y, strength, radius, handle): (f64, f32, f32, f32, f32, Option<f64>)| {
            require_pool_backend("gfx.gpu_part_attractor_set")?;
            for (name, v) in [
                ("x", x),
                ("y", y),
                ("strength", strength),
                ("radius", radius),
            ] {
                if !v.is_finite() {
                    return Err(mlua::Error::external(format!(
                        "gfx.gpu_part_attractor_set: {name} must be finite, got {v}"
                    )));
                }
            }
            if !id.is_finite() || id.fract() != 0.0 || id < 1.0 {
                return Err(mlua::Error::external(format!(
                    "gfx.gpu_part_attractor_set: id must be a whole number >= 1 \
                 (one of gpu_part_attractor's returns), got {id}"
                )));
            }
            let idx = resolve_pool("gfx.gpu_part_attractor_set", handle.map(|h| h as usize))
                .map_err(mlua::Error::external)?;
            pool_attractor_set(idx, id as usize, x, y, strength, radius)
        },
    )?;
    gfx_tbl.set(
        "gpu_part_attractor_set",
        wrap(
            lua,
            gpu_part_attractor_set,
            "gfx.gpu_part_attractor_set",
            &["number", "number", "number", "number", "number", "any"],
        )?,
    )?;

    let gpu_part_attractor_remove =
        lua.create_function(|_, (id, handle): (f64, Option<f64>)| {
            require_pool_backend("gfx.gpu_part_attractor_remove")?;
            if !id.is_finite() || id.fract() != 0.0 || id < 1.0 {
                return Err(mlua::Error::external(format!(
                    "gfx.gpu_part_attractor_remove: id must be a whole number >= 1, \
                 got {id}"
                )));
            }
            let idx = resolve_pool("gfx.gpu_part_attractor_remove", handle.map(|h| h as usize))
                .map_err(mlua::Error::external)?;
            pool_attractor_remove(idx, id as usize)
        })?;
    gfx_tbl.set(
        "gpu_part_attractor_remove",
        wrap(
            lua,
            gpu_part_attractor_remove,
            "gfx.gpu_part_attractor_remove",
            &["number", "any"],
        )?,
    )?;

    let gpu_part_attractor_clear = lua.create_function(|_, handle: Option<f64>| {
        require_pool_backend("gfx.gpu_part_attractor_clear")?;
        let idx = resolve_pool("gfx.gpu_part_attractor_clear", handle.map(|h| h as usize))
            .map_err(mlua::Error::external)?;
        pool_attractor_clear(idx)
    })?;
    gfx_tbl.set(
        "gpu_part_attractor_clear",
        wrap(
            lua,
            gpu_part_attractor_clear,
            "gfx.gpu_part_attractor_clear",
            &["any"],
        )?,
    )?;

    Ok(())
}

/// Per-pool time scale setter (the v2 expansion): 0 freezes the pool,
/// 0.5 runs slow-mo, 1 restores live time. Closed-form integration reads
/// the scale at draw, so pausing and resuming cost nothing.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn pool_time_scale(idx: usize, scale: f32) -> LuaResult<()> {
    POOLS.with(|p| {
        let mut slot = p.borrow_mut();
        let Some(pool) = slot[idx].as_mut() else {
            return Err(mlua::Error::external(
                "gfx.gpu_part_time_scale: no pool — call gfx.gpu_part_init first",
            ));
        };
        pool.time_scale = scale;
        Ok(())
    })
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn pool_time_scale(_idx: usize, _scale: f32) -> LuaResult<()> {
    require_pool_backend("gfx.gpu_part_time_scale")?;
    unreachable!("require_pool_backend errors on every stub target")
}

// The pool cap mirror for the spawn-time over-batch guard (the pool itself
// lives behind the GL cfg; the cap is plain engine state and exists on every
// target — the stub paths just never set it).
thread_local! {
    static POOL_CAP: Cell<usize> = const { Cell::new(0) };
}

#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn pool_init(cap: usize, opts: PoolOpts, clock: Rc<Cell<f64>>) -> LuaResult<u32> {
    CLOCK.with(|c| *c.borrow_mut() = Some(clock));
    if POOLS.with(|p| p.borrow().iter().filter(|slot| slot.is_some()).count()) >= MAX_POOLS {
        return Err(mlua::Error::external(format!(
            "gfx.gpu_part_init: at most {MAX_POOLS} live pools (free one with \
             gfx.gpu_part_free first)"
        )));
    }
    let pool = build_pool(cap, opts).map_err(mlua::Error::external)?;
    POOL_CAP.with(|c| c.set(pool.cap));
    let handle = POOLS.with(|p| {
        let mut slots = p.borrow_mut();
        // Reuse a freed slot so handles stay compact; the handle is the
        // 1-based position.
        let pos = slots
            .iter()
            .position(|slot| slot.is_none())
            .unwrap_or(slots.len());
        if pos == slots.len() {
            slots.push(None);
        }
        slots[pos] = Some(ManuallyDrop::new(pool));
        ACTIVE.set(pos + 1);
        (pos + 1) as u32
    });
    Ok(handle)
}

/// Explicitly unloads a pool (the v2 counterpart of the old replace-on-init
/// behavior): GL objects drop while the context is alive, the handle holes,
/// and if it was the active default the default moves to the last live pool.
#[cfg(all(
    not(target_os = "emscripten"),
    not(target_os = "android"),
    not(feature = "gles")
))]
fn pool_free(idx: usize) -> LuaResult<()> {
    POOLS.with(|p| {
        let mut slots = p.borrow_mut();
        let Some(slot) = slots.get_mut(idx) else {
            return Err(mlua::Error::external(format!(
                "gfx.gpu_part_free: no pool #{}",
                idx + 1
            )));
        };
        let Some(old) = slot.as_mut() else {
            return Err(mlua::Error::external(format!(
                "gfx.gpu_part_free: pool #{} is already freed",
                idx + 1
            )));
        };
        // SAFETY: the context is alive (free runs from Lua after InitWindow),
        // so the pool's GL objects unload cleanly. ManuallyDrop means nothing
        // runs at thread teardown.
        unsafe { ManuallyDrop::drop(old) };
        *slot = None;
        if ACTIVE.get() == idx + 1 {
            let next = slots
                .iter()
                .rposition(|slot| slot.is_some())
                .map_or(0, |pos| pos + 1);
            ACTIVE.set(next);
        }
        Ok(())
    })
}

#[cfg(any(target_os = "emscripten", target_os = "android", feature = "gles"))]
fn pool_free(_idx: usize) -> LuaResult<()> {
    require_pool_backend("gfx.gpu_part_free")?;
    unreachable!("require_pool_backend errors on every stub target")
}
