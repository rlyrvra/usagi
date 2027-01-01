//! core/api/gfx/g3d.rs (v1.0)
//!
//! The usagi_shapes wave-4 `g3d` surface: true 3D drawn INTO the game's
//! render target, so it composes with the 2D world exactly like any other
//! draw. A default camera means the first call shows something —
//! `g3d.cube(0, 0, 0, 1, gfx.COLOR_RED)` renders immediately; `g3d.camera`
//! exists only to change the view.
//!
//! How it renders: every g3d call opens mode-3D against the session
//! camera (BeginMode3D), draws, and closes (EndMode3D). raylib flushes
//! the 2D batch at both boundaries, so 2D and 3D draws interleave freely
//! inside `_draw`. The game RT carries a depth renderbuffer (raylib's
//! LoadRenderTexture allocates one), so depth testing works on desktop GL,
//! web GLES and Android GLES alike through the stock pipeline — no
//! platform gates, matching docs/0112's wave-4 note.
//!
//! The shading-from-one-color rule: every color argument is a palette
//! slot resolved through the same `shape_color` path as the 2D fills
//! (slot + trailing alpha). Face shading stays flat this wave — raylib's
//! native primitives carry one flat color per draw.
//!
//! Custom meshes (torus, extrude, lathe, tube, terrain, planet) emit
//! through rlgl immediate mode with backface culling disabled, so no
//! winding bug can silently draw nothing. The texture-mapped ones
//! (`floor`, `planet`) set GL_REPEAT wrap on their texture — normal 2D
//! draws only ever sample inside 0..1 UVs, so the flag is invisible to
//! them.

use super::{GfxCtx, shape_color};
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Camera state
// ---------------------------------------------------------------------------

/// The session camera, plain floats so it can live in a thread-local Cell.
/// Defaults to a three-quarter view of the origin: the first solid call
/// frames itself with no setup.
struct G3dCam {
    px: f32,
    py: f32,
    pz: f32,
    tx: f32,
    ty: f32,
    tz: f32,
    fovy: f32,
}

const DEFAULT_CAM: G3dCam = G3dCam {
    px: 0.0,
    py: 6.0,
    pz: 9.0,
    tx: 0.0,
    ty: 0.0,
    tz: 0.0,
    fovy: 45.0,
};

thread_local! {
    /// Set by `g3d.camera`, kept across frames (the same persistence rule
    /// as the 2D camera). `None` = the default view.
    static CAM: std::cell::RefCell<Option<G3dCam>> = const { std::cell::RefCell::new(None) };
}

/// Builds the mode-3D camera: the stored session camera, or the default
/// view when none was set.
fn cam3d() -> Camera3D {
    CAM.with(|c| {
        let stored = c.borrow();
        let cam = stored.as_ref().unwrap_or(&DEFAULT_CAM);
        Camera3D::perspective(
            Vector3::new(cam.px, cam.py, cam.pz),
            Vector3::new(cam.tx, cam.ty, cam.tz),
            Vector3::new(0.0, 1.0, 0.0),
            cam.fovy,
        )
    })
}

// ---------------------------------------------------------------------------
// rlgl primitives (raylib exports the rlgl API from the static library;
// the same declaration pattern as rlgl.rs)
// ---------------------------------------------------------------------------

unsafe extern "C" {
    fn rlSetTexture(id: u32);
    fn rlBegin(mode: i32);
    fn rlEnd();
    fn rlColor4ub(r: u8, g: u8, b: u8, a: u8);
    fn rlTexCoord2f(u: f32, v: f32);
    fn rlVertex3f(x: f32, y: f32, z: f32);
    fn rlDisableBackfaceCulling();
    fn rlEnableBackfaceCulling();
    /// The 1x1 white default texture — the reset after a custom textured
    /// emission, because raylib's untextured primitives (DrawCube and
    /// friends) ride the CURRENT texture state and would otherwise sample
    /// the last user texture with stale UVs.
    fn rlGetTextureIdDefault() -> u32;
}

