//! core/api/gfx/faux3.rs (v1.0)
//!
//! The usagi_shapes wave-3 faux 3D: `iso_box`, `iso_pyramid`, `cylinder`,
//! `cone`. Solid-looking screen-space objects with no camera — the engine
//! picks every face shade from the ONE color you pass (the
//! shading-from-one-color rule): the top faces lighten toward white, the
//! side faces darken toward black, all from the same palette slot.
//!
//! Contract details:
//! - All draws are Draw kinds (legal inside `_draw`, catchable error
//!   outside) and ride the same single-mesh fill path as the 2D fills, so
//!   alpha < 1 never double-blends within a face.
//! - `iso_*` anchors: `(x, y)` is the screen position of the footprint's
//!   FRONT corner — the bottom corner where the two visible side faces
//!   meet. The footprint spans `w` along the right iso axis and `d` along
//!   the left iso axis; `h` rises straight up.
//! - `cylinder` / `cone` anchor `(x, y)` at the base ellipse's center; the
//!   body rises `h` up.

use super::GfxCtx;
use super::paths::{ellipse_points, fill_polygon};
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use mlua::prelude::*;
use sola_raylib::prelude::*;

/// The texture-mode draw handle the whole gfx layer renders through.
type DrawHandle<'a> = sola_raylib::prelude::RaylibTextureMode<'a, sola_raylib::RaylibHandle>;

/// The iso axes: 30-degree dimetric, the classic pixel-art projection.
/// `ex` runs right-down, `ez` runs left-down, `ey` rises up.
const COS30: f32 = 0.866_025_4;
const SIN30: f32 = 0.5;

#[derive(Clone, Copy)]
struct V2 {
    x: f32,
    y: f32,
}

impl V2 {
    fn new(x: f32, y: f32) -> Self {
        Self { x, y }
    }
    fn add(self, o: V2) -> V2 {
        V2::new(self.x + o.x, self.y + o.y)
    }
    fn scale(self, s: f32) -> V2 {
        V2::new(self.x * s, self.y * s)
    }
    fn to_vec(self) -> Vector2 {
        Vector2::new(self.x, self.y)
    }
}

fn axis(dx: f32, dy: f32) -> V2 {
    V2::new(dx, dy)
}

/// The four footprint corners of an iso shape: A = the front anchor, then
/// right (B), back (C), left (D).
fn footprint(x: f32, y: f32, w: f32, d: f32) -> [V2; 4] {
    let a = V2::new(x, y);
    let ex = axis(COS30, SIN30);
    let ez = axis(-COS30, SIN30);
    let b = a.add(ex.scale(w));
    let dc = a.add(ez.scale(d));
    let c = b.add(ez.scale(d));
    [a, b, c, dc]
}

fn quad(d: &mut DrawHandle<'_>, pts: [V2; 4], tint: Color) {
    fill_polygon(
        d,
        &[
            pts[0].to_vec(),
            pts[1].to_vec(),
            pts[2].to_vec(),
            pts[3].to_vec(),
        ],
        tint,
    );
}

/// `gfx.iso_box(x, y, w, d, h, color, alpha?)`: an isometric block. Top
/// face light, front-left face the base color, front-right face dark.
#[allow(clippy::too_many_arguments)]
fn draw_iso_box(
    d: &mut DrawHandle<'_>,
    x: f32,
    y: f32,
    w: f32,
    dd: f32,
    h: f32,
    c: i32,
    alpha: f32,
) {
    let [a, b, cback, dcor] = footprint(x, y, w, dd);
    let ey = axis(0.0, -1.0);
    let lift = |p: V2| p.add(ey.scale(h));
    // Side faces first, top last: at alpha < 1 the top must not darken
    // over the sides it shares edges with.
    quad(
        d,
        [a, dcor, lift(dcor), lift(a)],
        super::ambient::shade(c, 0.12, 0.0, alpha),
    );
    quad(
        d,
        [a, b, lift(b), lift(a)],
        super::ambient::shade(c, 0.0, 0.22, alpha),
    );
    quad(
        d,
        [lift(a), lift(b), lift(cback), lift(dcor)],
        super::ambient::shade(c, 0.35, 0.0, alpha),
    );
}

/// `gfx.iso_pyramid(x, y, w, d, h, color, alpha?)`: an isometric pyramid.
/// Two back faces paint first (dark), then the two front faces (base /
/// mid) so the silhouette reads solid.
#[allow(clippy::too_many_arguments)]
fn draw_iso_pyramid(
    d: &mut DrawHandle<'_>,
    x: f32,
    y: f32,
    w: f32,
    dd: f32,
    h: f32,
    c: i32,
    alpha: f32,
) {
    let [a, b, cback, dcor] = footprint(x, y, w, dd);
    let ey = axis(0.0, -1.0);
    let apex = a.add(b).add(cback).add(dcor).scale(0.25).add(ey.scale(h));
    let mut tri = |p: [V2; 3], tint: Color| {
        fill_polygon(d, &[p[0].to_vec(), p[1].to_vec(), p[2].to_vec()], tint);
    };
    // Back faces behind the front ones, painter's order.
    tri([cback, b, apex], super::ambient::shade(c, 0.0, 0.34, alpha));
    tri(
        [cback, dcor, apex],
        super::ambient::shade(c, 0.1, 0.28, alpha),
    );
    tri([a, dcor, apex], super::ambient::shade(c, 0.18, 0.0, alpha));
    tri([a, b, apex], super::ambient::shade(c, 0.0, 0.12, alpha));
}

