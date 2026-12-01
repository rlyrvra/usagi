//! core/api/gfx/shape.rs (v1.2)
//!
//! `gfx.clear` plus the geometric draws. All reach the render target through
//! `with_draw`, so calling them outside `_draw` is a catchable Lua error.
//!
//! Two raylib workarounds are load-bearing here: `rect` strokes via
//! `draw_rectangle_lines_ex` at thickness 1 (GL_LINES drops the top-right pixel
//! under fractional scaling), and `tri_fill` re-orders vertices so a
//! clockwise-on-screen triangle isn't backface-culled.
#![allow(clippy::unused_unit)]

use super::{GfxCtx, shape_color};
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use crate::core::palette::color;
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::rc::Rc;

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    let lc = Rc::clone(ctx.last_clear);
    let clear = lua.create_function(move |_, c: i32| {
        lc.set(c);
        with_draw(|d| {
            d.clear_background(color(c));
            ()
        })?;
        Ok(())
    })?;
    gfx_tbl.set("clear", wrap(lua, clear, "gfx.clear", &["number"])?)?;

    let rect = lua.create_function(
        |_, (x, y, w, h, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_rectangle_lines_ex(
                    Rectangle {
                        x: x.round(),
                        y: y.round(),
                        width: w.round(),
                        height: h.round(),
                    },
                    1.0,
                    tint,
                );
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "rect",
        wrap(
            lua,
            rect,
            "gfx.rect",
            &["number", "number", "number", "number", "number"],
        )?,
    )?;

    let rect_fill = lua.create_function(
        |_, (x, y, w, h, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_rectangle(
                    x.round() as i32,
                    y.round() as i32,
                    w.round() as i32,
                    h.round() as i32,
                    tint,
                );
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "rect_fill",
        wrap(
            lua,
            rect_fill,
            "gfx.rect_fill",
            &["number", "number", "number", "number", "number"],
        )?,
    )?;

    let circ = lua.create_function(|_, (x, y, r, c, a): (f32, f32, f32, i32, Option<f32>)| {
        let tint = shape_color(c, a);
        with_draw(|d| {
            d.draw_circle_lines(x.round() as i32, y.round() as i32, r, tint);
            ()
        })?;
        Ok(())
    })?;
    gfx_tbl.set(
        "circ",
        wrap(
            lua,
            circ,
            "gfx.circ",
            &["number", "number", "number", "number"],
        )?,
    )?;

    let circ_fill =
        lua.create_function(|_, (x, y, r, c, a): (f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_circle(x.round() as i32, y.round() as i32, r, tint);
                ()
            })?;
            Ok(())
        })?;
    gfx_tbl.set(
        "circ_fill",
        wrap(
            lua,
            circ_fill,
            "gfx.circ_fill",
            &["number", "number", "number", "number"],
        )?,
    )?;

    let line = lua.create_function(
        |_, (x1, y1, x2, y2, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_line(
                    x1.round() as i32,
                    y1.round() as i32,
                    x2.round() as i32,
                    y2.round() as i32,
                    tint,
                );
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "line",
        wrap(
            lua,
            line,
            "gfx.line",
            &["number", "number", "number", "number", "number"],
        )?,
    )?;

    let rect_ex = lua.create_function(
        |_, (x, y, w, h, thickness, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_rectangle_lines_ex(
                    Rectangle {
                        x: x.round(),
                        y: y.round(),
                        width: w.round(),
                        height: h.round(),
                    },
                    thickness,
                    tint,
                );
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "rect_ex",
        wrap(
            lua,
            rect_ex,
            "gfx.rect_ex",
            &["number", "number", "number", "number", "number", "number"],
        )?,
    )?;

    let circ_ex = lua.create_function(
        |_, (x, y, r, thickness, c, a): (f32, f32, f32, f32, i32, Option<f32>)| {
            // Centered stroke: thickness/2 either side of the nominal radius.
            // Inner clamped to 0 so a fat stroke on a tiny circle can't go negative.
            let inner = (r - thickness / 2.0).max(0.0);
            let outer = r + thickness / 2.0;
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_ring(
                    Vector2::new(x.round(), y.round()),
                    inner,
                    outer,
                    0.0,
                    360.0,
                    36,
                    tint,
                );
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "circ_ex",
        wrap(
            lua,
            circ_ex,
            "gfx.circ_ex",
            &["number", "number", "number", "number", "number"],
        )?,
    )?;

    let line_ex = lua.create_function(
        |_, (x1, y1, x2, y2, thickness, c, a): (f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_line_ex(
                    Vector2::new(x1.round(), y1.round()),
                    Vector2::new(x2.round(), y2.round()),
                    thickness,
                    tint,
                );
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "line_ex",
        wrap(
            lua,
            line_ex,
            "gfx.line_ex",
            &["number", "number", "number", "number", "number", "number"],
        )?,
    )?;

    let tri = lua.create_function(
        |_, (x1, y1, x2, y2, x3, y3, c, a): (f32, f32, f32, f32, f32, f32, i32, Option<f32>)| {
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_triangle_lines(
                    Vector2::new(x1.round(), y1.round()),
                    Vector2::new(x2.round(), y2.round()),
                    Vector2::new(x3.round(), y3.round()),
                    tint,
                );
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "tri",
        wrap(
            lua,
            tri,
            "gfx.tri",
            &[
                "number", "number", "number", "number", "number", "number", "number",
            ],
        )?,
    )?;

    let tri_fill =
        lua.create_function(
            |_,
             (x1, y1, x2, y2, x3, y3, c, a_alpha): (
                f32,
                f32,
                f32,
                f32,
                f32,
                f32,
                i32,
                Option<f32>,
            )| {
                // raylib culls back faces (front = GL_CCW in clip space, post Y-flip
                // ortho), so a user-space triangle must be CCW as seen on screen —
                // a negative 2D cross product in Y-down coords. Swap two verts so
                // callers can pass points in any order.
                let x1r = x1.round();
                let y1r = y1.round();
                let x2r = x2.round();
                let y2r = y2.round();
                let x3r = x3.round();
                let y3r = y3.round();
                let cross = (x2r - x1r) * (y3r - y1r) - (x3r - x1r) * (y2r - y1r);
                let (a, b, cc) = if cross > 0.0 {
                    (
                        Vector2::new(x1r, y1r),
                        Vector2::new(x3r, y3r),
                        Vector2::new(x2r, y2r),
                    )
                } else {
                    (
                        Vector2::new(x1r, y1r),
                        Vector2::new(x2r, y2r),
                        Vector2::new(x3r, y3r),
                    )
                };
                let tint = shape_color(c, a_alpha);
                with_draw(|d| {
                    d.draw_triangle(a, b, cc, tint);
                    ()
                })?;
                Ok(())
            },
        )?;
    gfx_tbl.set(
        "tri_fill",
        wrap(
            lua,
            tri_fill,
            "gfx.tri_fill",
            &[
                "number", "number", "number", "number", "number", "number", "number",
            ],
        )?,
    )?;

    let px = lua.create_function(|_, (x, y, c, a): (f32, f32, i32, Option<f32>)| {
        let tint = shape_color(c, a);
        with_draw(|d| {
            d.draw_pixel(x.round() as i32, y.round() as i32, tint);
            ()
        })?;
        Ok(())
    })?;
    gfx_tbl.set(
        "px",
        wrap(lua, px, "gfx.px", &["number", "number", "number"])?,
    )?;

    Ok(())
}