/// rlgl.h `RL_QUADS`.
const RL_QUADS: i32 = 0x0007;
/// GL_REPEAT (raylib's TEXTURE_WRAP_REPEAT) for the scrolled ground and
/// the planet seam.
const TEXTURE_WRAP_REPEAT: i32 = 0x2901;

fn v3(x: f32, y: f32, z: f32) -> Vector3 {
    Vector3::new(x, y, z)
}

/// Emits a list of triangles with backface culling disabled — the custom
/// meshes never fight the winding, and the emission rides the same rlgl
/// batch (and palette tint) as every other primitive.
fn emit_tris<R: RaylibDraw3D>(m: &mut R, tris: &[[Vector3; 3]], tint: Color) {
    if tris.is_empty() {
        return;
    }
    unsafe {
        rlDisableBackfaceCulling();
    }
    for t in tris {
        m.draw_triangle3D(t[0], t[1], t[2], tint);
    }
    unsafe {
        rlEnableBackfaceCulling();
    }
}

// ---------------------------------------------------------------------------
// Custom mesh builders (pure; unit-tested below)
// ---------------------------------------------------------------------------

/// Torus around the Y axis: major radius `r`, tube radius `tube`. 24 major
/// x 12 minor segments = 576 triangles, plenty at game resolution.
fn torus_tris(cx: f32, cy: f32, cz: f32, r: f32, tube: f32) -> Vec<[Vector3; 3]> {
    const MAJOR: usize = 24;
    const MINOR: usize = 12;
    let mut tris = Vec::with_capacity(MAJOR * MINOR * 2);
    let ring = |i: usize, j: usize| {
        let u = (i as f32) / MAJOR as f32 * std::f32::consts::TAU;
        let v = (j as f32) / MINOR as f32 * std::f32::consts::TAU;
        let rr = r + tube * v.cos();
        v3(cx + rr * u.cos(), cy + tube * v.sin(), cz + rr * u.sin())
    };
    for i in 0..MAJOR {
        for j in 0..MINOR {
            let a = ring(i, j);
            let b = ring(i + 1, j);
            let c = ring(i + 1, j + 1);
            let d = ring(i, j + 1);
            tris.push([a, b, c]);
            tris.push([a, c, d]);
        }
    }
    tris
}

/// Extrudes a 2D outline (the XZ plane, points relative to `(x, z)`)
/// between `y` and `y + depth`: cap polygons from the shared ear clip,
/// one quad per outline edge. `pts` must be >= 3 points.
fn extrude_tris(pts: &[Vector2], x: f32, y: f32, z: f32, depth: f32) -> Vec<[Vector3; 3]> {
    let tris2d = super::paths::polygon_tris(pts);
    if tris2d.is_empty() {
        return Vec::new();
    }
    let p3 = |p: Vector2, yy: f32| v3(x + p.x, yy, z + p.y);
    let mut out = Vec::with_capacity(tris2d.len() * 2 + pts.len() * 2);
    for t in &tris2d {
        out.push([p3(t[0], y), p3(t[1], y), p3(t[2], y)]);
        out.push([
            p3(t[0], y + depth),
            p3(t[1], y + depth),
            p3(t[2], y + depth),
        ]);
    }
    for i in 0..pts.len() {
        let a = pts[i];
        let b = pts[(i + 1) % pts.len()];
        out.push([p3(a, y), p3(b, y), p3(b, y + depth)]);
        out.push([p3(a, y), p3(b, y + depth), p3(a, y + depth)]);
    }
    out
}

/// Spins a profile (flat `(radius, height)` pairs, radius >= 0) around the
/// Y axis at `(x, y, z)`: one ring of 20 segments per profile point, quads
/// between consecutive rings.
fn lathe_tris(profile: &[(f32, f32)], cx: f32, cy: f32, cz: f32) -> Vec<[Vector3; 3]> {
    const SEGS: usize = 20;
    if profile.len() < 2 {
        return Vec::new();
    }
    let ring = |k: usize, i: usize| {
        let (r, h) = profile[k];
        let a = (i as f32) / SEGS as f32 * std::f32::consts::TAU;
        v3(cx + r * a.cos(), cy + h, cz + r * a.sin())
    };
    let mut out = Vec::with_capacity((profile.len() - 1) * SEGS * 2);
    for k in 0..profile.len() - 1 {
        for i in 0..SEGS {
            let a = ring(k, i);
            let b = ring(k, i + 1);
            let c = ring(k + 1, i + 1);
            let d = ring(k + 1, i);
            out.push([a, b, c]);
            out.push([a, c, d]);
        }
    }
    out
}

