//! core/api/gfx/vb.rs (v1.0)
//!
//! Engine-owned sprite vertex buffer: batch draw calls append quads into a
//! persistent CPU buffer (pos2f + uv2f + color4ub, 6 vertices per quad) and
//! flush once per batch call with a single `rlDrawVertexArray` through the
//! default shader. This removes the per-sprite rlgl immediate-mode calls
//! entirely — the GPU sees one draw call where the immediate path issued
//! eight C calls per sprite plus a texture reset, and raylib's internal
//! batch would have flushed dozens of times.
//!
//! State safety:
//! - The draw runs inside the frame's render pass, so rlgl's modelview /
//!   projection (fetched per flush) already carry the render-target camera.
//! - Texture and shader bookkeeping mirrors DrawTexturePro's own protocol:
//!   `rlSetTexture(tex)` in, `rlSetTexture(0)` out; `rlSetShader(default,
//!   default_locs)` around the draw. Every raylib 2D draw ends its batch by
//!   resetting the texture to 0 and re-selecting the default shader, so the
//!   resting tracker state our flush leaves behind is exactly the state
//!   DrawTexturePro leaves behind too.
//! - Blend mode is plain GL state: the engine's custom-separate blend set at
//!   render-target begin applies to this draw like any other.
//! - VAO-less platforms (GLES2, the `gles` feature): `rlLoadVertexArray`
//!   returns 0 and `available()` is false — `emit_sprites` keeps the rlgl
//!   immediate path there. No behavior change on those targets.
//!
//! The VAO/VBO are created lazily on first use and live for the process
//! (one session per process; the OS reclaims on exit). They grow geometrically
//! when a larger batch arrives.

use super::rlgl::{Corner, batch_uv, quad_corners};
use sola_raylib::ffi;
use sola_raylib::prelude::*;
use std::cell::RefCell;

unsafe extern "C" {
    fn rlGetShaderIdDefault() -> u32;
    fn rlGetShaderLocsDefault() -> *mut i32;
    fn rlGetMatrixModelview() -> ffi::Matrix;
    fn rlGetMatrixProjection() -> ffi::Matrix;
    fn rlSetUniformMatrix(locIndex: i32, mat: ffi::Matrix);
    fn rlSetShader(id: u32, locs: *mut i32);
    fn rlSetTexture(id: u32);
    fn rlEnableTexture(id: u32);
    fn rlEnableShader(id: u32);
    fn rlActiveTextureSlot(slot: i32);
    fn rlDrawRenderBatchActive();
    fn rlEnableVertexArray(id: u32) -> bool;
    fn rlDisableVertexArray();
    fn rlLoadVertexArray() -> u32;
    fn rlLoadVertexBuffer(buffer: *const std::ffi::c_void, size: i32, dynamic: bool) -> u32;
    fn rlUnloadVertexBuffer(bufferId: u32);
    fn rlUpdateVertexBuffer(
        bufferId: u32,
        data: *const std::ffi::c_void,
        dataSize: i32,
        offset: i32,
    );
    fn rlSetVertexAttribute(
        index: u32,
        compSize: i32,
        type_: i32,
        normalized: bool,
        stride: i32,
        offset: i32,
    );
    fn rlEnableVertexAttribute(index: u32);
    fn rlDrawVertexArray(offset: i32, count: i32);
}

// GL type enums used by rlSetVertexAttribute (values shared with GL/GLES).
const RL_FLOAT: i32 = 0x1406;
const RL_UNSIGNED_BYTE: i32 = 0x1401;

// rlgl.h `RL_SHADER_LOC_*` indices. position=0, texcoord01=1, ... color=5,
// matrix_mvp=6 — the enum orders attributes then uniforms contiguously.
const LOC_VERTEX_POSITION: usize = 0;
const LOC_VERTEX_TEXCOORD01: usize = 1;
const LOC_VERTEX_COLOR: usize = 5;
const LOC_MATRIX_MVP: usize = 6;

/// Words per vertex: x, y, u, v as f32 bits + one packed RGBA u32.
const WORDS_PER_VERTEX: usize = 5;
/// 6 vertices per quad (two triangles, no index buffer: keeps the draw valid
/// on core GL 3.3 where GL_QUADS is gone).
const VERTS_PER_QUAD: usize = 6;
const WORDS_PER_QUAD: usize = WORDS_PER_VERTEX * VERTS_PER_QUAD;
const STRIDE: i32 = (WORDS_PER_VERTEX * 4) as i32; // 20 bytes
/// Initial capacity in quads; grows geometrically.
const INITIAL_QUADS: usize = 8192;