/// The lower half of an ellipse (angles 0..PI in the module convention:
/// 0 = +x, PI/2 = +y = down on screen) — the visible bottom arc of a base.
/// Sampled directly (no arc_points rescale) so rx/ry stay independent.
fn lower_arc(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<Vector2> {
    const SEGS: usize = 24;
    (0..=SEGS)
        .map(|k| {
            let a = std::f32::consts::PI * k as f32 / SEGS as f32;
            Vector2::new(cx + a.cos() * rx, cy + a.sin() * ry)
        })
        .collect()
}

/// `gfx.cylinder(x, y, rx, ry, h, color, alpha?)`: a can or pillar.
/// `(x, y)` is the base ellipse's center; the body rises `h`.
#[allow(clippy::too_many_arguments)]
fn draw_cylinder(
    d: &mut DrawHandle<'_>,
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
    h: f32,
    c: i32,
    alpha: f32,
) {
    if rx <= 0.0 || ry <= 0.0 {
        return;
    }
    // Side band: lower base arc up to the same arc at y-h, one mesh.
    let bottom = lower_arc(x, y, rx, ry);
    let mut top = lower_arc(x, y - h, rx, ry);
    top.reverse();
    let mut band = bottom;
    band.extend(top);
    fill_polygon(d, &band, super::ambient::shade(c, 0.0, 0.12, alpha));
    // Top cap: full ellipse, light.
    fill_polygon(
        d,
        &ellipse_points(x, y - h, rx, ry),
        super::ambient::shade(c, 0.35, 0.0, alpha),
    );
}

/// `gfx.cone(x, y, rx, ry, h, color, alpha?)`: `(x, y)` is the base
/// ellipse's center; the apex sits `h` straight above it.
#[allow(clippy::too_many_arguments)]
fn draw_cone(d: &mut DrawHandle<'_>, x: f32, y: f32, rx: f32, ry: f32, h: f32, c: i32, alpha: f32) {
    if rx <= 0.0 || ry <= 0.0 {
        return;
    }
    // Base: lower half ellipse in the darkest shade (the ground-side rim).
    fill_polygon(
        d,
        &lower_arc(x, y, rx, ry),
        super::ambient::shade(c, 0.0, 0.38, alpha),
    );
    // Body: apex + the full lower arc swept back along the rim, one mesh.
    let mut body = lower_arc(x, y, rx, ry);
    body.insert(0, Vector2::new(x, y - h));
    body.reverse();
    fill_polygon(d, &body, super::ambient::shade(c, 0.15, 0.0, alpha));
}

// ---------------------------------------------------------------------------
// The Lua surface
// ---------------------------------------------------------------------------

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, _ctx: &GfxCtx<'_>) -> LuaResult<()> {
    const T: &str = "number";

    let iso_box = lua.create_function(
        move |_, (x, y, w, dd, h, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let alpha = a.unwrap_or(1.0);
            with_draw(|d| {
                draw_iso_box(d, x, y, w, dd, h, c, alpha);
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "iso_box",
        wrap(lua, iso_box, "gfx.iso_box", &[T, T, T, T, T, T, "any"])?,
    )?;

    let iso_pyramid = lua.create_function(
        move |_, (x, y, w, dd, h, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let alpha = a.unwrap_or(1.0);
            with_draw(|d| {
                draw_iso_pyramid(d, x, y, w, dd, h, c, alpha);
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "iso_pyramid",
        wrap(
            lua,
            iso_pyramid,
            "gfx.iso_pyramid",
            &[T, T, T, T, T, T, "any"],
        )?,
    )?;

    let cylinder = lua.create_function(
        move |_, (x, y, rx, ry, h, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let alpha = a.unwrap_or(1.0);
            with_draw(|d| {
                draw_cylinder(d, x, y, rx, ry, h, c, alpha);
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "cylinder",
        wrap(lua, cylinder, "gfx.cylinder", &[T, T, T, T, T, T, "any"])?,
    )?;

    let cone = lua.create_function(
        move |_, (x, y, rx, ry, h, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let alpha = a.unwrap_or(1.0);
            with_draw(|d| {
                draw_cone(d, x, y, rx, ry, h, c, alpha);
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "cone",
        wrap(lua, cone, "gfx.cone", &[T, T, T, T, T, T, "any"])?,
    )?;

    Ok(())
}
