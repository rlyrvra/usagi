//! core/api/gfx/swap.rs (v1.2)
//!
//! Palette-swapped copies of the sprite/image draws. Each closure parses the
//! `{[from]=to}` table, asks `RecolorCache` for a recolored texture, then draws
//! it — or falls back to the plain source when the cache declines (empty swap
//! map, missing asset, out-of-range index, failed upload).
//!
//! Invariants:
//! - The cache/sheet borrow is dropped before `with_draw` runs. The returned
//!   `WeakTexture2D` is non-owning and must be drawn within this frame; eviction
//!   happens at frame start, never mid-draw.
//! - Swaps are single-hop and alpha-preserving; the transform lives in
//!   `core::recolor`.
#![allow(clippy::unused_unit, clippy::type_complexity)]

use super::{GfxCtx, cell_for, parse_swaps, shape_color, tinted};
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::rc::Rc;

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    let sprite_size = ctx.sprite_size;
    let thread = ctx.thread;

    let spr_rc = Rc::clone(ctx.sprites);
    let recolor_rc = Rc::clone(ctx.recolor);
    let thread_sw = thread.clone();
    let spr_swapped = lua.create_function(
        move |_, (idx, x, y, swaps_tbl, a): (i32, f32, f32, LuaTable, Option<f32>)| {
            let swaps = parse_swaps(&swaps_tbl)?;
            let tint = shape_color(0, a);
            let recolored = {
                let sheet = spr_rc.borrow();
                recolor_rc
                    .borrow_mut()
                    .sheet_sprite(&thread_sw, &sheet, sprite_size, idx, &swaps)
            };
            with_draw(|d| match recolored {
                Some(tex) => {
                    let src = Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: sprite_size as f32,
                        height: sprite_size as f32,
                    };
                    d.draw_texture_rec(&tex, src, Vector2::new(x.round(), y.round()), tint);
                    ()
                }
                None => {
                    let sheet = spr_rc.borrow();
                    if let Some(tex) = sheet.texture()
                        && let Some((col, row, cell)) = cell_for(tex, idx, sprite_size)
                    {
                        let src = Rectangle {
                            x: (col * cell) as f32,
                            y: (row * cell) as f32,
                            width: cell as f32,
                            height: cell as f32,
                        };
                        d.draw_texture_rec(tex, src, Vector2::new(x.round(), y.round()), tint);
                    }
                    ()
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "spr_swapped",
        wrap(
            lua,
            spr_swapped,
            "gfx.spr_swapped",
            &["number", "number", "number", "table"],
        )?,
    )?;

    let spr_rc = Rc::clone(ctx.sprites);
    let recolor_rc = Rc::clone(ctx.recolor);
    let thread_sw = thread.clone();
    let spr_swapped_ex = lua.create_function(
        move |_,
              (idx, x, y, flip_x, flip_y, rotation, tint_idx, alpha, swaps_tbl): (
            i32,
            f32,
            f32,
            bool,
            bool,
            f32,
            i32,
            f32,
            LuaTable,
        )| {
            let swaps = parse_swaps(&swaps_tbl)?;
            let tint = tinted(tint_idx, alpha);
            let recolored = {
                let sheet = spr_rc.borrow();
                recolor_rc
                    .borrow_mut()
                    .sheet_sprite(&thread_sw, &sheet, sprite_size, idx, &swaps)
            };
            with_draw(|d| match recolored {
                Some(tex) => {
                    let cell = sprite_size as f32;
                    let half = cell / 2.0;
                    let src_w = if flip_x { -cell } else { cell };
                    let src_h = if flip_y { -cell } else { cell };
                    let src = Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: src_w,
                        height: src_h,
                    };
                    let dst = Rectangle {
                        x: x.round() + half,
                        y: y.round() + half,
                        width: cell,
                        height: cell,
                    };
                    d.draw_texture_pro(
                        &tex,
                        src,
                        dst,
                        Vector2::new(half, half),
                        rotation.to_degrees(),
                        tint,
                    );
                    ()
                }
                None => {
                    let sheet = spr_rc.borrow();
                    if let Some(tex) = sheet.texture()
                        && let Some((col, row, cell)) = cell_for(tex, idx, sprite_size)
                    {
                        let half = cell as f32 / 2.0;
                        let sw = if flip_x { -cell } else { cell } as f32;
                        let sh = if flip_y { -cell } else { cell } as f32;
                        let src = Rectangle {
                            x: (col * cell) as f32,
                            y: (row * cell) as f32,
                            width: sw,
                            height: sh,
                        };
                        let dst = Rectangle {
                            x: x.round() + half,
                            y: y.round() + half,
                            width: cell as f32,
                            height: cell as f32,
                        };
                        d.draw_texture_pro(
                            tex,
                            src,
                            dst,
                            Vector2::new(half, half),
                            rotation.to_degrees(),
                            tint,
                        );
                    }
                    ()
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "spr_swapped_ex",
        wrap(
            lua,
            spr_swapped_ex,
            "gfx.spr_swapped_ex",
            &[
                "number", "number", "number", "boolean", "boolean", "number", "number", "number",
                "table",
            ],
        )?,
    )?;

    let spr_rc = Rc::clone(ctx.sprites);
    let recolor_rc = Rc::clone(ctx.recolor);
    let thread_sw = thread.clone();
    let sspr_swapped = lua.create_function(
        move |_,
              (sx, sy, sw, sh, dx, dy, swaps_tbl, a): (
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            LuaTable,
            Option<f32>,
        )| {
            let swaps = parse_swaps(&swaps_tbl)?;
            let tint = shape_color(0, a);
            let rect = (
                sx.round() as i32,
                sy.round() as i32,
                sw.round() as i32,
                sh.round() as i32,
            );
            let recolored = {
                let sheet = spr_rc.borrow();
                recolor_rc
                    .borrow_mut()
                    .sheet_rect(&thread_sw, &sheet, rect.0, rect.1, rect.2, rect.3, &swaps)
            };
            with_draw(|d| match recolored {
                Some(tex) => {
                    let src = Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: rect.2 as f32,
                        height: rect.3 as f32,
                    };
                    d.draw_texture_rec(&tex, src, Vector2::new(dx.round(), dy.round()), tint);
                    ()
                }
                None => {
                    let sheet = spr_rc.borrow();
                    if let Some(tex) = sheet.texture() {
                        let src = Rectangle {
                            x: sx,
                            y: sy,
                            width: sw,
                            height: sh,
                        };
                        d.draw_texture_rec(tex, src, Vector2::new(dx.round(), dy.round()), tint);
                    }
                    ()
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "sspr_swapped",
        wrap(
            lua,
            sspr_swapped,
            "gfx.sspr_swapped",
            &[
                "number", "number", "number", "number", "number", "number", "table",
            ],
        )?,
    )?;

    let spr_rc = Rc::clone(ctx.sprites);
    let recolor_rc = Rc::clone(ctx.recolor);
    let thread_sw = thread.clone();
    let sspr_swapped_ex = lua.create_function(
        move |_,
              (
            sx,
            sy,
            sw,
            sh,
            dx,
            dy,
            dw,
            dh,
            flip_x,
            flip_y,
            rotation,
            tint_idx,
            alpha,
            swaps_tbl,
        ): (
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            bool,
            bool,
            f32,
            i32,
            f32,
            LuaTable,
        )| {
            let swaps = parse_swaps(&swaps_tbl)?;
            let tint = tinted(tint_idx, alpha);
            let rect = (
                sx.round() as i32,
                sy.round() as i32,
                sw.round() as i32,
                sh.round() as i32,
            );
            let recolored = {
                let sheet = spr_rc.borrow();
                recolor_rc
                    .borrow_mut()
                    .sheet_rect(&thread_sw, &sheet, rect.0, rect.1, rect.2, rect.3, &swaps)
            };
            with_draw(|d| {
                let mut apply = |tex: &dyn AsRef<sola_raylib::ffi::Texture2D>, src: Rectangle| {
                    let half_w = dw / 2.0;
                    let half_h = dh / 2.0;
                    let dst = Rectangle {
                        x: dx.round() + half_w,
                        y: dy.round() + half_h,
                        width: dw,
                        height: dh,
                    };
                    let origin = Vector2::new(half_w, half_h);
                    d.draw_texture_pro(tex, src, dst, origin, rotation.to_degrees(), tint);
                };
                let src_w = if flip_x { -sw } else { sw };
                let src_h = if flip_y { -sh } else { sh };
                match recolored {
                    Some(tex) => apply(
                        &tex,
                        Rectangle {
                            x: 0.0,
                            y: 0.0,
                            width: src_w,
                            height: src_h,
                        },
                    ),
                    None => {
                        let sheet = spr_rc.borrow();
                        if let Some(tex) = sheet.texture() {
                            apply(
                                tex,
                                Rectangle {
                                    x: sx,
                                    y: sy,
                                    width: src_w,
                                    height: src_h,
                                },
                            );
                        }
                    }
                }
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "sspr_swapped_ex",
        wrap(
            lua,
            sspr_swapped_ex,
            "gfx.sspr_swapped_ex",
            &[
                "number", "number", "number", "number", "number", "number", "number", "number",
                "boolean", "boolean", "number", "number", "number", "table",
            ],
        )?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let recolor_rc = Rc::clone(ctx.recolor);
    let thread_sw = thread.clone();
    let img_swapped = lua.create_function(
        move |_, (name, x, y, swaps_tbl, a): (LuaString, f32, f32, LuaTable, Option<f32>)| {
            let name = name.to_string_lossy();
            let swaps = parse_swaps(&swaps_tbl)?;
            let tint = shape_color(0, a);
            let recolored = {
                let images = img_rc.borrow();
                recolor_rc
                    .borrow_mut()
                    .image(&thread_sw, &images, &name, &swaps)
            };
            with_draw(|d| match recolored {
                Some(tex) => {
                    let src = Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: tex.width as f32,
                        height: tex.height as f32,
                    };
                    d.draw_texture_rec(&tex, src, Vector2::new(x.round(), y.round()), tint);
                    ()
                }
                None => {
                    let images = img_rc.borrow();
                    if let Some(asset) = images.get(&name) {
                        let (ox, oy) = asset.src_origin();
                        let (w, h) = asset.src_size();
                        let src = Rectangle {
                            x: ox,
                            y: oy,
                            width: w,
                            height: h,
                        };
                        d.draw_texture_rec(
                            &*asset.texture,
                            src,
                            Vector2::new(x.round(), y.round()),
                            tint,
                        );
                    }
                    ()
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "img_swapped",
        wrap(
            lua,
            img_swapped,
            "gfx.img_swapped",
            &["string", "number", "number", "table"],
        )?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let recolor_rc = Rc::clone(ctx.recolor);
    let thread_sw = thread.clone();
    let img_swapped_ex = lua.create_function(
        move |_,
              (name, x, y, flip_x, flip_y, rotation, tint_idx, alpha, swaps_tbl): (
            LuaString,
            f32,
            f32,
            bool,
            bool,
            f32,
            i32,
            f32,
            LuaTable,
        )| {
            let name = name.to_string_lossy();
            let swaps = parse_swaps(&swaps_tbl)?;
            let tint = tinted(tint_idx, alpha);
            let recolored = {
                let images = img_rc.borrow();
                recolor_rc
                    .borrow_mut()
                    .image(&thread_sw, &images, &name, &swaps)
            };
            with_draw(|d| {
                let mut apply = |tex: &dyn AsRef<sola_raylib::ffi::Texture2D>,
                                 ox: f32,
                                 oy: f32,
                                 w: f32,
                                 h: f32| {
                    // Negative width/height flip: the source rect must then
                    // span BACKWARDS from the far edge (u_left > u_right),
                    // and the origin offset lands on that far edge.
                    let sx0 = if flip_x { ox + w } else { ox };
                    let sy0 = if flip_y { oy + h } else { oy };
                    let src = Rectangle {
                        x: sx0,
                        y: sy0,
                        width: if flip_x { -w } else { w },
                        height: if flip_y { -h } else { h },
                    };
                    let half_w = w / 2.0;
                    let half_h = h / 2.0;
                    let dst = Rectangle {
                        x: x.round() + half_w,
                        y: y.round() + half_h,
                        width: w,
                        height: h,
                    };
                    let origin = Vector2::new(half_w, half_h);
                    d.draw_texture_pro(tex, src, dst, origin, rotation.to_degrees(), tint);
                };
                match recolored {
                    // A recolored copy is a standalone full-size texture of
                    // the image: origin (0, 0).
                    Some(tex) => apply(&tex, 0.0, 0.0, tex.width as f32, tex.height as f32),
                    None => {
                        let images = img_rc.borrow();
                        if let Some(asset) = images.get(&name) {
                            let (ox, oy) = asset.src_origin();
                            let (w, h) = asset.src_size();
                            apply(&*asset.texture, ox, oy, w, h);
                        }
                    }
                }
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "img_swapped_ex",
        wrap(
            lua,
            img_swapped_ex,
            "gfx.img_swapped_ex",
            &[
                "string", "number", "number", "boolean", "boolean", "number", "number", "number",
                "table",
            ],
        )?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let recolor_rc = Rc::clone(ctx.recolor);
    let thread_sw = thread.clone();
    let img_sspr_swapped = lua.create_function(
        move |_,
              (name, sx, sy, sw, sh, dx, dy, swaps_tbl, a): (
            LuaString,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            LuaTable,
            Option<f32>,
        )| {
            let name = name.to_string_lossy();
            let swaps = parse_swaps(&swaps_tbl)?;
            let tint = shape_color(0, a);
            let rect = (
                sx.round() as i32,
                sy.round() as i32,
                sw.round() as i32,
                sh.round() as i32,
            );
            let recolored = {
                let images = img_rc.borrow();
                recolor_rc.borrow_mut().image_rect(
                    &thread_sw, &images, &name, rect.0, rect.1, rect.2, rect.3, &swaps,
                )
            };
            with_draw(|d| match recolored {
                Some(tex) => {
                    let src = Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: rect.2 as f32,
                        height: rect.3 as f32,
                    };
                    d.draw_texture_rec(&tex, src, Vector2::new(dx.round(), dy.round()), tint);
                    ()
                }
                None => {
                    let images = img_rc.borrow();
                    if let Some(asset) = images.get(&name) {
                        let (ox, oy) = asset.src_origin();
                        let src = Rectangle {
                            x: ox + sx,
                            y: oy + sy,
                            width: sw,
                            height: sh,
                        };
                        d.draw_texture_rec(
                            &*asset.texture,
                            src,
                            Vector2::new(dx.round(), dy.round()),
                            tint,
                        );
                    }
                    ()
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "img_sspr_swapped",
        wrap(
            lua,
            img_sspr_swapped,
            "gfx.img_sspr_swapped",
            &[
                "string", "number", "number", "number", "number", "number", "number", "table",
            ],
        )?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let recolor_rc = Rc::clone(ctx.recolor);
    let thread_sw = thread.clone();
    let img_sspr_swapped_ex = lua.create_function(
        move |_,
              (
            name,
            sx,
            sy,
            sw,
            sh,
            dx,
            dy,
            dw,
            dh,
            flip_x,
            flip_y,
            rotation,
            tint_idx,
            alpha,
            swaps_tbl,
        ): (
            LuaString,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            bool,
            bool,
            f32,
            i32,
            f32,
            LuaTable,
        )| {
            let name = name.to_string_lossy();
            let swaps = parse_swaps(&swaps_tbl)?;
            let tint = tinted(tint_idx, alpha);
            let rect = (
                sx.round() as i32,
                sy.round() as i32,
                sw.round() as i32,
                sh.round() as i32,
            );
            let recolored = {
                let images = img_rc.borrow();
                recolor_rc.borrow_mut().image_rect(
                    &thread_sw, &images, &name, rect.0, rect.1, rect.2, rect.3, &swaps,
                )
            };
            with_draw(|d| {
                let mut apply = |tex: &dyn AsRef<sola_raylib::ffi::Texture2D>, src: Rectangle| {
                    let half_w = dw / 2.0;
                    let half_h = dh / 2.0;
                    let dst = Rectangle {
                        x: dx.round() + half_w,
                        y: dy.round() + half_h,
                        width: dw,
                        height: dh,
                    };
                    let origin = Vector2::new(half_w, half_h);
                    d.draw_texture_pro(tex, src, dst, origin, rotation.to_degrees(), tint);
                };
                let src_w = if flip_x { -sw } else { sw };
                let src_h = if flip_y { -sh } else { sh };
                match recolored {
                    Some(tex) => apply(
                        &tex,
                        Rectangle {
                            x: 0.0,
                            y: 0.0,
                            width: src_w,
                            height: src_h,
                        },
                    ),
                    None => {
                        let images = img_rc.borrow();
                        if let Some(asset) = images.get(&name) {
                            let (ox, oy) = asset.src_origin();
                            apply(
                                &*asset.texture,
                                Rectangle {
                                    x: ox + sx,
                                    y: oy + sy,
                                    width: src_w,
                                    height: src_h,
                                },
                            );
                        }
                    }
                }
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "img_sspr_swapped_ex",
        wrap(
            lua,
            img_sspr_swapped_ex,
            "gfx.img_sspr_swapped_ex",
            &[
                "string", "number", "number", "number", "number", "number", "number", "number",
                "number", "boolean", "boolean", "number", "number", "number", "table",
            ],
        )?,
    )?;

    Ok(())
}
