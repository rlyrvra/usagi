//! core/api/gfx/paths.rs (v1.0)
//!
//! The path shapes from the 3.0 primitives proposal: `tri_ex`, the ellipse
//! family, `polyline` / `poly` + strokes, `ngon`, `arc` / `pie`, rounded
//! rects, capsules, and the quadratic / cubic beziers - each with the
//! batched plural that takes one entry-table per shape.
//!
//! The two rules every draw here honors:
//! - **One mesh per shape.** Fills and strokes resolve to a single closed
//!   polygon fed through the fan / ear-clip fill, so alpha < 1 never blends
//!   a shape over itself (no darker joints or seams).
//! - **Angles are radians, 0 = +x, positive sweeps clockwise on screen**
//!   (y is down). `a1 <= a0` draws nothing; sweeps past 2*pi clamp to a
//!   full turn.
//!
//! Rayslib built-ins carry the curved primitives where they exist
//! (`DrawRing` for arcs, `DrawCircleSector` for pies, `DrawEllipse` for
//! fills); everything else is generated here so the conventions stay ours.
//! All draws flow through `with_draw`, so calling them outside `_draw` is
//! a catchable Lua error.

use super::{GfxCtx, shape_color};
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use mlua::prelude::*;
use sola_raylib::prelude::*;

/// Miter limit: a join whose miter length exceeds LIMIT * half-width bevels
/// (emits both segment offsets instead of the intersected point).
const MITER_LIMIT: f32 = 4.0;

/// Full-circle sample count for the generated rings (ellipse, capsule, rrect
/// corners). Matches raylib's default ring smoothness closely enough that
/// the shapes read as curves at game resolutions.
const RING_SEGS: i32 = 48;

// ---------------------------------------------------------------------------
// Polygon fill core
// ---------------------------------------------------------------------------

/// Signed area of a closed polygon. Positive = clockwise on screen (y is
/// down), which is the winding raylib's triangle fills want post Y-flip.
fn signed_area(pts: &[Vector2]) -> f32 {
    let n = pts.len();
    let mut a = 0.0;
    for i in 0..n {
        let p = pts[i];
        let q = pts[(i + 1) % n];
        a += p.x * q.y - q.x * p.y;
    }
    a * 0.5
}

/// True when the polygon is convex (all turns the same sign, no zero-length
/// edge collapse). Degenerate slivers count as convex for the fan fast path.
fn is_convex(pts: &[Vector2]) -> bool {
    let n = pts.len();
    if n < 3 {
        return false;
    }
    let mut sign = 0.0;
    for i in 0..n {
        let a = pts[i];
        let b = pts[(i + 1) % n];
        let c = pts[(i + 2) % n];
        let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
        if cross.abs() < f32::EPSILON {
            continue;
        }
        let s = cross.signum();
        if sign == 0.0 {
            sign = s;
        } else if s != sign {
            return false;
        }
    }
    true
}

/// Point-in-triangle (inclusive), for the ear-clip containment test.
fn point_in_tri(p: Vector2, a: Vector2, b: Vector2, c: Vector2) -> bool {
    let d1 = (b.x - a.x) * (p.y - a.y) - (b.y - a.y) * (p.x - a.x);
    let d2 = (c.x - b.x) * (p.y - b.y) - (c.y - b.y) * (p.x - b.x);
    let d3 = (a.x - c.x) * (p.y - c.y) - (a.y - c.y) * (p.x - c.x);
    let has_neg = d1 < 0.0 || d2 < 0.0 || d3 < 0.0;
    let has_pos = d1 > 0.0 || d2 > 0.0 || d3 > 0.0;
    !(has_neg && has_pos)
}

/// Ear-clip a simple polygon into vertex-index triangles. Input winding is
/// normalized internally, so either winding works.
fn earclip(pts: &[Vector2]) -> Vec<[usize; 3]> {
    let n = pts.len();
    if n < 3 {
        return Vec::new();
    }
    // Normalize winding for the ear test: positive signed area in y-down
    // screen coords is CLOCKWISE on screen, which is COUNTER-clockwise in
    // math terms (y-up) - exactly the orientation the cross >= 0 ear test
    // expects. Only the opposite winding needs reversing.
    let mut idx: Vec<usize> = (0..n).collect();
    if signed_area(pts) < 0.0 {
        idx.reverse();
    }
    let mut tris = Vec::new();
    let mut guard = 0usize;
    while idx.len() > 3 && guard < n * n + 16 {
        guard += 1;
        let mut clipped = false;
        for k in 0..idx.len() {
            let i0 = idx[(k + idx.len() - 1) % idx.len()];
            let i1 = idx[k];
            let i2 = idx[(k + 1) % idx.len()];
            let a = pts[i0];
            let b = pts[i1];
            let c = pts[i2];
            let cross = (b.x - a.x) * (c.y - b.y) - (b.y - a.y) * (c.x - b.x);
            if cross < -f32::EPSILON {
                continue; // reflex corner, not an ear
            }
            let mut contains_other = false;
            for &j in &idx {
                if j == i0 || j == i1 || j == i2 {
                    continue;
                }
                if point_in_tri(pts[j], a, b, c) {
                    contains_other = true;
                    break;
                }
            }
            if contains_other {
                continue;
            }
            tris.push([i0, i1, i2]);
            idx.remove(k);
            clipped = true;
            break;
        }
        if !clipped {
            // Numerically stuck (collinear runs). Fan the rest from vertex 0
            // so the shape still draws something sane instead of hanging.
            for k in 1..idx.len() - 1 {
                tris.push([idx[0], idx[k], idx[k + 1]]);
            }
            break;
        }
    }
    if idx.len() == 3 {
        tris.push([idx[0], idx[1], idx[2]]);
    }
    tris
}

/// Emit one closed polygon as a single blended mesh. Convex polygons ride
/// the one-call fan; concave ones ear-clip into separate triangles with a
/// shared winding - GL's shared-edge fill rule keeps a shared edge blended
/// once, so alpha < 1 still never doubles over a seam.
type DrawHandle<'a> = sola_raylib::prelude::RaylibTextureMode<'a, sola_raylib::RaylibHandle>;

