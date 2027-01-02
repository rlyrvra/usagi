//! core/api/gfx/rlgl.rs (v1.1)
//!
//! Direct rlgl quad emission for axis-aligned batched sprites. raylib-sys
//! generates bindings for raylib.h only, but the statically linked raylib
//! library exports the rlgl API (src/rlgl.h) — the handful of primitives the
//! sprite batches need are declared here and resolved at final link time.
//!
//! Why this exists: every `DrawTexturePro` call re-binds the texture (twice —
//! once in, once out), re-opens and closes an rlgl quad run, re-sends the
//! tint and normal, and redoes the source-rect math. For a batch call the
//! source rect, dest size and tint are constant, so `QuadBatch` hoists all of
//! that and pays only the 4 uv + 4 vertex calls per sprite inside one open
//! quad run. The shader, blend mode and matrix state are untouched, so output
//! is pixel-identical (rotation 0 only; rotated batches keep DrawTexturePro).
//!
//! Invariants:
//! - A `QuadBatch` must live entirely inside a render pass (`with_draw`):
//!   the rlgl immediate state is global.
//! - Vertex/UV math mirrors raylib 5.x `DrawTexturePro` at rotation 0
//!   exactly (rtextures.c: `negative srcrec.width` flips X via u-edge swap,
//!   `negative srcrec.height` down-shifts `sy` and reverses the v edges,
//!   negative dest sizes are abs'd, corners are `dst - origin`).
//!   `batch_uv`/`quad_corners` are pure and unit-tested against a verbatim
//!   port of the C math — see the tests below.

use super::vb;
use sola_raylib::prelude::*;

// rlgl.h primitives, resolved from the statically linked raylib library.
unsafe extern "C" {
    fn rlSetTexture(id: u32);
    fn rlBegin(mode: i32);
    fn rlEnd();
    fn rlColor4ub(r: u8, g: u8, b: u8, a: u8);
    fn rlNormal3f(nx: f32, ny: f32, nz: f32);
    fn rlTexCoord2f(u: f32, v: f32);
    fn rlVertex2f(x: f32, y: f32);
}

/// rlgl.h `RL_QUADS`.
const RL_QUADS: i32 = 0x0007;

/// One corner of a sprite quad: position + uv, in raylib's emission order.
pub(super) type Corner = (f32, f32, f32, f32);

/// The per-batch UV precompute: `(u_left, u_right, v_top, v_bottom)` for a
/// source rect against a texture, with flips resolved exactly like
/// DrawTexturePro: negative `sw` abs's the width and swaps the u edges
/// (flipX); negative `sh` shifts the source rect down (`sy -= sh`, which
/// with sh < 0 moves sy UP by |sh|) and keeps the negative height in the
/// v math, so the v edges come back REVERSED — sampling the band
/// [sy, sy+|sh|] bottom-to-top = vertical flip.
pub(super) fn batch_uv(
    tex_w: f32,
    tex_h: f32,
    sx: f32,
    sy: f32,
    sw: f32,
    sh: f32,
) -> (f32, f32, f32, f32) {
    let flip_x = sw < 0.0;
    let sw = sw.abs();
    let sy = if sh < 0.0 { sy - sh } else { sy };
    let v_t = sy / tex_h;
    let v_b = (sy + sh) / tex_h;
    let u_l = sx / tex_w;
    let u_r = (sx + sw) / tex_w;
    let (u_left, u_right) = if flip_x { (u_r, u_l) } else { (u_l, u_r) };
    (u_left, u_right, v_t, v_b)
}

/// One sprite quad's corners at rotation 0: `(x, y, u, v)` emitted as
/// top-left, bottom-left, bottom-right, top-right — the same order and values
/// DrawTexturePro produces. `x_net`/`y_net` reproduce the C's
/// `(dst.x + origin) - origin` reconstruction so floating-point behavior is
/// bit-identical even for dest sizes with inexact halves.
#[allow(clippy::too_many_arguments)]
pub(super) fn quad_corners(
    dw: f32,
    dh: f32,
    half_w: f32,
    half_h: f32,
    x: f32,
    y: f32,
    u_left: f32,
    u_right: f32,
    v_top: f32,
    v_bottom: f32,
) -> [Corner; 4] {
    let x_net = (x + half_w) - half_w;
    let y_net = (y + half_h) - half_h;
    let w = dw.abs();
    let h = dh.abs();
    [
        (x_net, y_net, u_left, v_top),
        (x_net, y_net + h, u_left, v_bottom),
        (x_net + w, y_net + h, u_right, v_bottom),
        (x_net + w, y_net, u_right, v_top),
    ]
}

/// One open rlgl quad run covering a whole batch call. Hoists everything the
/// C path would otherwise redo per sprite: texture bind, quad-run open, tint
/// bytes, normal, and the source-rect→UV math.
pub(super) struct QuadBatch {
    dw: f32,
    dh: f32,
    half_w: f32,
    half_h: f32,
    u_left: f32,
    u_right: f32,
    v_top: f32,
    v_bottom: f32,
}

