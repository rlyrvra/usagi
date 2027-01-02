//! core/api/gfx/vb.rs (v2.0)
//!
//! Engine-owned sprite vertex buffer: batch draw calls append quads into a
//! persistent CPU buffer (pos2f + uv2f + color4ub, 6 vertices per quad) and
//! flush once per batch call with a single `rlDrawVertexArray` through the
//! default shader. This removes the per-sprite rlgl immediate-mode calls
//! entirely — the GPU sees one draw call where the immediate path issued
//! eight C calls per sprite plus a texture reset, and raylib's internal
//! batch would have flushed dozens of times.
//!
//! v2.0 — cross-call accumulation (the baked-particles Android fix):
//! one draw entry per sprite GROUP still cost hundreds of upload+draw
//! round trips per frame on mobile drivers (be-the-bullet's bake: ~410
//! groups/frame). `queue_batch` now APPENDS across consecutive batch calls
//! that share the resolved atlas texture, the modelview, and the sprite
//! shader, and `flush_pending` renders the accumulation as ONE upload +
//! draw. Flush points (painter order preserved):
//!   - texture / modelview / sprite-shader change at the next append
//!   - `with_draw` entry: every non-append Lua draw flushes first
//!   - clip begin/end, sprite-shader bind/unbind, target switch
//!   - the DrawScope drop (end of `_draw`, camera matrix still live)
//! Painter order is arrival order: quads only merge same-texture runs, and
//! any intervening draw state lands between flushes.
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
    /// Cross-call accumulation window (v2.0): the texture / modelview /
    /// sprite shader the pending quads were baked against. `pending_tex == 0`
    /// means the window is empty (GL never names texture 0 for our pages).
    pending_tex: u32,
    pending_mvp: [f32; 16],
    pending_shader: u32,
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
/// VAO-less GL (GL 2.1 without the ARB extension, ES2 without the
/// OES_vertex_array_object extension) `rlLoadVertexArray` returns 0 and the
/// engine keeps the rlgl immediate path.
pub(super) fn available() -> bool {
    ensure_capacity(INITIAL_QUADS)
}

/// Lazily creates the GL objects, then grows the VBO to fit `min_quads`.
/// Returns false when VAOs are unsupported.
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
            pending_tex: 0,
            pending_mvp: [0.0; 16],
            pending_shader: 0,
        };
        VB.with(|c| *c.borrow_mut() = Some(state));
    }
    VB.with(|c| {
        let mut st = c.borrow_mut();
        match st.as_mut() {
            Some(st) => grow_locked(st, min_quads),
            None => false,
        }
    })
}

/// Grows the VBO to fit `min_quads` while the VB cell borrow is already held
/// (`queue_batch` appends under one borrow). GL object work only; no data
/// loss — pending quads live in `st.data` and upload at the next flush.
fn grow_locked(st: &mut VbState, min_quads: usize) -> bool {
    if min_quads <= st.cap_quads {
        return true;
    }
    let old_cap = st.cap_quads;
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

/// Appends a flat position slice as one run of sprite quads into the
/// cross-call accumulation window (v2.0). Consecutive calls that share the
/// resolved texture, the modelview and the sprite shader merge into one
/// upload + draw at the next `flush_pending`; any state change flushes the
/// window first, so painter order is always arrival order.
/// Same semantics as `emit_sprites` at rotation 0. SAFETY contract identical:
/// must run inside a render pass (callers gate on `available()`).
#[allow(clippy::too_many_arguments)]
pub(super) unsafe fn queue_batch(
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
    if count == 0 {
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
        let st = st
            .as_mut()
            .expect("queue_batch before init — emit_sprites gates on available()");
        // The accumulation window's render state: same texture, same
        // modelview (the camera rides it), same sprite shader. Anything
        // else would render the pending quads under the NEW state — flush
        // first and start a fresh window for this call.
        let shader_id = match crate::core::draw_context::sprite_shader_current() {
            Some(b) => b.id,
            None => st.shader_id,
        };
        // SAFETY: inside the render pass held by the emit site.
        let mv = unsafe { rlGetMatrixModelview() };
        let mv_arr = [
            mv.m0, mv.m1, mv.m2, mv.m3, mv.m4, mv.m5, mv.m6, mv.m7, mv.m8, mv.m9, mv.m10,
            mv.m11, mv.m12, mv.m13, mv.m14, mv.m15,
        ];
        if st.quads > 0
            && (st.pending_tex != tex.id
                || st.pending_shader != shader_id
                || st.pending_mvp != mv_arr)
        {
            // SAFETY: render pass active (see above).
            unsafe { flush_locked(st) };
        }
        let need = st.quads + count;
        if need > st.cap_quads && !grow_locked(st, need) {
            return;
        }
        if st.quads == 0 {
            st.pending_tex = tex.id;
            st.pending_mvp = mv_arr;
            st.pending_shader = shader_id;
        }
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
}

/// Painter-order barrier: renders the accumulated quads as ONE upload +
/// draw, if any. Called at every non-append draw (with_draw entry) and at
/// every render-state change (clip, sprite shader, target switch, the
/// DrawScope drop). Empty window = a thread-local check, near-free.
pub(crate) fn flush_pending() {
    VB.with(|c| {
        let mut st = c.borrow_mut();
        if let Some(st) = st.as_mut() {
            if st.quads > 0 {
                // SAFETY: inside the render pass — all call sites run under
                // an open texture mode (with_draw contract / DrawScope drop /
                // target-switch round trip).
                unsafe { flush_locked(st) };
            }
        }
    });
}

/// Uploads and draws the accumulated quads with one draw call, then resets
/// the accumulation. Texture/shader bookkeeping mirrors DrawTexturePro.
/// Caller holds the VB borrow and guarantees `quads > 0`.
unsafe fn flush_locked(st: &mut VbState) {
    if st.quads == 0 {
        return;
    }
    let tex_id = st.pending_tex;
    // P2.9: one fast-path batch submit.
    crate::core::diag::count_vb_batch();
    // Painter's order: our draw lands on the GPU immediately while raylib's
    // own batch may still hold unsubmitted vertices from earlier calls this
    // frame (e.g. `gfx.spr` before `sspr_batch`). Submit those first, exactly
    // like DrawTexturePro's texture-change flush would, so draw order matches
    // the medium path and every other raylib draw.
    unsafe { rlDrawRenderBatchActive() };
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
    st.pending_tex = 0;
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