struct VbState {
    vao: u32,
    vbo: u32,
    shader_id: u32,
    locs: *mut i32,
    cap_quads: usize,
    data: Vec<u32>,
    quads: usize,
}

thread_local! {
    static VB: RefCell<Option<VbState>> = const { RefCell::new(None) };
}

/// MVP = modelview × projection, exactly as rlgl's batch flush computes it
/// (`rlMatrixMultiply(RLGL.State.modelview, RLGL.State.projection)`).
/// Implemented here (same float ops as raymath's scalar MatrixMultiply)
/// because raymath is header-only and not exported as a library symbol.
/// Shared with the gpu.rs points draw, which computes the same MVP for its
/// own program.
pub(super) fn matrix_multiply(left: &ffi::Matrix, right: &ffi::Matrix) -> ffi::Matrix {
    let l = [
        left.m0, left.m1, left.m2, left.m3, left.m4, left.m5, left.m6, left.m7, left.m8, left.m9,
        left.m10, left.m11, left.m12, left.m13, left.m14, left.m15,
    ];
    let r = [
        right.m0, right.m1, right.m2, right.m3, right.m4, right.m5, right.m6, right.m7, right.m8,
        right.m9, right.m10, right.m11, right.m12, right.m13, right.m14, right.m15,
    ];
    let mut o = [0f32; 16];
    // Row-major multiply exactly as raymath's scalar MatrixMultiply: each
    // output element is the dot product of l's row and r's column. The
    // enumerate keeps the linear index clippy-clean without changing the
    // emitted arithmetic (row = i/4, col = i%4 are derived, not indexed).
    for (i, out) in o.iter_mut().enumerate() {
        let row = i / 4;
        let col = i % 4;
        *out = l[row * 4] * r[col]
            + l[row * 4 + 1] * r[col + 4]
            + l[row * 4 + 2] * r[col + 8]
            + l[row * 4 + 3] * r[col + 12];
    }
    ffi::Matrix {
        m0: o[0],
        m1: o[1],
        m2: o[2],
        m3: o[3],
        m4: o[4],
        m5: o[5],
        m6: o[6],
        m7: o[7],
        m8: o[8],
        m9: o[9],
        m10: o[10],
        m11: o[11],
        m12: o[12],
        m13: o[13],
        m14: o[14],
        m15: o[15],
    }
}

/// True once a VAO-backed vertex buffer has been (or can be) created. On
/// GLES2 `rlLoadVertexArray` returns 0 and the engine keeps the rlgl
/// immediate path.
pub(super) fn available() -> bool {
    ensure_capacity(INITIAL_QUADS)
}

/// Lazily creates the GL objects, growing the VBO to fit `min_quads`.
/// Returns false when VAOs are unsupported (GLES2).
fn ensure_capacity(min_quads: usize) -> bool {
    let needs_init = VB.with(|c| c.borrow().is_none());
    if needs_init {
        // SAFETY: called inside a render pass (see emit_sprites call sites).
        let vao = unsafe { rlLoadVertexArray() };
        if vao == 0 {
            return false;
        }
        let shader_id = unsafe { rlGetShaderIdDefault() };
        let locs = unsafe { rlGetShaderLocsDefault() };
        let state = VbState {
            vao,
            vbo: 0, // created below
            shader_id,
            locs,
            cap_quads: 0,
            data: Vec::new(),
            quads: 0,
        };
        VB.with(|c| *c.borrow_mut() = Some(state));
    }
    let grow = VB.with(|c| {
        let mut st = c.borrow_mut();
        let st = st.as_mut().expect("initialized above");
        let old_cap = st.cap_quads;
        if min_quads <= old_cap {
            return false;
        }
        let new_cap = (old_cap * 2).max(min_quads).max(INITIAL_QUADS);
        let new_bytes = (new_cap * WORDS_PER_QUAD * 4) as i32;
        // SAFETY: VBO (re)allocation + attribute setup under our VAO.
        unsafe {
            if st.vbo != 0 {
                rlUnloadVertexBuffer(st.vbo);
            }
            // rlLoadVertexBuffer binds GL_ARRAY_BUFFER; the attribute setup
            // below captures the binding into the VAO.
            st.vbo = rlLoadVertexBuffer(std::ptr::null(), new_bytes, true);
            rlEnableVertexArray(st.vao);
            rlSetVertexAttribute(
                *st.locs.add(LOC_VERTEX_POSITION) as u32,
                2,
                RL_FLOAT,
                false,
                STRIDE,
                0,
            );
            rlEnableVertexAttribute(*st.locs.add(LOC_VERTEX_POSITION) as u32);
            rlSetVertexAttribute(
                *st.locs.add(LOC_VERTEX_TEXCOORD01) as u32,
                2,
                RL_FLOAT,
                false,
                STRIDE,
                8,
            );
            rlEnableVertexAttribute(*st.locs.add(LOC_VERTEX_TEXCOORD01) as u32);
            rlSetVertexAttribute(
                *st.locs.add(LOC_VERTEX_COLOR) as u32,
                4,
                RL_UNSIGNED_BYTE,
                true,
                STRIDE,
                16,
            );
            rlEnableVertexAttribute(*st.locs.add(LOC_VERTEX_COLOR) as u32);
            rlDisableVertexArray();
        }
        st.cap_quads = new_cap;
        st.data.resize(new_cap * WORDS_PER_QUAD, 0);
        true
    });
    let _ = grow;
    true
}