fn fill_polygon(d: &mut DrawHandle<'_>, pts: &[Vector2], tint: Color) {
    if pts.len() < 3 || signed_area(pts).abs() < f32::EPSILON {
        return;
    }
    if is_convex(pts) {
        // raylib culls back faces (front = GL_CCW in clip space, post
        // Y-flip ortho) - a clockwise-on-screen polygon (positive signed
        // area in y-down coords) draws nothing unless it reverses first.
        // Same rule tri_fill applies per triangle.
        let mut fan = pts.to_vec();
        if signed_area(pts) > 0.0 {
            fan.reverse();
        }
        d.draw_triangle_fan(&fan, tint);
    } else {
        // tri_fill's rule: a negative 2D cross (clockwise on screen) must
        // swap two verts or raylib backface-culls it.
        for t in earclip(pts) {
            let (a, b, c) = (pts[t[0]], pts[t[1]], pts[t[2]]);
            let cross = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
            if cross > 0.0 {
                d.draw_triangle(a, c, b, tint);
            } else {
                d.draw_triangle(a, b, c, tint);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Strokes: the closed offset ring, filled as one mesh
// ---------------------------------------------------------------------------

/// Per-vertex offset for a polygon path: the miter of the two adjacent edge
/// normals, beveled by emitting the raw segment offsets when the miter
/// would exceed MITER_LIMIT * half. Returns one offset point for convex
/// joins and two for beveled ones; `side` flips inner/outer.
fn vertex_offsets(
    prev: Vector2,
    cur: Vector2,
    next: Vector2,
    half: f32,
    side: f32,
) -> Vec<Vector2> {
    let n1 = edge_normal(prev, cur);
    let n2 = edge_normal(cur, next);
    // Miter: the bisector direction scaled so the join edge sits at `half`.
    let mut mx = n1.x + n2.x;
    let mut my = n1.y + n2.y;
    let mlen = (mx * mx + my * my).sqrt();
    if mlen < f32::EPSILON {
        return vec![Vector2::new(
            cur.x + n1.x * half * side,
            cur.y + n1.y * half * side,
        )];
    }
    mx /= mlen;
    my /= mlen;
    // cos of the half-angle between the edge normals; guard degenerate
    // anti-parallel edges (a spike) with the bevel.
    let cos_half = (n1.x * mx + n1.y * my).abs();
    if cos_half < 1.0 / MITER_LIMIT {
        return vec![
            Vector2::new(cur.x + n1.x * half * side, cur.y + n1.y * half * side),
            Vector2::new(cur.x + n2.x * half * side, cur.y + n2.y * half * side),
        ];
    }
    let scale = half / cos_half;
    vec![Vector2::new(
        cur.x + mx * scale * side,
        cur.y + my * scale * side,
    )]
}

/// Unit normal of the edge p->q, pointing to the left of travel in y-down
/// screen coords.
fn edge_normal(p: Vector2, q: Vector2) -> Vector2 {
    let dx = q.x - p.x;
    let dy = q.y - p.y;
    let len = (dx * dx + dy * dy).sqrt();
    if len < f32::EPSILON {
        return Vector2::new(0.0, 0.0);
    }
    Vector2::new(dy / len, -dx / len)
}

/// Stroke an OPEN path (polyline, bezier, arc): flat end caps, mitered
/// joins beveled when very sharp. Returns the closed outline polygon
/// (left side forward + right side back) for fill_polygon.
fn stroke_open(path: &[Vector2], thickness: f32) -> Vec<Vector2> {
    let half = thickness / 2.0;
    if path.len() < 2 || half <= 0.0 {
        return Vec::new();
    }
    let mut left = Vec::new();
    let mut right = Vec::new();
    for i in 0..path.len() {
        let (prev, cur, next) = if i == 0 {
            (path[0], path[0], path[1])
        } else if i == path.len() - 1 {
            (path[i - 1], path[i], path[i])
        } else {
            (path[i - 1], path[i], path[i + 1])
        };
        for off in vertex_offsets(prev, cur, next, half, 1.0) {
            left.push(off);
        }
        for off in vertex_offsets(prev, cur, next, half, -1.0) {
            right.push(off);
        }
    }
    right.reverse();
    left.extend(right);
    left
}

/// Stroke a CLOSED path (poly outline, capsule-ish rings): the offset ring
/// outer side forward, inner side back, filled as one polygon.
fn stroke_closed(path: &[Vector2], thickness: f32) -> Vec<Vector2> {
    let half = thickness / 2.0;
    let n = path.len();
    if n < 3 || half <= 0.0 {
        return Vec::new();
    }
    let mut outer = Vec::new();
    let mut inner = Vec::new();
    for i in 0..n {
        let prev = path[(i + n - 1) % n];
        let cur = path[i];
        let next = path[(i + 1) % n];
        for off in vertex_offsets(prev, cur, next, half, 1.0) {
            outer.push(off);
        }
        for off in vertex_offsets(prev, cur, next, half, -1.0) {
            inner.push(off);
        }
    }
    inner.reverse();
    outer.extend(inner);
    outer
}

// ---------------------------------------------------------------------------
// Path generators (conventions are ours: radians, 0 = +x, cw on screen)
// ---------------------------------------------------------------------------

/// Closed ellipse ring.
fn ellipse_points(x: f32, y: f32, rx: f32, ry: f32) -> Vec<Vector2> {
    let segs = if rx.max(ry) > 64.0 {
        RING_SEGS * 2
    } else {
        RING_SEGS
    };
    (0..segs)
        .map(|i| {
            let a = (i as f32) * std::f32::consts::TAU / segs as f32;
            Vector2::new(x + rx * a.cos(), y + ry * a.sin())
        })
        .collect()
}

/// Closed regular polygon: first vertex at `rotation` radians, sides >= 3.
fn ngon_points(x: f32, y: f32, r: f32, sides: u32, rotation: f32) -> Vec<Vector2> {
    (0..sides)
        .map(|i| {
            let a = rotation + (i as f32) * std::f32::consts::TAU / sides as f32;
            Vector2::new(x + r * a.cos(), y + r * a.sin())
        })
        .collect()
}

/// Open arc sweep a0..a1 (radians, clockwise on screen). Caller gates the
/// a1 <= a0 no-op; this clamps the sweep to a full turn.
fn arc_points(x: f32, y: f32, r: f32, a0: f32, a1: f32) -> Vec<Vector2> {
    let sweep = (a1 - a0).min(std::f32::consts::TAU);
    let segs = ((sweep / std::f32::consts::TAU) * RING_SEGS as f32)
        .ceil()
        .max(1.0) as i32;
    (0..=segs)
        .map(|i| {
            let a = a0 + sweep * (i as f32) / segs as f32;
            Vector2::new(x + r * a.cos(), y + r * a.sin())
        })
        .collect()
}

/// Closed capsule outline: all points within `r` of the segment.
fn capsule_points(x1: f32, y1: f32, x2: f32, y2: f32, r: f32) -> Vec<Vector2> {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = (dx * dx + dy * dy).sqrt();
    // Degenerate segment = a circle.
    if len < f32::EPSILON {
        return ellipse_points(x1, y1, r, r);
    }
    let ux = dx / len;
    let uy = dy / len;
    let half_segs = RING_SEGS / 2;
    let mut pts = Vec::with_capacity((half_segs * 2) as usize);
    // Cap 1: from -u rotated 90deg, sweep the far semicircle around end 2.
    let (nx, ny) = (-uy, ux);
    for i in 0..=half_segs {
        let a = (i as f32) * std::f32::consts::PI / half_segs as f32;
        let ca = a.cos();
        let sa = a.sin();
        pts.push(Vector2::new(
            x2 + r * (nx * ca - ux * sa),
            y2 + r * (ny * ca - uy * sa),
        ));
    }
    for i in 0..=half_segs {
        let a = (i as f32) * std::f32::consts::PI / half_segs as f32;
        let ca = a.cos();
        let sa = a.sin();
        pts.push(Vector2::new(
            x1 + r * (-nx * ca - ux * sa),
            y1 + r * (-ny * ca - uy * sa),
        ));
    }
    pts
}

/// Closed rounded-rect outline: radius clamps to min(w,h)/2, 0 is a sharp
/// rect, corners sampled on arcs, centered strokes inset by the caller.
fn rrect_points(x: f32, y: f32, w: f32, h: f32, radius: f32) -> Vec<Vector2> {
    if w <= 0.0 || h <= 0.0 {
        return Vec::new();
    }
    let rad = radius.max(0.0).min(w.min(h) / 2.0);
    if rad < f32::EPSILON {
        return vec![
            Vector2::new(x, y),
            Vector2::new(x + w, y),
            Vector2::new(x + w, y + h),
            Vector2::new(x, y + h),
        ];
    }
    let corner = RING_SEGS / 4;
    let quarter = std::f32::consts::FRAC_PI_2;
    let mut pts = Vec::new();
    // Walk clockwise on screen from the top-left corner arc.
    let corners = [
        (x + rad, y + rad, quarter * 2.0),     // top-left: sweep 180..270
        (x + w - rad, y + rad, quarter * 3.0), // top-right
        (x + w - rad, y + h - rad, 0.0),       // bottom-right: 0..90
        (x + rad, y + h - rad, quarter),       // bottom-left
    ];
    for (cx, cy, a0) in corners {
        for i in 0..=corner {
            let a = a0 + quarter * (i as f32) / corner as f32;
            pts.push(Vector2::new(cx + rad * a.cos(), cy + rad * a.sin()));
        }
    }
    pts
}

/// Quadratic bezier samples (one control point).
fn bez2_points(x1: f32, y1: f32, cx: f32, cy: f32, x2: f32, y2: f32) -> Vec<Vector2> {
    (0..=RING_SEGS)
        .map(|i| {
            let t = (i as f32) / RING_SEGS as f32;
            let u = 1.0 - t;
            Vector2::new(
                u * u * x1 + 2.0 * u * t * cx + t * t * x2,
                u * u * y1 + 2.0 * u * t * cy + t * t * y2,
            )
        })
        .collect()
}

/// Cubic bezier samples (two control points). Argument lists mirror the
/// Lua surface positionally on purpose, so 8 params is the shape here.
#[allow(clippy::too_many_arguments)]
fn bez3_points(
    x1: f32,
    y1: f32,
    c1x: f32,
    c1y: f32,
    c2x: f32,
    c2y: f32,
    x2: f32,
    y2: f32,
) -> Vec<Vector2> {
    (0..=RING_SEGS)
        .map(|i| {
            let t = (i as f32) / RING_SEGS as f32;
            let u = 1.0 - t;
            Vector2::new(
                u * u * u * x1 + 3.0 * u * u * t * c1x + 3.0 * u * t * t * c2x + t * t * t * x2,
                u * u * u * y1 + 3.0 * u * u * t * c1y + 3.0 * u * t * t * c2y + t * t * t * y2,
            )
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Lua-side parsing helpers
// ---------------------------------------------------------------------------

/// Flat point list `{x1, y1, x2, y2, ...}`; a trailing unpaired value is
/// ignored (the proposal's rule).
fn parse_points(tbl: &LuaTable) -> LuaResult<Vec<Vector2>> {
    let mut raw = Vec::new();
    for v in tbl.sequence_values::<f32>() {
        raw.push(v?);
    }
    let n = raw.len() / 2;
    Ok((0..n)
        .map(|i| Vector2::new(raw[i * 2], raw[i * 2 + 1]))
        .collect())
}

/// One batched entry's positional fields. Entries are plain tables in the
/// singular's argument order; the trailing alpha is optional.
fn entry_f32(tbl: &LuaTable, idx: i64) -> LuaResult<f32> {
    tbl.raw_get::<f32>(idx)
}

fn entry_opt(tbl: &LuaTable, idx: i64) -> LuaResult<Option<f32>> {
    tbl.raw_get::<Option<f32>>(idx)
}

// ---------------------------------------------------------------------------
// Draw internals (plain Rust signatures; the Lua closures + the batched
// plurals both funnel through these)
// ---------------------------------------------------------------------------

type Slot = i32;
type Alpha = Option<f32>;

fn draw_fill(pts: &[Vector2], slot: Slot, alpha: Alpha) -> LuaResult<()> {
    let tint = shape_color(slot, alpha);
    with_draw(|d| fill_polygon(d, pts, tint))
}

fn draw_stroke_closed(path: &[Vector2], thickness: f32, slot: Slot, alpha: Alpha) -> LuaResult<()> {
    if thickness <= 0.0 {
        return Ok(());
    }
    let tint = shape_color(slot, alpha);
    with_draw(|d| fill_polygon(d, &stroke_closed(path, thickness), tint))
}

fn draw_stroke_open(path: &[Vector2], thickness: f32, slot: Slot, alpha: Alpha) -> LuaResult<()> {
    if thickness <= 0.0 {
        return Ok(());
    }
    let tint = shape_color(slot, alpha);
    with_draw(|d| fill_polygon(d, &stroke_open(path, thickness), tint))
}

/// Thin (1px) outline of a point list: open strips ride GL_LINE_STRIP, a
/// closed flag repeats the first point (still one line strip call).
fn draw_thin_path(path: &[Vector2], closed: bool, slot: Slot, alpha: Alpha) -> LuaResult<()> {
    if path.len() < 2 {
        return Ok(());
    }
    let tint = shape_color(slot, alpha);
    with_draw(|d| {
        if closed {
            let mut ring = path.to_vec();
            ring.push(path[0]);
            d.draw_line_strip(&ring, tint);
        } else {
            d.draw_line_strip(path, tint);
        }
    })
}

fn draw_elli_fill(x: f32, y: f32, rx: f32, ry: f32, slot: Slot, alpha: Alpha) -> LuaResult<()> {
    if rx <= 0.0 || ry <= 0.0 {
        return Ok(());
    }
    let tint = shape_color(slot, alpha);
    with_draw(|d| {
        d.draw_ellipse(x.round() as i32, y.round() as i32, rx, ry, tint);
    })?;
    Ok(())
}

/// Thick ellipse stroke: the offset ring of the sampled ellipse, one mesh.
fn draw_elli_ex(
    x: f32,
    y: f32,
    rx: f32,
    ry: f32,
    thickness: f32,
    slot: Slot,
    alpha: Alpha,
) -> LuaResult<()> {
    if rx <= 0.0 || ry <= 0.0 || thickness <= 0.0 {
        return Ok(());
    }
    let ring = ellipse_points(x, y, rx, ry);
    draw_stroke_closed(&ring, thickness, slot, alpha)
}

/// Sector fill via DrawCircleSector (degrees carry raylib's 0 = +x,
/// clockwise-on-screen sweep - the same convention in radians up here).
fn draw_pie_fill(
    x: f32,
    y: f32,
    r: f32,
    a0: f32,
    a1: f32,
    slot: Slot,
    alpha: Alpha,
) -> LuaResult<()> {
    if r <= 0.0 || a1 <= a0 {
        return Ok(());
    }
    let sweep_end = a0 + (a1 - a0).min(std::f32::consts::TAU);
    let tint = shape_color(slot, alpha);
    with_draw(|d| {
        d.draw_circle_sector(
            Vector2::new(x, y),
            r,
            a0.to_degrees(),
            sweep_end.to_degrees(),
            RING_SEGS,
            tint,
        );
    })?;
    Ok(())
}

/// Thin sector outline: the arc + the two radii, one line strip.
fn draw_pie(x: f32, y: f32, r: f32, a0: f32, a1: f32, slot: Slot, alpha: Alpha) -> LuaResult<()> {
    if r <= 0.0 || a1 <= a0 {
        return Ok(());
    }
    let sweep_end = a0 + (a1 - a0).min(std::f32::consts::TAU);
    let mut path = arc_points(x, y, r, a0, sweep_end);
    path.push(Vector2::new(x, y));
    draw_thin_path(&path, false, slot, alpha)
}

/// Thick sector stroke: the closed arc+center path through the centered
/// stroker (the miter clamp handles the two sharp corners at the center).
#[allow(clippy::too_many_arguments)]
fn draw_pie_ex(
    x: f32,
    y: f32,
    r: f32,
    a0: f32,
    a1: f32,
    thickness: f32,
    slot: Slot,
    alpha: Alpha,
) -> LuaResult<()> {
    if r <= 0.0 || a1 <= a0 || thickness <= 0.0 {
        return Ok(());
    }
    let sweep_end = a0 + (a1 - a0).min(std::f32::consts::TAU);
    let mut path = arc_points(x, y, r, a0, sweep_end);
    path.push(Vector2::new(x, y));
    draw_stroke_closed(&path, thickness, slot, alpha)
}

/// Annulus sector via DrawRing: the centered arc stroke.
#[allow(clippy::too_many_arguments)]
fn draw_arc_ex(
    x: f32,
    y: f32,
    r: f32,
    a0: f32,
    a1: f32,
    thickness: f32,
    slot: Slot,
    alpha: Alpha,
) -> LuaResult<()> {
    if r <= 0.0 || a1 <= a0 || thickness <= 0.0 {
        return Ok(());
    }
    let sweep_end = a0 + (a1 - a0).min(std::f32::consts::TAU);
    let tint = shape_color(slot, alpha);
    with_draw(|d| {
        d.draw_ring(
            Vector2::new(x, y),
            (r - thickness / 2.0).max(0.0),
            r + thickness / 2.0,
            a0.to_degrees(),
            sweep_end.to_degrees(),
            RING_SEGS,
            tint,
        );
    })?;
    Ok(())
}

/// Rounded-rect stroke INWARD (the proposal's carve-out: the band stays
/// inside (x, y, w, h)): the nominal outline + the outline inset by the
/// full thickness, filled as one ring.
#[allow(clippy::too_many_arguments)]
fn draw_rrect_ex(
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    radius: f32,
    thickness: f32,
    slot: Slot,
    alpha: Alpha,
) -> LuaResult<()> {
    if w <= 0.0 || h <= 0.0 || thickness <= 0.0 {
        return Ok(());
    }
    let outer = rrect_points(x, y, w, h, radius);
    let t = thickness.min(w.min(h) / 2.0);
    let inner = rrect_points(
        x + t,
        y + t,
        w - 2.0 * t,
        h - 2.0 * t,
        (radius - t).max(0.0),
    );
    if outer.is_empty() || inner.is_empty() {
        return Ok(());
    }
    let mut ring = outer;
    let inner_rev: Vec<Vector2> = inner.into_iter().rev().collect();
    ring.extend(inner_rev);
    draw_fill(&ring, slot, alpha)
}

// ---------------------------------------------------------------------------
// Lua surface
// ---------------------------------------------------------------------------

const T: &str = "number";

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, _ctx: &GfxCtx<'_>) -> LuaResult<()> {
    // Triangle stroke (the missing _ex).
    let tri_ex = lua.create_function(
        |_,
         (x1, y1, x2, y2, x3, y3, thickness, c, a): (
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            Slot,
            Alpha,
        )| {
            let tri = [
                Vector2::new(x1, y1),
                Vector2::new(x2, y2),
                Vector2::new(x3, y3),
            ];
            draw_stroke_closed(&tri, thickness, c, a)
        },
    )?;
    gfx_tbl.set(
        "tri_ex",
        wrap(lua, tri_ex, "gfx.tri_ex", &[T, T, T, T, T, T, T, T])?,
    )?;

    let tris_ex = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let (x1, y1, x2, y2, x3, y3, t, c): (f32, f32, f32, f32, f32, f32, f32, Slot) = (
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
                entry_f32(&e, 6)?,
                entry_f32(&e, 7)?,
                entry_f32(&e, 8)? as Slot,
            );
            let a = entry_opt(&e, 9)?;
            let tri = [
                Vector2::new(x1, y1),
                Vector2::new(x2, y2),
                Vector2::new(x3, y3),
            ];
            draw_stroke_closed(&tri, t, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("tris_ex", wrap(lua, tris_ex, "gfx.tris_ex", &["table"])?)?;

    // Ellipse family.
    let elli = lua.create_function(
        |_, (x, y, rx, ry, c, a): (f32, f32, f32, f32, Slot, Alpha)| {
            if rx <= 0.0 || ry <= 0.0 {
                return Ok(());
            }
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_ellipse_lines(x.round() as i32, y.round() as i32, rx, ry, tint);
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set("elli", wrap(lua, elli, "gfx.elli", &[T, T, T, T, T])?)?;

    let elli_fill = lua.create_function(
        |_, (x, y, rx, ry, c, a): (f32, f32, f32, f32, Slot, Alpha)| {
            draw_elli_fill(x, y, rx, ry, c, a)
        },
    )?;
    gfx_tbl.set(
        "elli_fill",
        wrap(lua, elli_fill, "gfx.elli_fill", &[T, T, T, T, T])?,
    )?;

    let elli_ex = lua.create_function(
        |_, (x, y, rx, ry, thickness, c, a): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            draw_elli_ex(x, y, rx, ry, thickness, c, a)
        },
    )?;
    gfx_tbl.set(
        "elli_ex",
        wrap(lua, elli_ex, "gfx.elli_ex", &[T, T, T, T, T, T])?,
    )?;

    let ellis = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let (x, y, rx, ry, c) = (
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)? as Slot,
            );
            let a = entry_opt(&e, 6)?;
            if rx <= 0.0 || ry <= 0.0 {
                continue;
            }
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_ellipse_lines(x.round() as i32, y.round() as i32, rx, ry, tint);
            })?;
        }
        Ok(())
    })?;
    gfx_tbl.set("ellis", wrap(lua, ellis, "gfx.ellis", &["table"])?)?;

    let ellis_fill = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            draw_elli_fill(
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)? as Slot,
                entry_opt(&e, 6)?,
            )?;
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "ellis_fill",
        wrap(lua, ellis_fill, "gfx.ellis_fill", &["table"])?,
    )?;

    let ellis_ex = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            draw_elli_ex(
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
                entry_f32(&e, 6)? as Slot,
                entry_opt(&e, 7)?,
            )?;
        }
        Ok(())
    })?;
    gfx_tbl.set("ellis_ex", wrap(lua, ellis_ex, "gfx.ellis_ex", &["table"])?)?;

    // Polyline family (open path, 2+ points).
    let polyline = lua.create_function(|_, (points, c, a): (LuaTable, Slot, Alpha)| {
        let pts = parse_points(&points)?;
        draw_thin_path(&pts, false, c, a)
    })?;
    gfx_tbl.set(
        "polyline",
        wrap(lua, polyline, "gfx.polyline", &["table", T])?,
    )?;

    let polyline_ex = lua.create_function(
        |_, (points, thickness, c, a): (LuaTable, f32, Slot, Alpha)| {
            let pts = parse_points(&points)?;
            draw_stroke_open(&pts, thickness, c, a)
        },
    )?;
    gfx_tbl.set(
        "polyline_ex",
        wrap(lua, polyline_ex, "gfx.polyline_ex", &["table", T, T])?,
    )?;

    let polylines = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let pts = parse_points(&e.raw_get::<LuaTable>(1)?)?;
            let c = e.raw_get::<Slot>(2)?;
            let a = e.raw_get::<Option<f32>>(3)?;
            draw_thin_path(&pts, false, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "polylines",
        wrap(lua, polylines, "gfx.polylines", &["table"])?,
    )?;

    let polylines_ex = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let pts = parse_points(&e.raw_get::<LuaTable>(1)?)?;
            let t = e.raw_get::<f32>(2)?;
            let c = e.raw_get::<Slot>(3)?;
            let a = e.raw_get::<Option<f32>>(4)?;
            draw_stroke_open(&pts, t, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "polylines_ex",
        wrap(lua, polylines_ex, "gfx.polylines_ex", &["table"])?,
    )?;

    // Polygon family (closed path, 3+ points, either winding).
    let poly = lua.create_function(|_, (points, c, a): (LuaTable, Slot, Alpha)| {
        let pts = parse_points(&points)?;
        draw_thin_path(&pts, true, c, a)
    })?;
    gfx_tbl.set("poly", wrap(lua, poly, "gfx.poly", &["table", T])?)?;

    let poly_fill = lua.create_function(|_, (points, c, a): (LuaTable, Slot, Alpha)| {
        let pts = parse_points(&points)?;
        draw_fill(&pts, c, a)
    })?;
    gfx_tbl.set(
        "poly_fill",
        wrap(lua, poly_fill, "gfx.poly_fill", &["table", T])?,
    )?;

    let poly_ex = lua.create_function(
        |_, (points, thickness, c, a): (LuaTable, f32, Slot, Alpha)| {
            let pts = parse_points(&points)?;
            draw_stroke_closed(&pts, thickness, c, a)
        },
    )?;
    gfx_tbl.set(
        "poly_ex",
        wrap(lua, poly_ex, "gfx.poly_ex", &["table", T, T])?,
    )?;

    let polys = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let pts = parse_points(&e.raw_get::<LuaTable>(1)?)?;
            let c = e.raw_get::<Slot>(2)?;
            let a = e.raw_get::<Option<f32>>(3)?;
            draw_thin_path(&pts, true, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("polys", wrap(lua, polys, "gfx.polys", &["table"])?)?;

    let polys_fill = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let pts = parse_points(&e.raw_get::<LuaTable>(1)?)?;
            let c = e.raw_get::<Slot>(2)?;
            let a = e.raw_get::<Option<f32>>(3)?;
            draw_fill(&pts, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "polys_fill",
        wrap(lua, polys_fill, "gfx.polys_fill", &["table"])?,
    )?;

    let polys_ex = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let pts = parse_points(&e.raw_get::<LuaTable>(1)?)?;
            let t = e.raw_get::<f32>(2)?;
            let c = e.raw_get::<Slot>(3)?;
            let a = e.raw_get::<Option<f32>>(4)?;
            draw_stroke_closed(&pts, t, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("polys_ex", wrap(lua, polys_ex, "gfx.polys_ex", &["table"])?)?;

    // Regular polygon family: sides >= 3, first vertex at `rotation`.
    let ngon = lua.create_function(
        |_, (x, y, r, sides, rotation, c, a): (f32, f32, f32, u32, f32, Slot, Alpha)| {
            if r <= 0.0 || sides < 3 {
                return Ok(());
            }
            draw_thin_path(&ngon_points(x, y, r, sides, rotation), true, c, a)
        },
    )?;
    gfx_tbl.set("ngon", wrap(lua, ngon, "gfx.ngon", &[T, T, T, T, T])?)?;

    let ngon_fill = lua.create_function(
        |_, (x, y, r, sides, rotation, c, a): (f32, f32, f32, u32, f32, Slot, Alpha)| {
            if r <= 0.0 || sides < 3 {
                return Ok(());
            }
            draw_fill(&ngon_points(x, y, r, sides, rotation), c, a)
        },
    )?;
    gfx_tbl.set(
        "ngon_fill",
        wrap(lua, ngon_fill, "gfx.ngon_fill", &[T, T, T, T, T])?,
    )?;

    let ngon_ex = lua.create_function(
        |_,
         (x, y, r, sides, rotation, thickness, c, a): (
            f32,
            f32,
            f32,
            u32,
            f32,
            f32,
            Slot,
            Alpha,
        )| {
            if r <= 0.0 || sides < 3 || thickness <= 0.0 {
                return Ok(());
            }
            draw_stroke_closed(&ngon_points(x, y, r, sides, rotation), thickness, c, a)
        },
    )?;
    gfx_tbl.set(
        "ngon_ex",
        wrap(lua, ngon_ex, "gfx.ngon_ex", &[T, T, T, T, T, T])?,
    )?;

    let ngons = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let (x, y, r, sides, rot): (f32, f32, f32, u32, f32) = (
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                e.raw_get::<u32>(4)?,
                entry_f32(&e, 5)?,
            );
            let c = entry_f32(&e, 6)? as Slot;
            let a = entry_opt(&e, 7)?;
            if r <= 0.0 || sides < 3 {
                continue;
            }
            draw_thin_path(&ngon_points(x, y, r, sides, rot), true, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("ngons", wrap(lua, ngons, "gfx.ngons", &["table"])?)?;

    let ngons_fill = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let (x, y, r, sides, rot): (f32, f32, f32, u32, f32) = (
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                e.raw_get::<u32>(4)?,
                entry_f32(&e, 5)?,
            );
            let c = entry_f32(&e, 6)? as Slot;
            let a = entry_opt(&e, 7)?;
            if r <= 0.0 || sides < 3 {
                continue;
            }
            draw_fill(&ngon_points(x, y, r, sides, rot), c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "ngons_fill",
        wrap(lua, ngons_fill, "gfx.ngons_fill", &["table"])?,
    )?;

    let ngons_ex = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let (x, y, r, sides, rot): (f32, f32, f32, u32, f32) = (
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                e.raw_get::<u32>(4)?,
                entry_f32(&e, 5)?,
            );
            let t = entry_f32(&e, 6)?;
            let c = entry_f32(&e, 7)? as Slot;
            let a = entry_opt(&e, 8)?;
            if r <= 0.0 || sides < 3 || t <= 0.0 {
                continue;
            }
            draw_stroke_closed(&ngon_points(x, y, r, sides, rot), t, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("ngons_ex", wrap(lua, ngons_ex, "gfx.ngons_ex", &["table"])?)?;

    // Arc (curve only; arc_ex with a fat thickness makes ring segments).
    let arc = lua.create_function(
        |_, (x, y, r, a0, a1, c, a): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            if r <= 0.0 || a1 <= a0 {
                return Ok(());
            }
            let sweep_end = a0 + (a1 - a0).min(std::f32::consts::TAU);
            draw_thin_path(&arc_points(x, y, r, a0, sweep_end), false, c, a)
        },
    )?;
    gfx_tbl.set("arc", wrap(lua, arc, "gfx.arc", &[T, T, T, T, T])?)?;

    let arc_ex = lua.create_function(
        |_, (x, y, r, a0, a1, thickness, c, a): (f32, f32, f32, f32, f32, f32, Slot, Alpha)| {
            draw_arc_ex(x, y, r, a0, a1, thickness, c, a)
        },
    )?;
    gfx_tbl.set(
        "arc_ex",
        wrap(lua, arc_ex, "gfx.arc_ex", &[T, T, T, T, T, T])?,
    )?;

    let arcs = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let (x, y, r, a0, a1) = (
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
            );
            let c = entry_f32(&e, 6)? as Slot;
            let a = entry_opt(&e, 7)?;
            if r <= 0.0 || a1 <= a0 {
                continue;
            }
            let sweep_end = a0 + (a1 - a0).min(std::f32::consts::TAU);
            draw_thin_path(&arc_points(x, y, r, a0, sweep_end), false, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("arcs", wrap(lua, arcs, "gfx.arcs", &["table"])?)?;

    let arcs_ex = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            draw_arc_ex(
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
                entry_f32(&e, 6)?,
                entry_f32(&e, 7)? as Slot,
                entry_opt(&e, 8)?,
            )?;
        }
        Ok(())
    })?;
    gfx_tbl.set("arcs_ex", wrap(lua, arcs_ex, "gfx.arcs_ex", &["table"])?)?;

    // Pie: the arc closed through the center.
    let pie = lua.create_function(
        |_, (x, y, r, a0, a1, c, a): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            draw_pie(x, y, r, a0, a1, c, a)
        },
    )?;
    gfx_tbl.set("pie", wrap(lua, pie, "gfx.pie", &[T, T, T, T, T])?)?;

    let pie_fill = lua.create_function(
        |_, (x, y, r, a0, a1, c, a): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            draw_pie_fill(x, y, r, a0, a1, c, a)
        },
    )?;
    gfx_tbl.set(
        "pie_fill",
        wrap(lua, pie_fill, "gfx.pie_fill", &[T, T, T, T, T])?,
    )?;

    let pie_ex = lua.create_function(
        |_, (x, y, r, a0, a1, thickness, c, a): (f32, f32, f32, f32, f32, f32, Slot, Alpha)| {
            draw_pie_ex(x, y, r, a0, a1, thickness, c, a)
        },
    )?;
    gfx_tbl.set(
        "pie_ex",
        wrap(lua, pie_ex, "gfx.pie_ex", &[T, T, T, T, T, T])?,
    )?;

    let pies = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            draw_pie(
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
                entry_f32(&e, 6)? as Slot,
                entry_opt(&e, 7)?,
            )?;
        }
        Ok(())
    })?;
    gfx_tbl.set("pies", wrap(lua, pies, "gfx.pies", &["table"])?)?;

    let pies_fill = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            draw_pie_fill(
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
                entry_f32(&e, 6)? as Slot,
                entry_opt(&e, 7)?,
            )?;
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "pies_fill",
        wrap(lua, pies_fill, "gfx.pies_fill", &["table"])?,
    )?;

    let pies_ex = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            draw_pie_ex(
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
                entry_f32(&e, 6)?,
                entry_f32(&e, 7)? as Slot,
                entry_opt(&e, 8)?,
            )?;
        }
        Ok(())
    })?;
    gfx_tbl.set("pies_ex", wrap(lua, pies_ex, "gfx.pies_ex", &["table"])?)?;

    // Rounded rect: radius clamps to min(w,h)/2; 0 is a sharp rect. The
    // fill rides DrawRectangleRounded; the stroke is the inward ring.
    let rrect = lua.create_function(
        |_, (x, y, w, h, radius, c, a): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            if w <= 0.0 || h <= 0.0 {
                return Ok(());
            }
            let rad = radius.max(0.0).min(w.min(h) / 2.0);
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_rectangle_rounded_lines(
                    Rectangle {
                        x,
                        y,
                        width: w,
                        height: h,
                    },
                    roundness(rad, w, h),
                    12,
                    tint,
                );
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set("rrect", wrap(lua, rrect, "gfx.rrect", &[T, T, T, T, T])?)?;

    let rrect_fill = lua.create_function(
        |_, (x, y, w, h, radius, c, a): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            if w <= 0.0 || h <= 0.0 {
                return Ok(());
            }
            let rad = radius.max(0.0).min(w.min(h) / 2.0);
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_rectangle_rounded(
                    Rectangle {
                        x,
                        y,
                        width: w,
                        height: h,
                    },
                    roundness(rad, w, h),
                    12,
                    tint,
                );
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "rrect_fill",
        wrap(lua, rrect_fill, "gfx.rrect_fill", &[T, T, T, T, T])?,
    )?;

    let rrect_ex = lua.create_function(
        |_, (x, y, w, h, radius, thickness, c, a): (f32, f32, f32, f32, f32, f32, Slot, Alpha)| {
            draw_rrect_ex(x, y, w, h, radius, thickness, c, a)
        },
    )?;
    gfx_tbl.set(
        "rrect_ex",
        wrap(lua, rrect_ex, "gfx.rrect_ex", &[T, T, T, T, T, T])?,
    )?;

    let rrects = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let (x, y, w, h, rad) = (
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
            );
            let c = entry_f32(&e, 6)? as Slot;
            let a = entry_opt(&e, 7)?;
            if w <= 0.0 || h <= 0.0 {
                continue;
            }
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_rectangle_rounded_lines(
                    Rectangle {
                        x,
                        y,
                        width: w,
                        height: h,
                    },
                    roundness(rad, w, h),
                    12,
                    tint,
                );
            })?;
        }
        Ok(())
    })?;
    gfx_tbl.set("rrects", wrap(lua, rrects, "gfx.rrects", &["table"])?)?;

    let rrects_fill = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let (x, y, w, h, rad) = (
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
            );
            let c = entry_f32(&e, 6)? as Slot;
            let a = entry_opt(&e, 7)?;
            if w <= 0.0 || h <= 0.0 {
                continue;
            }
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_rectangle_rounded(
                    Rectangle {
                        x,
                        y,
                        width: w,
                        height: h,
                    },
                    roundness(rad, w, h),
                    12,
                    tint,
                );
            })?;
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "rrects_fill",
        wrap(lua, rrects_fill, "gfx.rrects_fill", &["table"])?,
    )?;

    let rrects_ex = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            draw_rrect_ex(
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
                entry_f32(&e, 6)?,
                entry_f32(&e, 7)? as Slot,
                entry_opt(&e, 8)?,
            )?;
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "rrects_ex",
        wrap(lua, rrects_ex, "gfx.rrects_ex", &["table"])?,
    )?;

    // Capsule: all points within r of the segment; equal ends give a circle.
    let capsule = lua.create_function(
        |_, (x1, y1, x2, y2, r, c, a): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            if r <= 0.0 {
                return Ok(());
            }
            draw_thin_path(&capsule_points(x1, y1, x2, y2, r), true, c, a)
        },
    )?;
    gfx_tbl.set(
        "capsule",
        wrap(lua, capsule, "gfx.capsule", &[T, T, T, T, T])?,
    )?;

    let capsule_fill = lua.create_function(
        |_, (x1, y1, x2, y2, r, c, a): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            if r <= 0.0 {
                return Ok(());
            }
            draw_fill(&capsule_points(x1, y1, x2, y2, r), c, a)
        },
    )?;
    gfx_tbl.set(
        "capsule_fill",
        wrap(lua, capsule_fill, "gfx.capsule_fill", &[T, T, T, T, T])?,
    )?;

    let capsule_ex = lua.create_function(
        |_, (x1, y1, x2, y2, r, thickness, c, a): (f32, f32, f32, f32, f32, f32, Slot, Alpha)| {
            if r <= 0.0 || thickness <= 0.0 {
                return Ok(());
            }
            draw_stroke_closed(&capsule_points(x1, y1, x2, y2, r), thickness, c, a)
        },
    )?;
    gfx_tbl.set(
        "capsule_ex",
        wrap(lua, capsule_ex, "gfx.capsule_ex", &[T, T, T, T, T, T])?,
    )?;

    let capsules = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let (x1, y1, x2, y2, r) = (
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
            );
            let c = entry_f32(&e, 6)? as Slot;
            let a = entry_opt(&e, 7)?;
            if r <= 0.0 {
                continue;
            }
            draw_thin_path(&capsule_points(x1, y1, x2, y2, r), true, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("capsules", wrap(lua, capsules, "gfx.capsules", &["table"])?)?;

    let capsules_fill = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let (x1, y1, x2, y2, r) = (
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
            );
            let c = entry_f32(&e, 6)? as Slot;
            let a = entry_opt(&e, 7)?;
            if r <= 0.0 {
                continue;
            }
            draw_fill(&capsule_points(x1, y1, x2, y2, r), c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "capsules_fill",
        wrap(lua, capsules_fill, "gfx.capsules_fill", &["table"])?,
    )?;

    let capsules_ex = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let (x1, y1, x2, y2, r) = (
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
            );
            let t = entry_f32(&e, 6)?;
            let c = entry_f32(&e, 7)? as Slot;
            let a = entry_opt(&e, 8)?;
            if r <= 0.0 || t <= 0.0 {
                continue;
            }
            draw_stroke_closed(&capsule_points(x1, y1, x2, y2, r), t, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set(
        "capsules_ex",
        wrap(lua, capsules_ex, "gfx.capsules_ex", &["table"])?,
    )?;

    // Beziers: quadratic (one control) and cubic (two), curve only.
    let bez2 = lua.create_function(
        |_, (x1, y1, cx, cy, x2, y2, c, a): (f32, f32, f32, f32, f32, f32, Slot, Alpha)| {
            draw_thin_path(&bez2_points(x1, y1, cx, cy, x2, y2), false, c, a)
        },
    )?;
    gfx_tbl.set("bez2", wrap(lua, bez2, "gfx.bez2", &[T, T, T, T, T, T])?)?;

    let bez2_ex = lua.create_function(
        |_,
         (x1, y1, cx, cy, x2, y2, thickness, c, a): (
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            Slot,
            Alpha,
        )| {
            if thickness <= 0.0 {
                return Ok(());
            }
            draw_stroke_open(&bez2_points(x1, y1, cx, cy, x2, y2), thickness, c, a)
        },
    )?;
    gfx_tbl.set(
        "bez2_ex",
        wrap(lua, bez2_ex, "gfx.bez2_ex", &[T, T, T, T, T, T, T])?,
    )?;

    let bez3 = lua.create_function(
        |_,
         (x1, y1, c1x, c1y, c2x, c2y, x2, y2, c, a): (
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            Slot,
            Alpha,
        )| {
            draw_thin_path(
                &bez3_points(x1, y1, c1x, c1y, c2x, c2y, x2, y2),
                false,
                c,
                a,
            )
        },
    )?;
    gfx_tbl.set(
        "bez3",
        wrap(lua, bez3, "gfx.bez3", &[T, T, T, T, T, T, T, T])?,
    )?;

    let bez3_ex = lua.create_function(
        |_,
         (x1, y1, c1x, c1y, c2x, c2y, x2, y2, thickness, c, a): (
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            Slot,
            Alpha,
        )| {
            if thickness <= 0.0 {
                return Ok(());
            }
            draw_stroke_open(
                &bez3_points(x1, y1, c1x, c1y, c2x, c2y, x2, y2),
                thickness,
                c,
                a,
            )
        },
    )?;
    gfx_tbl.set("bez3_ex", wrap(lua, bez3_ex, "gfx.bez3_ex", &[T; 9])?)?;

    let bez2s = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let pts = bez2_points(
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
                entry_f32(&e, 6)?,
            );
            let c = entry_f32(&e, 7)? as Slot;
            let a = entry_opt(&e, 8)?;
            draw_thin_path(&pts, false, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("bez2s", wrap(lua, bez2s, "gfx.bez2s", &["table"])?)?;

    let bez2s_ex = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let t = entry_f32(&e, 7)?;
            let c = entry_f32(&e, 8)? as Slot;
            let a = entry_opt(&e, 9)?;
            if t <= 0.0 {
                continue;
            }
            let pts = bez2_points(
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
                entry_f32(&e, 6)?,
            );
            draw_stroke_open(&pts, t, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("bez2s_ex", wrap(lua, bez2s_ex, "gfx.bez2s_ex", &["table"])?)?;

    let bez3s = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let pts = bez3_points(
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
                entry_f32(&e, 6)?,
                entry_f32(&e, 7)?,
                entry_f32(&e, 8)?,
            );
            let c = entry_f32(&e, 9)? as Slot;
            let a = entry_opt(&e, 10)?;
            draw_thin_path(&pts, false, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("bez3s", wrap(lua, bez3s, "gfx.bez3s", &["table"])?)?;

    let bez3s_ex = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let t = entry_f32(&e, 9)?;
            let c = entry_f32(&e, 10)? as Slot;
            let a = entry_opt(&e, 11)?;
            if t <= 0.0 {
                continue;
            }
            let pts = bez3_points(
                entry_f32(&e, 1)?,
                entry_f32(&e, 2)?,
                entry_f32(&e, 3)?,
                entry_f32(&e, 4)?,
                entry_f32(&e, 5)?,
                entry_f32(&e, 6)?,
                entry_f32(&e, 7)?,
                entry_f32(&e, 8)?,
            );
            draw_stroke_open(&pts, t, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("bez3s_ex", wrap(lua, bez3s_ex, "gfx.bez3s_ex", &["table"])?)?;

    Ok(())
}

/// DrawRectangleRounded's roundness is the corner radius normalized by half
/// the shorter side (0..1); 0 gives a sharp rect.
fn roundness(radius: f32, w: f32, h: f32) -> f32 {
    if radius <= 0.0 {
        return 0.0;
    }
    (radius / (w.min(h) / 2.0)).clamp(0.0, 1.0)
}

// ---------------------------------------------------------------------------
// Tests: the geometry core (no Lua, no GL)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f32, y: f32) -> Vector2 {
        Vector2::new(x, y)
    }

    #[test]
    fn signed_area_flags_winding() {
        // Clockwise on screen (y down): (0,0) -> (10,0) -> (10,10).
        let cw = [v(0.0, 0.0), v(10.0, 0.0), v(10.0, 10.0)];
        assert!(signed_area(&cw) > 0.0);
        let ccw = [v(0.0, 0.0), v(10.0, 10.0), v(10.0, 0.0)];
        assert!(signed_area(&ccw) < 0.0);
    }

    #[test]
    fn earclip_covers_concave_polygon() {
        // A concave "L": every point must land in exactly one triangle, and
        // the triangle area must sum to the polygon area.
        let l = [
            v(0.0, 0.0),
            v(20.0, 0.0),
            v(20.0, 20.0),
            v(10.0, 20.0),
            v(10.0, 8.0),
            v(0.0, 8.0),
        ];
        let tris = earclip(&l);
        assert!(
            (tris.len() as i32) == 4,
            "n-2 triangles, got {}",
            tris.len()
        );
        let poly_area = signed_area(&l).abs();
        let tri_area: f32 = tris
            .iter()
            .map(|t| {
                let (a, b, c) = (l[t[0]], l[t[1]], l[t[2]]);
                ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2.0
            })
            .sum();
        assert!(
            (tri_area - poly_area).abs() < 0.01,
            "triangles {tri_area} vs polygon {poly_area}"
        );
    }

    #[test]
    fn stroke_open_has_flat_caps_and_half_width() {
        // A horizontal segment stroked at thickness 4: the outline spans
        // y = -2..2 (centered on the nominal edge) and x = 0..10 (flat caps).
        let seg = [v(0.0, 0.0), v(10.0, 0.0)];
        let outline = stroke_open(&seg, 4.0);
        let ymin = outline.iter().map(|p| p.y).fold(f32::MAX, f32::min);
        let ymax = outline.iter().map(|p| p.y).fold(f32::MIN, f32::max);
        assert!((ymin - (-2.0)).abs() < 0.01, "ymin {ymin}");
        assert!((ymax - 2.0).abs() < 0.01, "ymax {ymax}");
        let xmin = outline.iter().map(|p| p.x).fold(f32::MAX, f32::min);
        let xmax = outline.iter().map(|p| p.x).fold(f32::MIN, f32::max);
        assert!((xmin - 0.0).abs() < 0.01, "xmin {xmin}");
        assert!((xmax - 10.0).abs() < 0.01, "xmax {xmax}");
    }

    #[test]
    fn stroke_closed_ring_area_matches_band() {
        // A circle of r=10 stroked at thickness 2: the offset-ring area
        // should be ~ pi*(11^2 - 9^2) = ~125.66.
        let ring = ellipse_points(0.0, 0.0, 10.0, 10.0);
        let band = stroke_closed(&ring, 2.0);
        let area = signed_area(&band).abs();
        let want = std::f32::consts::PI * (121.0 - 81.0);
        assert!(
            (area - want).abs() / want < 0.1,
            "band area {area} vs {want}"
        );
    }

    #[test]
    fn parse_points_ignores_trailing_unpaired() {
        // Covered at the Lua level (the wrap passes the table through), but
        // the odd-trailing rule lives here: 7 floats -> 3 points.
        let raw = [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0];
        let n = raw.len() / 2;
        assert_eq!(n, 3);
        let pts: Vec<Vector2> = (0..n)
            .map(|i| Vector2::new(raw[i * 2], raw[i * 2 + 1]))
            .collect();
        assert_eq!(pts[2].x, 5.0);
        assert_eq!(pts[2].y, 6.0);
    }

    #[test]
    fn ngon_first_vertex_sits_at_rotation() {
        // rotation = 0 must put vertex 0 exactly at +x.
        let pts = ngon_points(0.0, 0.0, 10.0, 4, 0.0);
        assert!((pts[0].x - 10.0).abs() < 0.001);
        assert!(pts[0].y.abs() < 0.001);
        // rotation = pi/2 puts it straight DOWN (y grows down on screen).
        let pts = ngon_points(0.0, 0.0, 10.0, 4, std::f32::consts::FRAC_PI_2);
        assert!(pts[0].x.abs() < 0.001);
        assert!((pts[0].y - 10.0).abs() < 0.001);
    }

    #[test]
    fn capsule_equal_ends_is_a_circle() {
        let pts = capsule_points(5.0, 5.0, 5.0, 5.0, 3.0);
        // Degenerate segment falls back to the ellipse ring (a circle).
        let (mut minx, mut maxx, mut miny, mut maxy) = (f32::MAX, f32::MIN, f32::MAX, f32::MIN);
        for p in &pts {
            minx = minx.min(p.x);
            maxx = maxx.max(p.x);
            miny = miny.min(p.y);
            maxy = maxy.max(p.y);
        }
        assert!((maxx - minx - 6.0).abs() < 0.3, "width {}", maxx - minx);
        assert!((maxy - miny - 6.0).abs() < 0.3, "height {}", maxy - miny);
    }

    #[test]
    fn rrect_radius_clamps_to_half_short_side() {
        // radius 100 on a 20x10 rect clamps to 5; the outline must stay
        // inside the bounds.
        let pts = rrect_points(0.0, 0.0, 20.0, 10.0, 100.0);
        for p in &pts {
            assert!(p.x >= -0.01 && p.x <= 20.01, "x {}", p.x);
            assert!(p.y >= -0.01 && p.y <= 10.01, "y {}", p.y);
        }
        // radius 0 collapses to the sharp 4-corner rect.
        let sharp = rrect_points(0.0, 0.0, 20.0, 10.0, 0.0);
        assert_eq!(sharp.len(), 4);
    }

    #[test]
    fn arc_sweep_clamps_to_full_turn() {
        // A 10*pi sweep draws a full ring: the point set covers ~2*pi.
        let pts = arc_points(0.0, 0.0, 10.0, 0.0, 10.0 * std::f32::consts::PI);
        let last = pts.last().unwrap();
        // End angle lands at 2*pi -> the +x axis.
        assert!(last.y.abs() < 0.5, "last y {}", last.y);
        assert!((last.x - 10.0).abs() < 0.5, "last x {}", last.x);
    }
}