/// Sweeps a circle of radius `r` along a 3D polyline (parallel transport
/// frames): one ring of 12 segments per point, quads between rings.
/// Degenerate (zero-length) tangents collapse — the builder skips quads
/// whose tangent vanished rather than emitting NaN vertices.
fn tube_tris(pts: &[Vector3], r: f32) -> Vec<[Vector3; 3]> {
    const SEGS: usize = 12;
    if pts.len() < 2 {
        return Vec::new();
    }
    // Tangents per point (central difference inside, one-sided at ends).
    let mut tangents: Vec<Vector3> = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        let a = pts[i.saturating_sub(1)];
        let b = pts[(i + 1).min(pts.len() - 1)];
        let t = v3(b.x - a.x, b.y - a.y, b.z - a.z);
        let len = t.length();
        tangents.push(if len > f32::EPSILON {
            v3(t.x / len, t.y / len, t.z / len)
        } else {
            v3(0.0, 0.0, 0.0)
        });
    }
    // Initial normal: any vector perpendicular to the first tangent.
    let t0 = tangents[0];
    let seed = if t0.y.abs() < 0.9 {
        v3(0.0, 1.0, 0.0)
    } else {
        v3(1.0, 0.0, 0.0)
    };
    let cross = |a: Vector3, b: Vector3| {
        v3(
            a.y * b.z - a.z * b.y,
            a.z * b.x - a.x * b.z,
            a.x * b.y - a.y * b.x,
        )
    };
    let mut normal = cross(seed, t0);
    let nlen = normal.length();
    if nlen > f32::EPSILON {
        normal = v3(normal.x / nlen, normal.y / nlen, normal.z / nlen);
    }
    // Rings via parallel transport; each ring carries its own normal so a
    // curved spine stays rigid, and each records its binormal length for
    // the degenerate-gap skip below.
    let mut rings: Vec<Vec<Vector3>> = Vec::with_capacity(pts.len());
    let mut binormals: Vec<f32> = Vec::with_capacity(pts.len());
    for i in 0..pts.len() {
        if i > 0 {
            // Transport: remove the tangent component from the carried
            // normal (Gram-Schmidt against the new tangent).
            let t = tangents[i];
            let dot = normal.x * t.x + normal.y * t.y + normal.z * t.z;
            normal = v3(
                normal.x - t.x * dot,
                normal.y - t.y * dot,
                normal.z - t.z * dot,
            );
            let len = normal.length();
            if len > f32::EPSILON {
                normal = v3(normal.x / len, normal.y / len, normal.z / len);
            }
        }
        let binormal = cross(tangents[i], normal);
        binormals.push(binormal.length());
        let mut ring = Vec::with_capacity(SEGS);
        for s in 0..SEGS {
            let a = (s as f32) / SEGS as f32 * std::f32::consts::TAU;
            let ca = a.cos();
            let sa = a.sin();
            ring.push(v3(
                pts[i].x + (normal.x * ca + binormal.x * sa) * r,
                pts[i].y + (normal.y * ca + binormal.y * sa) * r,
                pts[i].z + (normal.z * ca + binormal.z * sa) * r,
            ));
        }
        rings.push(ring);
    }
    // Quads between consecutive rings; skip gaps whose tangent or carried
    // normal degenerated (both leave the binormal at zero length).
    let mut out = Vec::new();
    for i in 0..rings.len() - 1 {
        if binormals[i] <= f32::EPSILON || binormals[i + 1] <= f32::EPSILON {
            continue;
        }
        let (r0, r1) = (&rings[i], &rings[i + 1]);
        for s in 0..SEGS {
            let s1 = (s + 1) % SEGS;
            out.push([r0[s], r0[s1], r1[s1]]);
            out.push([r0[s], r1[s1], r1[s]]);
        }
    }
    out
}