/// Expands a quad's four corners into 6 triangle-strip-free vertices:
/// triangles (TL, BL, BR) and (TL, BR, TR) — matching raylib's quad→triangle
/// conversion order.
fn quad_to_verts(corners: [Corner; 4], tint_packed: u32) -> [u32; WORDS_PER_QUAD] {
    let mut out = [0u32; WORDS_PER_QUAD];
    let order = [0usize, 1, 2, 0, 2, 3]; // TL, BL, BR, TL, BR, TR
    for (vi, ci) in order.iter().enumerate() {
        let (x, y, u, v) = corners[*ci];
        let base = vi * WORDS_PER_VERTEX;
        out[base] = x.to_bits();
        out[base + 1] = y.to_bits();
        out[base + 2] = u.to_bits();
        out[base + 3] = v.to_bits();
        out[base + 4] = tint_packed;
    }
    out
}

/// Packs a tint color the way GL reads a 4-ub attribute: little-endian
/// r | g<<8 | b<<16 | a<<24.
fn pack_color(c: &ffi::Color) -> u32 {
    (c.r as u32) | ((c.g as u32) << 8) | ((c.b as u32) << 16) | ((c.a as u32) << 24)
}

/// Draws `positions` (flat x, y pairs) as one vertex-buffer draw call.
/// Same semantics as `emit_sprites` at rotation 0. SAFETY contract identical:
/// must run inside a render pass; falls back internally is not possible here,
/// so callers gate on `available()`.
// The signature mirrors the Lua-facing `sspr_batch` surface (source rect,
// destination size, tint, positions) plus the texture handle — grouping the
// scalars into a struct would churn every hot-path call site for zero
// functional gain, so the lint is overridden instead.
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn draw_batch(
    tex: &Texture2D,
    sx: f32,
    sy: f32,
    sw: f32,
    sh: f32,
    dw: f32,
    dh: f32,
    tint: Color,
    positions: &[f32],
) {
    let count = positions.len() / 2;
    if count == 0 || !ensure_capacity(count) {
        return;
    }
    let tint: ffi::Color = tint.into();
    let tint_packed = pack_color(&tint);
    let (u_left, u_right, v_top, v_bottom) =
        batch_uv(tex.width as f32, tex.height as f32, sx, sy, sw, sh);
    let half_w = dw / 2.0;
    let half_h = dh / 2.0;
    VB.with(|c| {
        let mut st = c.borrow_mut();
        let st = st.as_mut().expect("initialized by ensure_capacity");
        st.quads = 0;
        // as_chunks gives fixed-size &[f32; 2] views (the trailing odd
        // float, if any, lands in the remainder slice and is ignored —
        // same contract chunks_exact had). Destructuring keeps the pair
        // access branch-free.
        for &[x, y] in positions.as_chunks::<2>().0 {
            let corners = quad_corners(
                dw,
                dh,
                half_w,
                half_h,
                x.round(),
                y.round(),
                u_left,
                u_right,
                v_top,
                v_bottom,
            );
            let verts = quad_to_verts(corners, tint_packed);
            let base = st.quads * WORDS_PER_QUAD;
            st.data[base..base + WORDS_PER_QUAD].copy_from_slice(&verts);
            st.quads += 1;
        }
    });
    // SAFETY: render pass active (emit_sprites contract).
    unsafe { flush(tex.id) };
}