impl QuadBatch {
    /// Opens the run for `count` sprites from one source rect. `sx..sh`
    /// mirror the `gfx.sspr_batch` source args (negative width/height = flip).
    ///
    /// SAFETY: must be called inside a render pass (`with_draw` scope) with
    /// the batch's texture render-pass state already established by raylib.
    #[allow(clippy::too_many_arguments)]
    pub(super) unsafe fn begin(
        tex: &Texture2D,
        sx: f32,
        sy: f32,
        sw: f32,
        sh: f32,
        dw: f32,
        dh: f32,
        tint: impl Into<ffi::Color>,
    ) -> Self {
        let tint: ffi::Color = tint.into();
        let (u_l, u_r, v_t, v_b) = batch_uv(tex.width as f32, tex.height as f32, sx, sy, sw, sh);
        // SAFETY: caller contract (render pass active); see `begin` docs.
        unsafe {
            rlSetTexture(tex.id);
            rlBegin(RL_QUADS);
            rlColor4ub(tint.r, tint.g, tint.b, tint.a);
            rlNormal3f(0.0, 0.0, 1.0);
        }
        Self {
            dw,
            dh,
            half_w: dw / 2.0,
            half_h: dh / 2.0,
            u_left: u_l,
            u_right: u_r,
            v_top: v_t,
            v_bottom: v_b,
        }
    }

    /// One axis-aligned sprite quad, top-left anchored (expected pre-rounded).
    #[inline]
    pub(super) fn push(&self, x: f32, y: f32) {
        let corners = quad_corners(
            self.dw,
            self.dh,
            self.half_w,
            self.half_h,
            x,
            y,
            self.u_left,
            self.u_right,
            self.v_top,
            self.v_bottom,
        );
        // SAFETY: inside the open quad run from `begin`.
        unsafe {
            for (cx, cy, cu, cv) in corners {
                rlTexCoord2f(cu, cv);
                rlVertex2f(cx, cy);
            }
        }
    }

    /// Closes the run and resets the bound texture, matching DrawTexturePro's
    /// epilogue so later raylib draws re-bind normally.
    pub(super) fn end(self) {
        // SAFETY: closes the run opened by `begin`.
        unsafe {
            rlEnd();
            rlSetTexture(0);
        }
    }
}