/// A heightfield grid: `heights` is `rows x cols` (row-major), raised at
/// `y = -height` (raylib's +y is up), cells of `spacing` units, centered
/// on the origin. Two triangles per cell.
fn terrain_tris(heights: &[f32], cols: usize, spacing: f32) -> Vec<[Vector3; 3]> {
    if cols == 0 || heights.len() < cols * 2 || spacing <= 0.0 {
        return Vec::new();
    }
    let rows = heights.len() / cols;
    let px = |row: usize, col: usize| {
        v3(
            (col as f32 - (cols as f32 - 1.0) / 2.0) * spacing,
            -heights[row * cols + col],
            (row as f32 - (rows as f32 - 1.0) / 2.0) * spacing,
        )
    };
    let mut out = Vec::with_capacity((rows - 1) * (cols - 1) * 2);
    for r in 0..rows - 1 {
        for c in 0..cols - 1 {
            let a = px(r, c);
            let b = px(r, c + 1);
            let d = px(r + 1, c);
            let e = px(r + 1, c + 1);
            out.push([a, b, e]);
            out.push([a, e, d]);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// The Lua surface
// ---------------------------------------------------------------------------

/// Parses a flat Lua table of numbers (the point/height tables).
fn parse_f32s(tbl: &LuaTable) -> LuaResult<Vec<f32>> {
    let mut out = Vec::new();
    for v in tbl.sequence_values::<f64>() {
        out.push(v? as f32);
    }
    Ok(out)
}

/// Parses a flat table of 3D coordinates (`{x1, y1, z1, ...}`).
fn parse_pts3d(tbl: &LuaTable) -> LuaResult<Vec<Vector3>> {
    let nums = parse_f32s(tbl)?;
    if nums.len() % 3 != 0 {
        return Err(mlua::Error::runtime(
            "expected a flat {x, y, z, ...} table (length divisible by 3)",
        ));
    }
    Ok(nums.chunks(3).map(|c| v3(c[0], c[1], c[2])).collect())
}

pub(super) fn register(lua: &Lua, g3d_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    const T: &str = "number";

    // -- the view ----------------------------------------------------------
    let camera = lua.create_function(
        move |_, (px, py, pz, tx, ty, tz, fov): (f32, f32, f32, f32, f32, f32, Option<f32>)| {
            if ![px, py, pz, tx, ty, tz].iter().all(|v| v.is_finite()) {
                return Err(mlua::Error::runtime(
                    "g3d.camera: coordinates must be finite",
                ));
            }
            let fovy = fov.unwrap_or(DEFAULT_CAM.fovy);
            if !fovy.is_finite() || fovy <= 0.0 {
                return Err(mlua::Error::runtime(
                    "g3d.camera: fov must be finite and > 0",
                ));
            }
            CAM.with(|c| {
                *c.borrow_mut() = Some(G3dCam {
                    px,
                    py,
                    pz,
                    tx,
                    ty,
                    tz,
                    fovy,
                });
            });
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "camera",
        wrap(lua, camera, "g3d.camera", &[T, T, T, T, T, T, "any"])?,
    )?;

    // -- base solids (raylib-native) ---------------------------------------
    let line = lua.create_function(
        move |_, (x1, y1, z1, x2, y2, z2, c): (f32, f32, f32, f32, f32, f32, i32)| {
            let tint = shape_color(c, None);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                m.draw_line_3D(v3(x1, y1, z1), v3(x2, y2, z2), tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set("line", wrap(lua, line, "g3d.line", &[T, T, T, T, T, T, T])?)?;

    let tri_fill = lua.create_function(
        move |_,
              (x1, y1, z1, x2, y2, z2, x3, y3, z3, c): (
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            i32,
        )| {
            let tint = shape_color(c, None);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                m.draw_triangle3D(v3(x1, y1, z1), v3(x2, y2, z2), v3(x3, y3, z3), tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "tri_fill",
        wrap(
            lua,
            tri_fill,
            "g3d.tri_fill",
            &[T, T, T, T, T, T, T, T, T, T],
        )?,
    )?;

    let cube = lua.create_function(
        move |_, (x, y, z, size, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                m.draw_cube(v3(x, y, z), size, size, size, tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "cube",
        wrap(lua, cube, "g3d.cube", &[T, T, T, T, T, "any"])?,
    )?;

    let box_fn = lua.create_function(
        move |_, (x, y, z, w, h, dd, c, a): (f32, f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                m.draw_cube_v(v3(x, y, z), v3(w, h, dd), tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "box",
        wrap(lua, box_fn, "g3d.box", &[T, T, T, T, T, T, T, "any"])?,
    )?;

    let sphere = lua.create_function(
        move |_, (x, y, z, r, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                m.draw_sphere(v3(x, y, z), r, tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "sphere",
        wrap(lua, sphere, "g3d.sphere", &[T, T, T, T, T, "any"])?,
    )?;

    let cylinder = lua.create_function(
        move |_,
              (x, y, z, r_top, r_bot, h, c, a): (
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            i32,
            Option<f32>,
        )| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                m.draw_cylinder(v3(x, y, z), r_top, r_bot, h, 16, tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "cylinder",
        wrap(lua, cylinder, "g3d.cylinder", &[T, T, T, T, T, T, T, "any"])?,
    )?;

    let cone = lua.create_function(
        move |_, (x, y, z, r, h, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                m.draw_cylinder(v3(x, y, z), 0.0, r, h, 16, tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "cone",
        wrap(lua, cone, "g3d.cone", &[T, T, T, T, T, T, "any"])?,
    )?;

    let pyramid = lua.create_function(
        move |_, (x, y, z, w, h, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                // A pyramid is raylib's 4-sided zero-top cylinder; the
                // base radius is circumscribed, so side w wants w*sqrt(2)/2.
                m.draw_cylinder(
                    v3(x, y, z),
                    0.0,
                    w * 0.5 * std::f32::consts::SQRT_2,
                    h,
                    4,
                    tint,
                );
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "pyramid",
        wrap(lua, pyramid, "g3d.pyramid", &[T, T, T, T, T, T, "any"])?,
    )?;

    let capsule = lua.create_function(
        move |_, (x, y, z, r, h, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                m.draw_capsule(v3(x, y - h / 2.0, z), v3(x, y + h / 2.0, z), r, 4, 16, tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "capsule",
        wrap(lua, capsule, "g3d.capsule", &[T, T, T, T, T, T, "any"])?,
    )?;

    let torus = lua.create_function(
        move |_, (x, y, z, r, tube, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                let tris = torus_tris(x, y, z, r, tube);
                emit_tris(&mut m, &tris, tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "torus",
        wrap(lua, torus, "g3d.torus", &[T, T, T, T, T, T, "any"])?,
    )?;

    // -- ground --------------------------------------------------------------
    let plane = lua.create_function(
        move |_, (x, y, z, w, len, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                m.draw_plane(v3(x, y, z), Vector2::new(w, len), tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "plane",
        wrap(lua, plane, "g3d.plane", &[T, T, T, T, T, T, "any"])?,
    )?;

    let grid = lua.create_function(move |_, (slices, spacing): (i32, f32)| {
        with_draw(|d| {
            let mut m = d.begin_mode3D(cam3d());
            m.draw_grid(slices.clamp(1, 64), spacing);
        })?;
        Ok(())
    })?;
    g3d_tbl.set("grid", wrap(lua, grid, "g3d.grid", &["number", T])?)?;

    // -- image-backed builders ----------------------------------------------
    let images_rc = Rc::clone(ctx.images);
    let floor = lua.create_function(
        move |_, (name, scroll_x, scroll_y): (LuaString, f32, f32)| {
            let name = name.to_string_lossy();
            with_draw(|d| {
                let mut images = images_rc.borrow_mut();
                // The 3D paths tile UVs 0..1 across the WHOLE image with
                // REPEAT wrap — only a standalone full-size texture delivers
                // that (an atlas page would tile the page). Built on first
                // use, held for the session.
                if let Some(tex) = images.ensure_g3d_texture(&name) {
                    let _mode = d.begin_mode3D(cam3d());
                    unsafe {
                        ffi::SetTextureWrap(**tex, TEXTURE_WRAP_REPEAT);
                        // The ground quad is emissive custom geometry: culling
                        // stays off so the winding can never hide it.
                        rlDisableBackfaceCulling();
                        rlSetTexture(tex.id);
                        rlBegin(RL_QUADS);
                        rlColor4ub(255, 255, 255, 255);
                        // One ground quad from (-2..2)^2 at y=0; UVs offset
                        // by the scroll (REPEAT wrap tiles it).
                        let corners: [(f32, f32); 4] =
                            [(-2.0, -2.0), (2.0, -2.0), (2.0, 2.0), (-2.0, 2.0)];
                        let uvs = [(0.0, 0.0), (1.0, 0.0), (1.0, 1.0), (0.0, 1.0)];
                        for (k, (lx, lz)) in corners.iter().enumerate() {
                            rlTexCoord2f(uvs[k].0 + scroll_x, uvs[k].1 + scroll_y);
                            rlVertex3f(*lx, 0.0, *lz);
                        }
                        rlEnd();
                        // Reset the ambient texture: untextured raylib
                        // primitives sample whatever is bound.
                        rlSetTexture(rlGetTextureIdDefault());
                        rlEnableBackfaceCulling();
                    }
                }
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set("floor", wrap(lua, floor, "g3d.floor", &["string", T, T])?)?;

    let extrude = lua.create_function(
        move |_, (pts, x, y, z, depth, c): (LuaTable, f32, f32, f32, f32, i32)| {
            let nums = parse_f32s(&pts)?;
            if nums.len() < 6 || nums.len() % 2 != 0 {
                return Err(mlua::Error::runtime(
                    "g3d.extrude: points must be a flat {x, z, ...} table (>= 3 pairs)",
                ));
            }
            let outline: Vec<Vector2> = nums.chunks(2).map(|c| Vector2::new(c[0], c[1])).collect();
            let tint = shape_color(c, None);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                let tris = extrude_tris(&outline, x, y, z, depth);
                emit_tris(&mut m, &tris, tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "extrude",
        wrap(lua, extrude, "g3d.extrude", &["table", T, T, T, T, T])?,
    )?;

    let lathe = lua.create_function(
        move |_, (profile, x, y, z, c): (LuaTable, f32, f32, f32, i32)| {
            let nums = parse_f32s(&profile)?;
            if nums.len() < 4 || nums.len() % 2 != 0 {
                return Err(mlua::Error::runtime(
                    "g3d.lathe: profile must be a flat {radius, height, ...} table (>= 2 pairs)",
                ));
            }
            let prof: Vec<(f32, f32)> = nums.chunks(2).map(|c| (c[0].max(0.0), c[1])).collect();
            let tint = shape_color(c, None);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                let tris = lathe_tris(&prof, x, y, z);
                emit_tris(&mut m, &tris, tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "lathe",
        wrap(lua, lathe, "g3d.lathe", &["table", T, T, T, T])?,
    )?;

    let tube = lua.create_function(move |_, (pts, r, c): (LuaTable, f32, i32)| {
        let p3 = parse_pts3d(&pts)?;
        let tint = shape_color(c, None);
        with_draw(|d| {
            let mut m = d.begin_mode3D(cam3d());
            let tris = tube_tris(&p3, r);
            emit_tris(&mut m, &tris, tint);
        })?;
        Ok(())
    })?;
    g3d_tbl.set("tube", wrap(lua, tube, "g3d.tube", &["table", T, T])?)?;

    let terrain = lua.create_function(
        move |_, (heights, columns, spacing, c): (LuaTable, i32, f32, i32)| {
            let nums = parse_f32s(&heights)?;
            let cols = columns.max(0) as usize;
            if cols == 0 || nums.len() < cols * 2 {
                return Err(mlua::Error::runtime(
                    "g3d.terrain: heights needs >= 2 full rows of `columns` entries",
                ));
            }
            let tint = shape_color(c, None);
            with_draw(|d| {
                let mut m = d.begin_mode3D(cam3d());
                let tris = terrain_tris(&nums, cols, spacing);
                emit_tris(&mut m, &tris, tint);
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "terrain",
        wrap(lua, terrain, "g3d.terrain", &["table", "number", T, T])?,
    )?;

    let images_rc = Rc::clone(ctx.images);
    let planet = lua.create_function(
        move |_, (name, x, y, z, r): (LuaString, f32, f32, f32, f32)| {
            let name = name.to_string_lossy();
            with_draw(|d| {
                let mut images = images_rc.borrow_mut();
                if let Some(tex) = images.ensure_g3d_texture(&name) {
                    let _mode = d.begin_mode3D(cam3d());
                    // UV sphere, 14 rings x 20 slices, textured with REPEAT
                    // wrap so the u seam tiles instead of smearing. Culling
                    // stays off: the mesh is emissive custom geometry.
                    const RINGS: usize = 14;
                    const SLICES: usize = 20;
                    unsafe {
                        ffi::SetTextureWrap(**tex, TEXTURE_WRAP_REPEAT);
                        rlDisableBackfaceCulling();
                        rlSetTexture(tex.id);
                        rlBegin(RL_QUADS);
                    }
                    let sphere_pt = |i: usize, j: usize| {
                        let phi = (i as f32) / RINGS as f32 * std::f32::consts::PI;
                        let th = (j as f32) / SLICES as f32 * std::f32::consts::TAU;
                        (
                            x + r * phi.sin() * th.cos(),
                            y + r * phi.cos(),
                            z + r * phi.sin() * th.sin(),
                            th / std::f32::consts::TAU,
                            phi / std::f32::consts::PI,
                        )
                    };
                    for i in 0..RINGS {
                        for j in 0..SLICES {
                            let pts = [
                                sphere_pt(i, j),
                                sphere_pt(i + 1, j),
                                sphere_pt(i + 1, j + 1),
                                sphere_pt(i, j + 1),
                            ];
                            unsafe {
                                for (px, py, pz, u, v) in pts {
                                    rlColor4ub(255, 255, 255, 255);
                                    rlTexCoord2f(u, v);
                                    rlVertex3f(px, py, pz);
                                }
                            }
                        }
                    }
                    unsafe {
                        rlEnd();
                        // Reset the ambient texture: untextured raylib
                        // primitives sample whatever is bound.
                        rlSetTexture(rlGetTextureIdDefault());
                        rlEnableBackfaceCulling();
                    }
                }
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "planet",
        wrap(lua, planet, "g3d.planet", &["string", T, T, T, T])?,
    )?;

    let images_rc = Rc::clone(ctx.images);
    let billboard = lua.create_function(
        move |_, (name, x, y, z, scale): (LuaString, f32, f32, f32, Option<f32>)| {
            let name = name.to_string_lossy();
            let size = scale.unwrap_or(1.0);
            with_draw(|d| {
                let mut images = images_rc.borrow_mut();
                if let Some(tex) = images.ensure_g3d_texture(&name) {
                    let mut m = d.begin_mode3D(cam3d());
                    m.draw_billboard(
                        cam3d(),
                        tex,
                        v3(x, y, z),
                        size,
                        Color::new(255, 255, 255, 255),
                    );
                }
            })?;
            Ok(())
        },
    )?;
    g3d_tbl.set(
        "billboard",
        wrap(lua, billboard, "g3d.billboard", &["string", T, T, T, "any"])?,
    )?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Tests (pure mesh math, no GL)
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    /// The torus mesh has exactly MAJOR x MINOR x 2 triangles and every
    /// vertex sits on the promised shell (between r-tube and r+tube of the
    /// center axis).
    #[test]
    fn torus_mesh_shape() {
        let tris = torus_tris(1.0, 2.0, 3.0, 4.0, 1.0);
        assert_eq!(tris.len(), 24 * 12 * 2);
        for t in &tris {
            for v in t {
                let dx = v.x - 1.0;
                let dz = v.z - 3.0;
                let dist = (dx * dx + dz * dz).sqrt();
                assert!(
                    (4.0 - 1.001..=4.0 + 1.001).contains(&dist),
                    "off-shell {dist}"
                );
                assert!((v.y - 2.0).abs() <= 1.001, "tube y out of range");
            }
        }
    }

    /// The extrusion caps use the shared ear clip; a square outline yields
    /// 2 cap triangles per face plus 4 edge quads = 12 triangles total.
    #[test]
    fn extrude_mesh_counts() {
        let sq = vec![
            Vector2::new(0.0, 0.0),
            Vector2::new(1.0, 0.0),
            Vector2::new(1.0, 1.0),
            Vector2::new(0.0, 1.0),
        ];
        let tris = extrude_tris(&sq, 0.0, 0.0, 0.0, 2.0);
        assert_eq!(tris.len(), 12);
        // The bottom cap triangles sit at y = 0, the top at y = 2.
        let bottom = tris.iter().filter(|t| t.iter().all(|v| v.y == 0.0)).count();
        let top = tris.iter().filter(|t| t.iter().all(|v| v.y == 2.0)).count();
        assert_eq!(bottom, 2);
        assert_eq!(top, 2);
    }

    /// A 2-point profile (a cylinder via lathe) yields (points-1) x SEGS x 2
    /// triangles; every vertex keeps its profile height.
    #[test]
    fn lathe_mesh_shape() {
        let prof = vec![(1.0, 0.0), (1.0, 3.0)];
        let tris = lathe_tris(&prof, 0.0, 0.0, 0.0);
        assert_eq!(tris.len(), 20 * 2);
        for t in &tris {
            for v in t {
                let y = v.y;
                assert!(y == 0.0 || y == 3.0, "lathe y {y}");
            }
        }
        // Radius never goes negative: the registration clamps r at >= 0.
        let prof_neg = vec![(-2.0, 0.0), (1.0, 1.0)];
        let tris = lathe_tris(&prof_neg, 0.0, 0.0, 0.0);
        assert_eq!(tris.len(), 40);
    }

    /// The tube along a straight 3-point line has 2 ring gaps x SEGS x 2
    /// triangles, and every vertex sits exactly r from the spine.
    #[test]
    fn tube_mesh_on_straight_line() {
        let spine = vec![v3(0.0, 0.0, 0.0), v3(0.0, 1.0, 0.0), v3(0.0, 2.0, 0.0)];
        let tris = tube_tris(&spine, 0.5);
        assert_eq!(tris.len(), 2 * 12 * 2);
        for t in &tris {
            for v in t {
                // Nearest spine point distance is r.
                let dist = (v.x * v.x + v.z * v.z).sqrt();
                assert!((dist - 0.5).abs() < 0.01, "tube radius {dist}");
            }
        }
    }

    /// A 2x2 heightfield (4 heights, 2 columns) is one cell = 2 triangles;
    /// heights raise the vertices at negative y. A 3x2 heightfield (6
    /// heights, 2 columns) is two cells = 4 triangles.
    #[test]
    fn terrain_mesh_counts() {
        let tris = terrain_tris(&[1.0, 0.0, 0.0, 2.0], 2, 1.0);
        assert_eq!(tris.len(), 2);
        let all_y = tris.iter().flatten().map(|v| v.y).collect::<Vec<_>>();
        assert!(all_y.contains(&-1.0) && all_y.contains(&0.0) && all_y.contains(&-2.0));
        let wide = terrain_tris(&[0.0, 0.0, 1.0, 0.0, 2.0, 0.0], 2, 1.0);
        assert_eq!(wide.len(), 4);
        // Degenerate inputs answer with an empty mesh, never NaN.
        assert!(terrain_tris(&[1.0, 2.0], 2, 1.0).is_empty());
        assert!(terrain_tris(&[1.0, 2.0, 3.0, 4.0], 0, 1.0).is_empty());
    }

    /// The parallel transport survives a curved spine: no NaN/inf vertices
    /// on an L-shaped path.
    #[test]
    fn tube_mesh_curved_no_nan() {
        let spine = vec![v3(0.0, 0.0, 0.0), v3(1.0, 0.0, 0.0), v3(1.0, 0.0, 1.0)];
        let tris = tube_tris(&spine, 0.25);
        assert!(!tris.is_empty());
        for t in &tris {
            for v in t {
                assert!(v.x.is_finite() && v.y.is_finite() && v.z.is_finite());
            }
        }
    }
}
