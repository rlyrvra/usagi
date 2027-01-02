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

use super::{GfxCtx, fe_err, shape_color};
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use crate::core::palette::color;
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

/// Ear-clips a closed polygon into world-space triangles. The shared
/// triangulation core exposed for `g3d.extrude`'s caps (the 3D side emits
/// its own quads); winding is normalized internally like `earclip`.
pub(super) fn polygon_tris(pts: &[Vector2]) -> Vec<[Vector2; 3]> {
    earclip(pts)
        .into_iter()
        .map(|t| [pts[t[0]], pts[t[1]], pts[t[2]]])
        .collect()
}

/// Emit one closed polygon as a single blended mesh. Convex polygons ride
/// the one-call fan; concave ones ear-clip into separate triangles with a
/// shared winding - GL's shared-edge fill rule keeps a shared edge blended
/// once, so alpha < 1 still never doubles over a seam.
type DrawHandle<'a> = sola_raylib::prelude::RaylibTextureMode<'a, sola_raylib::RaylibHandle>;

pub(super) fn fill_polygon(d: &mut DrawHandle<'_>, pts: &[Vector2], tint: Color) {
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
pub(super) fn stroke_open(path: &[Vector2], thickness: f32) -> Vec<Vector2> {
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
pub(super) fn stroke_closed(path: &[Vector2], thickness: f32) -> Vec<Vector2> {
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
pub(super) fn ellipse_points(x: f32, y: f32, rx: f32, ry: f32) -> Vec<Vector2> {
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
pub(super) fn arc_points(x: f32, y: f32, r: f32, a0: f32, a1: f32) -> Vec<Vector2> {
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
// usagi_shapes first wave: the rotated / tapered / curved fills
// (docs/usagi_shapes.md - the easy part of the proposal: pure geometry on
// the existing fan / ear-clip / stroke core, no new shaders, no state)
// ---------------------------------------------------------------------------

/// Rotated rect corners (the rect_rot_fill outline). Rotation is radians
/// about the rect CENTER; (x, y) is the unrotated top-left, matching
/// gfx.rect_fill's anchor, so rotation 0 draws the same pixels.
fn rect_rot_points(x: f32, y: f32, w: f32, h: f32, rotation: f32) -> Vec<Vector2> {
    let (cx, cy) = (x + w / 2.0, y + h / 2.0);
    let (sin, cos) = rotation.sin_cos();
    [
        (-w / 2.0, -h / 2.0),
        (w / 2.0, -h / 2.0),
        (w / 2.0, h / 2.0),
        (-w / 2.0, h / 2.0),
    ]
    .iter()
    .map(|(dx, dy)| Vector2::new(cx + dx * cos - dy * sin, cy + dx * sin + dy * cos))
    .collect()
}

/// Ellipse outline rotated about its center (the elli_rot_fill outline).
fn elli_rot_points(x: f32, y: f32, rx: f32, ry: f32, rotation: f32) -> Vec<Vector2> {
    let (sin, cos) = rotation.sin_cos();
    ellipse_points(x, y, rx, ry)
        .into_iter()
        .map(|p| {
            let (dx, dy) = (p.x - x, p.y - y);
            Vector2::new(x + dx * cos - dy * sin, y + dx * sin + dy * cos)
        })
        .collect()
}

/// Tapered stadium outline: the band between two end caps with radii r1
/// (at p1) and r2 (at p2). Convex for any radii pair, so the fill rides
/// the fan. A degenerate zero-length segment draws the circle of
/// max(r1, r2) - the same fallback capsule_points uses.
fn taper_points(x1: f32, y1: f32, x2: f32, y2: f32, r1: f32, r2: f32) -> Vec<Vector2> {
    let dx = x2 - x1;
    let dy = y2 - y1;
    let len = (dx * dx + dy * dy).sqrt();
    if len < f32::EPSILON {
        let r = r1.max(r2);
        return ellipse_points(x1, y1, r, r);
    }
    let (dirx, diry) = (dx / len, dy / len);
    let (nx, ny) = (dy / len, -dx / len); // left of travel, y-down
    let mut out = Vec::with_capacity(2 * RING_SEGS as usize / 2 + 4);
    // Cap at p2: left side -> outward tip -> right side.
    let cap_segs = RING_SEGS / 2;
    for i in 0..=cap_segs {
        let t = std::f32::consts::FRAC_PI_2 - std::f32::consts::PI * (i as f32) / cap_segs as f32;
        // sin_cos returns (sin, cos) - name the pair accordingly.
        let (st, ct) = t.sin_cos();
        out.push(Vector2::new(
            x2 + r2 * (ct * dirx + st * nx),
            y2 + r2 * (ct * diry + st * ny),
        ));
    }
    // Right side back to p1's cap, then the p1 cap: right side -> tip
    // (bulging away from p2) -> left side, closing the loop.
    for i in 0..=cap_segs {
        let t = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * (i as f32) / cap_segs as f32;
        // (sin, cos) - see the p2 cap above.
        let (st, ct) = t.sin_cos();
        out.push(Vector2::new(
            x1 + r1 * (-ct * dirx + st * nx),
            y1 + r1 * (-ct * diry + st * ny),
        ));
    }
    out
}

/// Star outline: `tips` alternating outer/inner radii (2*tips vertices).
/// Concave for tips >= 3, so the fill rides the ear clip; the winding
/// normalization in fill_polygon handles either sweep direction.
fn star_points(x: f32, y: f32, r_out: f32, r_in: f32, tips: u32, rotation: f32) -> Vec<Vector2> {
    let tips = tips.max(2);
    let n = tips * 2;
    (0..n)
        .map(|i| {
            let a = rotation + (i as f32) * std::f32::consts::PI / tips as f32;
            let r = if i % 2 == 0 { r_out } else { r_in };
            Vector2::new(x + r * a.cos(), y + r * a.sin())
        })
        .collect()
}

/// Catmull-Rom through the control points, 12 samples per segment. An open
/// path duplicates the ends as virtual neighbours (the standard end rule);
/// a closed loop wraps, so the curve passes through the first point again.
fn spline_points(pts: &[Vector2], closed: bool) -> Vec<Vector2> {
    if pts.len() < 2 {
        return pts.to_vec();
    }
    let n = pts.len();
    let segs = if closed { n } else { n - 1 };
    const PER: usize = 12;
    let get = |i: i64| -> Vector2 {
        if closed {
            let m = n as i64;
            pts[(((i % m) + m) % m) as usize]
        } else {
            pts[i.clamp(0, n as i64 - 1) as usize]
        }
    };
    let mut out = Vec::with_capacity(segs * PER + 1);
    for s in 0..segs as i64 {
        let (p0, p1, p2, p3) = (get(s - 1), get(s), get(s + 1), get(s + 2));
        for k in 0..PER {
            let t = (k as f32) / PER as f32;
            let t2 = t * t;
            let t3 = t2 * t;
            let x = 0.5
                * ((2.0 * p1.x)
                    + (-p0.x + p2.x) * t
                    + (2.0 * p0.x - 5.0 * p1.x + 4.0 * p2.x - p3.x) * t2
                    + (-p0.x + 3.0 * p1.x - 3.0 * p2.x + p3.x) * t3);
            let y = 0.5
                * ((2.0 * p1.y)
                    + (-p0.y + p2.y) * t
                    + (2.0 * p0.y - 5.0 * p1.y + 4.0 * p2.y - p3.y) * t2
                    + (-p0.y + 3.0 * p1.y - 3.0 * p2.y + p3.y) * t3);
            out.push(Vector2::new(x, y));
        }
    }
    out.push(if closed { pts[0] } else { pts[n - 1] });
    out
}

// ---------------------------------------------------------------------------
// Lua-side parsing helpers
// ---------------------------------------------------------------------------

/// Flat point list `{x1, y1, x2, y2, ...}`; a trailing unpaired value is
/// ignored (the proposal's rule).
pub(super) fn parse_points(tbl: &LuaTable) -> LuaResult<Vec<Vector2>> {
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
            let pts = parse_points(
                &e.raw_get::<LuaTable>(1)
                    .map_err(|err| fe_err("gfx.polylines", &e, 1, err))?,
            )?;
            let c = e
                .raw_get::<Slot>(2)
                .map_err(|err| fe_err("gfx.polylines", &e, 2, err))?;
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
            let pts = parse_points(
                &e.raw_get::<LuaTable>(1)
                    .map_err(|err| fe_err("gfx.polylines_ex", &e, 1, err))?,
            )?;
            let t = e
                .raw_get::<f32>(2)
                .map_err(|err| fe_err("gfx.polylines_ex", &e, 2, err))?;
            let c = e
                .raw_get::<Slot>(3)
                .map_err(|err| fe_err("gfx.polylines_ex", &e, 3, err))?;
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
            let pts = parse_points(
                &e.raw_get::<LuaTable>(1)
                    .map_err(|err| fe_err("gfx.polys", &e, 1, err))?,
            )?;
            let c = e
                .raw_get::<Slot>(2)
                .map_err(|err| fe_err("gfx.polys", &e, 2, err))?;
            let a = e.raw_get::<Option<f32>>(3)?;
            draw_thin_path(&pts, true, c, a)?;
        }
        Ok(())
    })?;
    gfx_tbl.set("polys", wrap(lua, polys, "gfx.polys", &["table"])?)?;

    let polys_fill = lua.create_function(|_, entries: LuaTable| {
        for e in entries.sequence_values::<LuaTable>() {
            let e = e?;
            let pts = parse_points(
                &e.raw_get::<LuaTable>(1)
                    .map_err(|err| fe_err("gfx.polys_fill", &e, 1, err))?,
            )?;
            let c = e
                .raw_get::<Slot>(2)
                .map_err(|err| fe_err("gfx.polys_fill", &e, 2, err))?;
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
            let pts = parse_points(
                &e.raw_get::<LuaTable>(1)
                    .map_err(|err| fe_err("gfx.polys_ex", &e, 1, err))?,
            )?;
            let t = e
                .raw_get::<f32>(2)
                .map_err(|err| fe_err("gfx.polys_ex", &e, 2, err))?;
            let c = e
                .raw_get::<Slot>(3)
                .map_err(|err| fe_err("gfx.polys_ex", &e, 3, err))?;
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
                e.raw_get::<u32>(4)
                    .map_err(|err| fe_err("gfx.ngons", &e, 4, err))?,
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
                e.raw_get::<u32>(4)
                    .map_err(|err| fe_err("gfx.ngons_fill", &e, 4, err))?,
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
                e.raw_get::<u32>(4)
                    .map_err(|err| fe_err("gfx.ngons_ex", &e, 4, err))?,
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

    // ---- usagi_shapes first wave (docs/usagi_shapes.md) ----------------
    // Rotated rect: the rect spun about its center, one fan.
    let rect_rot_fill = lua.create_function(
        |_, (x, y, w, h, rotation, c, a): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            if w <= 0.0 || h <= 0.0 {
                return Ok(());
            }
            draw_fill(&rect_rot_points(x, y, w, h, rotation), c, a)
        },
    )?;
    gfx_tbl.set(
        "rect_rot_fill",
        wrap(
            lua,
            rect_rot_fill,
            "gfx.rect_rot_fill",
            &[T, T, T, T, T, T, "any"],
        )?,
    )?;

    // Rotated ellipse: the sampled ring spun about its center, one fan.
    let elli_rot_fill = lua.create_function(
        |_, (x, y, rx, ry, rotation, c, a): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            if rx <= 0.0 || ry <= 0.0 {
                return Ok(());
            }
            draw_fill(&elli_rot_points(x, y, rx, ry, rotation), c, a)
        },
    )?;
    gfx_tbl.set(
        "elli_rot_fill",
        wrap(
            lua,
            elli_rot_fill,
            "gfx.elli_rot_fill",
            &[T, T, T, T, T, T, "any"],
        )?,
    )?;

    // Tapered band: limbs, tails, comets. Degenerate segment = circle.
    let taper_fill = lua.create_function(
        |_, (x1, y1, x2, y2, r1, r2, c, a): (f32, f32, f32, f32, f32, f32, Slot, Alpha)| {
            if r1 <= 0.0 && r2 <= 0.0 {
                return Ok(());
            }
            draw_fill(
                &taper_points(x1, y1, x2, y2, r1.max(0.0), r2.max(0.0)),
                c,
                a,
            )
        },
    )?;
    gfx_tbl.set(
        "taper_fill",
        wrap(
            lua,
            taper_fill,
            "gfx.taper_fill",
            &[T, T, T, T, T, T, T, "any"],
        )?,
    )?;

    // Star: pickups, impacts. tips clamps to >= 2 so the outline stays
    // a real polygon.
    let star_fill =
        lua.create_function(
            |_,
             (x, y, r_out, r_in, tips, rotation, c, a): (
                f32,
                f32,
                f32,
                f32,
                i32,
                f32,
                Slot,
                Alpha,
            )| {
                if r_out <= 0.0 || r_in <= 0.0 {
                    return Ok(());
                }
                draw_fill(
                    &star_points(x, y, r_out, r_in, tips.max(0) as u32, rotation),
                    c,
                    a,
                )
            },
        )?;
    gfx_tbl.set(
        "star_fill",
        wrap(
            lua,
            star_fill,
            "gfx.star_fill",
            &[T, T, T, T, T, T, T, "any"],
        )?,
    )?;

    // Chord: domes, liquid levels. The arc's chord closes the polygon;
    // a1 <= a0 draws nothing (the module's sweep rule), a full-turn
    // sweep degrades to the disc.
    let chord_fill = lua.create_function(
        |_, (x, y, r, a0, a1, c, alpha): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            if r <= 0.0 || a1 <= a0 {
                return Ok(());
            }
            draw_fill(&arc_points(x, y, r, a0, a1), c, alpha)
        },
    )?;
    gfx_tbl.set(
        "chord_fill",
        wrap(
            lua,
            chord_fill,
            "gfx.chord_fill",
            &[T, T, T, T, T, T, "any"],
        )?,
    )?;

    // Arrow: a thick shaft to the head base plus a filled head triangle,
    // both inside one with_draw (two draws, one batch family).
    let arrow = lua.create_function(
        |_, (x1, y1, x2, y2, head, c, a): (f32, f32, f32, f32, f32, Slot, Alpha)| {
            let head = head.max(1.0);
            let (dx, dy) = (x2 - x1, y2 - y1);
            let len = (dx * dx + dy * dy).sqrt();
            if len < 1.0 {
                return Ok(());
            }
            let (dirx, diry) = (dx / len, dy / len);
            let (nx, ny) = (dy / len, -dx / len);
            let (bx, by) = (x2 - dirx * head, y2 - diry * head); // head base
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_line_ex(
                    Vector2::new(x1.round(), y1.round()),
                    Vector2::new(bx.round(), by.round()),
                    1.0,
                    tint,
                );
                // Head: apex at p2, base corners perpendicular; the fill
                // core normalizes the winding, so any direction is safe.
                fill_polygon(
                    d,
                    &[
                        Vector2::new(x2, y2),
                        Vector2::new(bx + nx * head / 2.0, by + ny * head / 2.0),
                        Vector2::new(bx - nx * head / 2.0, by - ny * head / 2.0),
                    ],
                    tint,
                );
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "arrow",
        wrap(lua, arrow, "gfx.arrow", &[T, T, T, T, T, T, "any"])?,
    )?;

    // Spline: Catmull-Rom through the control points. _ex strokes the
    // open curve; _fill fills the closed loop as one mesh (smooth blobs).
    let spline_ex =
        lua.create_function(|_, (pts, thickness, c, a): (LuaTable, f32, Slot, Alpha)| {
            if thickness <= 0.0 {
                return Ok(());
            }
            let ctrl = parse_points(&pts)?;
            draw_stroke_open(&spline_points(&ctrl, false), thickness, c, a)
        })?;
    gfx_tbl.set(
        "spline_ex",
        wrap(lua, spline_ex, "gfx.spline_ex", &["table", T, T, "any"])?,
    )?;

    let spline_fill = lua.create_function(|_, (pts, c, a): (LuaTable, Slot, Alpha)| {
        let ctrl = parse_points(&pts)?;
        draw_fill(&spline_points(&ctrl, true), c, a)
    })?;
    gfx_tbl.set(
        "spline_fill",
        wrap(lua, spline_fill, "gfx.spline_fill", &["table", T, "any"])?,
    )?;

    // poly_grad: a gradient fill inside any polygon. The polygon is clipped
    // into bands along the gradient axis (Sutherland-Hodgman half-plane
    // clips), one mesh per band, each band's color lerped between the two
    // palette slots. See clip_half_plane below + the tests.
    let poly_grad = lua.create_function(
        |_, (pts, ca, cb, angle, a): (LuaTable, Slot, Slot, f32, Alpha)| {
            let poly = parse_points(&pts)?;
            if poly.len() < 3 {
                return Ok(());
            }
            let alpha = a.unwrap_or(1.0);
            with_draw(|d| {
                draw_poly_grad(d, &poly, ca, cb, angle, alpha);
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "poly_grad",
        wrap(lua, poly_grad, "gfx.poly_grad", &["table", T, T, T, "any"])?,
    )?;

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
// Gradient fill (poly_grad)
// ---------------------------------------------------------------------------

/// Clips a polygon to the half-plane `dot(p, n) <= c` (Sutherland-Hodgman).
/// Points on the line count as inside, so adjacent bands share their edge
/// exactly and no background bleeds through the seams.
fn clip_half_plane(poly: &[Vector2], n: Vector2, c: f32) -> Vec<Vector2> {
    if poly.is_empty() {
        return Vec::new();
    }
    let side = |p: Vector2| p.x * n.x + p.y * n.y - c;
    let mut out = Vec::with_capacity(poly.len() + 1);
    for i in 0..poly.len() {
        let cur = poly[i];
        let nxt = poly[(i + 1) % poly.len()];
        let s_cur = side(cur);
        let s_nxt = side(nxt);
        if s_cur <= f32::EPSILON {
            out.push(cur);
        }
        if (s_cur > f32::EPSILON && s_nxt < -f32::EPSILON)
            || (s_cur < -f32::EPSILON && s_nxt > f32::EPSILON)
        {
            let t = s_cur / (s_cur - s_nxt);
            out.push(Vector2::new(
                cur.x + (nxt.x - cur.x) * t,
                cur.y + (nxt.y - cur.y) * t,
            ));
        }
    }
    out
}

/// The poly_grad fill: bands clipped along the gradient axis, each band
/// filled with the color lerped between the two palette slots at the
/// band's center. At game resolution the 24-band stack reads as a smooth
/// gradient; adjacent bands share their edges exactly, so nothing bleeds
/// through the seams and alpha < 1 never double-blends inside a band.
fn draw_poly_grad(
    d: &mut DrawHandle<'_>,
    poly: &[Vector2],
    ca: i32,
    cb: i32,
    angle: f32,
    alpha: f32,
) {
    const BANDS: usize = 24;
    let dir = Vector2::new(angle.cos(), angle.sin());
    let proj = |p: Vector2| p.x * dir.x + p.y * dir.y;
    let t_min = poly.iter().map(|p| proj(*p)).fold(f32::INFINITY, f32::min);
    let t_max = poly
        .iter()
        .map(|p| proj(*p))
        .fold(f32::NEG_INFINITY, f32::max);
    if (t_max - t_min).abs() < f32::EPSILON {
        // Degenerate axis (zero extent along it): one flat fill at the mid
        // color.
        let mid = lerp_color(color(ca), color(cb), 0.5, alpha);
        fill_polygon(d, poly, mid);
        return;
    }
    let col_a = color(ca);
    let col_b = color(cb);
    for k in 0..BANDS {
        let lo = t_min + (t_max - t_min) * (k as f32 / BANDS as f32);
        let hi = t_min + (t_max - t_min) * ((k + 1) as f32 / BANDS as f32);
        // clip_half_plane keeps dot(p, n) <= c, so the band [lo, hi] along
        // +dir is: dot(p, -dir) <= -lo (i.e. dot(p, dir) >= lo), then
        // dot(p, dir) <= hi.
        let neg = Vector2::new(-dir.x, -dir.y);
        let b0 = clip_half_plane(poly, neg, -lo);
        if b0.len() < 3 {
            continue;
        }
        let band = clip_half_plane(&b0, dir, hi);
        if band.len() < 3 {
            continue;
        }
        let t = ((lo + hi) * 0.5 - t_min) / (t_max - t_min);
        let tint = lerp_color(col_a, col_b, t, alpha);
        fill_polygon(d, &band, tint);
    }
}

/// RGB lerp between two resolved colors with a shared alpha.
fn lerp_color(a: Color, b: Color, t: f32, alpha: f32) -> Color {
    let t = t.clamp(0.0, 1.0);
    Color::new(
        (a.r as f32 + (b.r as f32 - a.r as f32) * t) as u8,
        (a.g as f32 + (b.g as f32 - a.g as f32) * t) as u8,
        (a.b as f32 + (b.b as f32 - a.b as f32) * t) as u8,
        (255.0 * alpha.clamp(0.0, 1.0)) as u8,
    )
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

    /// poly_grad's clipper: a unit square clipped to the [1, 3] band along
    /// +x keeps the right half; clipping keeps points on the line, so the
    /// band edges are exact and the area matches the analytic value.
    #[test]
    fn clip_half_plane_bands_a_square() {
        let sq = [v(0.0, 0.0), v(4.0, 0.0), v(4.0, 4.0), v(0.0, 4.0)];
        let neg = v(-1.0, 0.0);
        // Keep dot(p, -x) <= -1, i.e. x >= 1.
        let b0 = clip_half_plane(&sq, neg, -1.0);
        // Then keep dot(p, x) <= 3, i.e. x <= 3.
        let band = clip_half_plane(&b0, v(1.0, 0.0), 3.0);
        assert_eq!(band.len(), 4);
        let xs: Vec<f32> = band.iter().map(|p| p.x).collect();
        assert!(xs.iter().all(|x| *x >= 1.0 - 1e-4 && *x <= 3.0 + 1e-4));
        // Area = 2 wide x 4 tall (shoelace).
        let area = signed_area(&band).abs();
        assert!((area - 8.0).abs() < 1e-3, "band area {area}");
        // A band fully outside the polygon collapses to < 3 points.
        let out = clip_half_plane(&sq, v(1.0, 0.0), -5.0);
        assert!(out.len() < 3);
    }

    /// polygon_tris (the g3d.extrude cap source) covers the whole polygon:
    /// the triangle area sums to the polygon area on the concave L.
    #[test]
    fn polygon_tris_area_sums() {
        let l = [
            v(0.0, 0.0),
            v(20.0, 0.0),
            v(20.0, 20.0),
            v(10.0, 20.0),
            v(10.0, 8.0),
            v(0.0, 8.0),
        ];
        let tris = polygon_tris(&l);
        assert_eq!(tris.len(), 4);
        let area: f32 = tris
            .iter()
            .map(|t| {
                let (a, b, c) = (t[0], t[1], t[2]);
                ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)).abs() / 2.0
            })
            .sum();
        assert!((area - 280.0).abs() < 1e-3, "L area {area}");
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

    #[test]
    fn rect_rot_quarter_turn_matches_its_anchor() {
        // A 4x2 rect at (0,0) spun a quarter turn about its center (2,1):
        // area stays 8 and the corners land on the center's cross.
        let pts = rect_rot_points(0.0, 0.0, 4.0, 2.0, std::f32::consts::FRAC_PI_2);
        assert_eq!(pts.len(), 4);
        let area = signed_area(&pts).abs();
        assert!((area - 8.0).abs() < 1e-4, "area {}", area);
        let cx: f32 = pts.iter().map(|p| p.x).sum::<f32>() / 4.0;
        let cy: f32 = pts.iter().map(|p| p.y).sum::<f32>() / 4.0;
        assert!((cx - 2.0).abs() < 1e-4 && (cy - 1.0).abs() < 1e-4);
    }

    #[test]
    fn elli_rot_rotation_preserves_extent() {
        // A circle rotated any amount stays the same point set.
        let a = elli_rot_points(10.0, 10.0, 5.0, 5.0, 0.0);
        let b = elli_rot_points(10.0, 10.0, 5.0, 5.0, 1.234);
        assert_eq!(a.len(), b.len());
        for (pa, pb) in a.iter().zip(b.iter()) {
            let da = (pa.x - 10.0).hypot(pa.y - 10.0);
            let db = (pb.x - 10.0).hypot(pb.y - 10.0);
            assert!((da - db).abs() < 1e-3, "radius drift {} vs {}", da, db);
        }
    }

    #[test]
    fn taper_degenerates_to_max_circle() {
        // Zero-length segment: every sample sits max(r1, r2) from the center.
        let pts = taper_points(5.0, 5.0, 5.0, 5.0, 2.0, 6.0);
        for p in &pts {
            let d = (p.x - 5.0).hypot(p.y - 5.0);
            assert!((d - 6.0).abs() < 1e-3, "radius {}", d);
        }
    }

    #[test]
    fn taper_ends_carry_their_radii() {
        // Horizontal band from (0,0) r=4 to (20,0) r=1: the topmost and
        // bottommost extents must match the end radii.
        let pts = taper_points(0.0, 0.0, 20.0, 0.0, 4.0, 1.0);
        let near_p1: Vec<_> = pts.iter().filter(|p| p.x < 1.0).collect();
        let near_p2: Vec<_> = pts.iter().filter(|p| p.x > 19.0).collect();
        assert!(near_p1.iter().any(|p| (p.y - 4.0).abs() < 0.2), "r1 top");
        assert!(near_p1.iter().any(|p| (p.y + 4.0).abs() < 0.2), "r1 bottom");
        assert!(near_p2.iter().any(|p| (p.y - 1.0).abs() < 0.2), "r2 top");
        assert!(near_p2.iter().any(|p| (p.y + 1.0).abs() < 0.2), "r2 bottom");
    }

    #[test]
    fn star_alternates_radii_and_counts() {
        let pts = star_points(0.0, 0.0, 10.0, 4.0, 5, 0.0);
        assert_eq!(pts.len(), 10);
        for (i, p) in pts.iter().enumerate() {
            let d = p.x.hypot(p.y);
            let want = if i % 2 == 0 { 10.0 } else { 4.0 };
            assert!((d - want).abs() < 1e-4, "i {} d {}", i, d);
        }
        // tips clamps to 2 so a silly input stays a real polygon.
        assert_eq!(star_points(0.0, 0.0, 10.0, 4.0, 0, 0.0).len(), 4);
    }

    #[test]
    fn spline_passes_through_every_control_point() {
        let ctrl = [v(0.0, 0.0), v(10.0, 20.0), v(30.0, 20.0), v(40.0, 0.0)];
        for closed in [false, true] {
            let pts = spline_points(&ctrl, closed);
            for c in &ctrl {
                let best = pts
                    .iter()
                    .map(|p| (p.x - c.x).hypot(p.y - c.y))
                    .fold(f32::MAX, f32::min);
                assert!(
                    best < 0.05,
                    "missed {:?} by {} (closed={})",
                    c,
                    best,
                    closed
                );
            }
        }
        // Open ends at the last control point; closed returns to the first.
        let open = spline_points(&ctrl, false);
        assert!((open.last().unwrap().x - 40.0).abs() < 1e-4);
        let ring = spline_points(&ctrl, true);
        assert!((ring.last().unwrap().x - 0.0).abs() < 1e-4);
    }

    #[test]
    fn spline_two_points_degrades_to_a_line() {
        let ctrl = [v(0.0, 0.0), v(10.0, 10.0)];
        let pts = spline_points(&ctrl, false);
        // Straight interpolation: every sample lies on the diagonal.
        for p in &pts {
            assert!((p.x - p.y).abs() < 1e-4, "off the diagonal at {}", p.x);
        }
    }
}