/// Uploads and draws the accumulated quads with one draw call, then resets
/// the accumulation. Texture/shader bookkeeping mirrors DrawTexturePro.
unsafe fn flush(tex_id: u32) {
    // P2.9: one fast-path batch submit.
    crate::core::diag::count_vb_batch();
    // Painter's order: our draw lands on the GPU immediately while raylib's
    // own batch may still hold unsubmitted vertices from earlier calls this
    // frame (e.g. `gfx.spr` before `sspr_batch`). Submit those first, exactly
    // like DrawTexturePro's texture-change flush would, so draw order matches
    // the medium path and every other raylib draw.
    unsafe { rlDrawRenderBatchActive() };
    VB.with(|c| {
        let mut st = c.borrow_mut();
        let st = st.as_mut().expect("initialized");
        if st.quads == 0 {
            return;
        }
        let bytes = (st.quads * WORDS_PER_QUAD * 4) as i32;
        // SAFETY: inside the render pass; matrices fetched from rlgl's
        // current state (the render target's camera is already installed).
        unsafe {
            // Same tracker protocol DrawTexturePro uses: set the texture
            // before the run, reset to 0 after; the shader bookkeeping
            // mirrors it through rlSetShader.
            rlSetTexture(tex_id);
            // The default shader samples unit 0; bind there explicitly like
            // raylib's own flush does, in case other code moved the unit.
            rlActiveTextureSlot(0);
            rlEnableTexture(tex_id);
            rlUpdateVertexBuffer(
                st.vbo,
                st.data.as_ptr() as *const std::ffi::c_void,
                bytes,
                0,
            );
            let mvp = matrix_multiply(&rlGetMatrixModelview(), &rlGetMatrixProjection());
            // The active sprite shader (P3.3) replaces the default program
            // for this run; consecutive same-shader draws stay batched
            // because the program only changes at the scope's bind/unbind
            // points.
            let sprite_active = crate::core::draw_context::sprite_shader_current();
            let (sid, slocs) = match sprite_active {
                Some(b) => (b.id, b.locs),
                None => (st.shader_id, st.locs),
            };
            rlEnableVertexArray(st.vao);
            rlSetShader(sid, slocs);
            rlEnableShader(sid);
            let mvp_loc = *slocs.add(LOC_MATRIX_MVP);
            if mvp_loc >= 0 {
                rlSetUniformMatrix(mvp_loc, mvp);
            }
            rlDrawVertexArray(0, (st.quads * VERTS_PER_QUAD) as i32);
            rlDisableVertexArray();
            // Restore the tracked state, not blanket-default: an active
            // sprite shader scope must survive this flush for the draws
            // after it.
            match sprite_active {
                Some(b) => rlSetShader(b.id, b.locs),
                None => rlSetShader(rlGetShaderIdDefault(), rlGetShaderLocsDefault()),
            }
            rlSetTexture(0);
        }
        st.quads = 0;
    });
}

#[cfg(test)]
mod tests {
    use super::{WORDS_PER_QUAD, quad_to_verts};

    /// The quad→triangle expansion must cover the quad exactly:
    /// triangles (TL, BL, BR) and (TL, BR, TR) share the TL/BR diagonal,
    /// matching raylib's own quad→triangle conversion.
    #[test]
    fn quad_to_verts_ordering() {
        let corners = [
            (0.0, 0.0, 0.0, 0.0), // TL
            (0.0, 8.0, 0.0, 0.5), // BL
            (8.0, 8.0, 0.5, 0.5), // BR
            (8.0, 0.0, 0.5, 0.0), // TR
        ];
        let verts = quad_to_verts(corners, 0x11223344);
        let order = [0usize, 1, 2, 0, 2, 3];
        assert_eq!(verts.len(), WORDS_PER_QUAD);
        for (vi, ci) in order.iter().enumerate() {
            let (x, y, u, v) = corners[*ci];
            let base = vi * 5;
            assert_eq!(f32::from_bits(verts[base]), x);
            assert_eq!(f32::from_bits(verts[base + 1]), y);
            assert_eq!(f32::from_bits(verts[base + 2]), u);
            assert_eq!(f32::from_bits(verts[base + 3]), v);
            assert_eq!(verts[base + 4], 0x11223344);
        }
    }
}