/// Draws a flat position slice as one batch of sprites: the rlgl quad run for
/// rotation 0, the classic `DrawTexturePro` loop otherwise. Shared by the
/// table-backed and FFI-buffer-backed batch functions.
#[allow(clippy::too_many_arguments)]
pub(super) fn emit_sprites(
    tex: &Texture2D,
    sx: f32,
    sy: f32,
    sw: f32,
    sh: f32,
    dw: f32,
    dh: f32,
    rotation: f32,
    tint: Color,
    positions: &[f32],
    d: &mut RaylibTextureMode<'static, RaylibHandle>,
) {
    crate::core::diag::count_texture_bind(tex.id);
    if rotation == 0.0 {
        // Fastest path: quads append into the cross-call accumulation
        // window (v2.0) — consecutive same-texture batch calls flush as
        // ONE upload + draw. Unavailable on VAO-less targets — fall back
        // to the rlgl immediate quad run below; DrawTexturePro covers
        // rotation.
        if vb::available() {
            // SAFETY: inside the render pass held by `d`.
            unsafe { vb::queue_batch(tex, sx, sy, sw, sh, dw, dh, tint, positions) };
            return;
        }
        // SAFETY: inside the render pass held by `d`.
        let batch = unsafe { QuadBatch::begin(tex, sx, sy, sw, sh, dw, dh, tint) };
        let mut i = 0;
        while i + 1 < positions.len() {
            batch.push(positions[i].round(), positions[i + 1].round());
            i += 2;
        }
        batch.end();
    } else {
        let source = Rectangle {
            x: sx,
            y: sy,
            width: sw,
            height: sh,
        };
        let half_w = dw / 2.0;
        let half_h = dh / 2.0;
        let rot_deg = rotation.to_degrees();
        let mut i = 0;
        while i + 1 < positions.len() {
            let dest = Rectangle {
                x: positions[i].round() + half_w,
                y: positions[i + 1].round() + half_h,
                width: dw,
                height: dh,
            };
            d.draw_texture_pro(
                tex,
                source,
                dest,
                Vector2::new(half_w, half_h),
                rot_deg,
                tint,
            );
            i += 2;
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::type_complexity)]

    use super::{Corner, batch_uv, quad_corners};

    /// Verbatim port of raylib 5.x DrawTexturePro's rotation-0 branch
    /// (raylib-sys/raylib/src/rtextures.c, DrawTexturePro): negative source
    /// width flips X, negative source height shifts `sy` up, negative dest
    /// sizes are abs'd, corners are `dst - origin`. Returns corners in the
    /// C's emission order (TL, BL, BR, TR) with uv attached.
    fn draw_texture_pro_ref(
        tex_w: f32,
        tex_h: f32,
        (sx, sy, sw, sh): (f32, f32, f32, f32),
        (dx, dy, dw, dh): (f32, f32, f32, f32),
        (ox, oy): (f32, f32),
    ) -> [Corner; 4] {
        let mut sy = sy;
        let mut sw = sw;
        let mut dw = dw;
        let mut dh = dh;
        let flip_x = sw < 0.0;
        if sw < 0.0 {
            sw *= -1.0;
        }
        if sh < 0.0 {
            sy -= sh;
        }
        if dw < 0.0 {
            dw *= -1.0;
        }
        if dh < 0.0 {
            dh *= -1.0;
        }
        let x = dx - ox;
        let y = dy - oy;
        let u_l = sx / tex_w;
        let u_r = (sx + sw) / tex_w;
        let v_t = sy / tex_h;
        let v_b = (sy + sh) / tex_h;
        [
            (x, y, if flip_x { u_r } else { u_l }, v_t),
            (x, y + dh, if flip_x { u_r } else { u_l }, v_b),
            (x + dw, y + dh, if flip_x { u_l } else { u_r }, v_b),
            (x + dw, y, if flip_x { u_l } else { u_r }, v_t),
        ]
    }

    /// The batch path must emit the same corners DrawTexturePro would, for
    /// every caller convention it replaces: `dest = (x.round() + half,
    /// y.round() + half)`, `origin = (half, half)` — plain, flip_x, flip_y,
    /// scaled dests, fractional positions, and negative dest sizes.
    #[test]
    fn quad_math_matches_draw_texture_pro() {
        let tex_w = 32.0;
        let tex_h = 16.0;
        let cases: &[((f32, f32, f32, f32), f32, f32, f32, f32)] = &[
            // (source rect, x, y, dw, dh)
            ((0.0, 0.0, 16.0, 16.0), 10.0, 20.0, 16.0, 16.0), // plain
            ((0.0, 0.0, -16.0, 16.0), 10.0, 20.0, 16.0, 16.0), // flip_x
            ((0.0, 16.0, 16.0, -16.0), 10.0, 20.0, 16.0, 16.0), // flip_y
            ((0.0, 0.0, 16.0, 16.0), 3.0, 4.0, 32.0, 8.0),    // scaled dest
            ((8.0, 4.0, 12.0, 10.0), 10.4, 20.6, 15.0, 15.0), // fractional
            ((0.0, 0.0, 16.0, 16.0), 0.0, 0.0, -16.0, 16.0),  // negative dest w
            ((0.0, 0.0, 16.0, 16.0), 31.0, 11.0, 1.0, -7.0),  // negative dest h
            ((0.0, 0.0, 32.0, 16.0), 7.0, 9.0, 33.0, 17.0),   // whole-texture
        ];
        for (src, x, y, dw, dh) in cases {
            let (sx, sy, sw, sh) = *src;
            let (x, y, dw, dh) = (*x, *y, *dw, *dh);
            let half_w = dw / 2.0;
            let half_h = dh / 2.0;
            // The batch emitter's inputs.
            let (u_left, u_right, v_top, v_bottom) = batch_uv(tex_w, tex_h, sx, sy, sw, sh);
            let got = quad_corners(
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
            // What DrawTexturePro receives from the same caller convention.
            let want = draw_texture_pro_ref(
                tex_w,
                tex_h,
                (sx, sy, sw, sh),
                (x.round() + half_w, y.round() + half_h, dw, dh),
                (half_w, half_h),
            );
            for i in 0..4 {
                let (gx, gy, gu, gv) = got[i];
                let (wx, wy, wu, wv) = want[i];
                assert!(
                    gx == wx && gy == wy && gu == wu && gv == wv,
                    "case {i} src={src:?} x={x} y={y} dw={dw} dh={dh}: corner {i} \
                     got ({gx},{gy},{gu},{gv}), want ({wx},{wy},{wu},{wv})"
                );
            }
        }
    }

    /// batch_uv must apply the negative-source-height path the way the C
    /// does: `srcrec.y -= srcrec.height` (down-shift by |sh|) and the
    /// negative height stays in the v math, flipping the v edges.
    #[test]
    fn flip_y_reverses_v_edges() {
        // sh = -16 at sy = 16 on a 32px sheet: source rows shift to 16..32
        // (sy' = 32) and sample bottom-to-top (v_top = 1.0, v_bottom = 0.5).
        let (_, _, v_t, v_b) = batch_uv(32.0, 32.0, 0.0, 16.0, 16.0, -16.0);
        assert_eq!((v_t, v_b), (1.0, 0.5));
        // Plain source at sy = 16 keeps upright edges.
        let (_, _, v_t, v_b) = batch_uv(32.0, 32.0, 0.0, 16.0, 16.0, 16.0);
        assert_eq!((v_t, v_b), (0.5, 1.0));
    }
}
