//! core/api/gfx/draw.rs (v1.4)
//!
//! Sprite-sheet and named-image draws. Missing sheet, missing image, or an
//! out-of-range index is a silent no-op. Palette slot 0 is the identity tint,
//! so the plain variants only fade alpha.
//!
//! Two conventions are load-bearing: a negative source width/height flips the
//! texture in `draw_texture_pro`, and the `*_ex` variants shift dest by half its
//! size and pass that half as origin, so (x, y) stays the visual top-left at
//! rotation 0.
#![allow(clippy::unused_unit, clippy::type_complexity)]

use super::{GfxCtx, SprExArgs, SsprExArgs, cell_for, shape_color, tinted};
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::rc::Rc;

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    let sprite_size = ctx.sprite_size;

    let spr_rc = Rc::clone(ctx.sprites);
    let spr = lua.create_function(move |_, (idx, x, y, a): (i32, f32, f32, Option<f32>)| {
        let tint = shape_color(0, a);
        with_draw(|d| {
            let sprites = spr_rc.borrow();
            if let Some(tex) = sprites.texture()
                && let Some((col, row, cell)) = cell_for(tex, idx, sprite_size)
            {
                let source = Rectangle {
                    x: (col * cell) as f32,
                    y: (row * cell) as f32,
                    width: cell as f32,
                    height: cell as f32,
                };
                d.draw_texture_rec(tex, source, Vector2::new(x.round(), y.round()), tint);
            }
            ()
        })?;
        Ok(())
    })?;
    gfx_tbl.set(
        "spr",
        wrap(lua, spr, "gfx.spr", &["number", "number", "number"])?,
    )?;

    let spr_rc = Rc::clone(ctx.sprites);
    let spr_ex = lua.create_function(
        move |_, (idx, x, y, flip_x, flip_y, rotation, tint_idx, alpha): SprExArgs| {
            let tint = tinted(tint_idx, alpha);
            with_draw(|d| {
                let sprites = spr_rc.borrow();
                if let Some(tex) = sprites.texture()
                    && let Some((col, row, cell)) = cell_for(tex, idx, sprite_size)
                {
                    let sw = if flip_x { -cell } else { cell } as f32;
                    let sh = if flip_y { -cell } else { cell } as f32;
                    let source = Rectangle {
                        x: (col * cell) as f32,
                        y: (row * cell) as f32,
                        width: sw,
                        height: sh,
                    };
                    let half = cell as f32 / 2.0;
                    let dest = Rectangle {
                        x: x.round() + half,
                        y: y.round() + half,
                        width: cell as f32,
                        height: cell as f32,
                    };
                    d.draw_texture_pro(
                        tex,
                        source,
                        dest,
                        Vector2::new(half, half),
                        rotation.to_degrees(),
                        tint,
                    );
                }
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "spr_ex",
        wrap(
            lua,
            spr_ex,
            "gfx.spr_ex",
            &[
                "number", "number", "number", "boolean", "boolean", "number", "number", "number",
            ],
        )?,
    )?;

    let spr_rc = Rc::clone(ctx.sprites);
    let sspr = lua.create_function(
        move |_, (sx, sy, sw, sh, dx, dy, a): (f32, f32, f32, f32, f32, f32, Option<f32>)| {
            let tint = shape_color(0, a);
            with_draw(|d| {
                let sprites = spr_rc.borrow();
                if let Some(tex) = sprites.texture() {
                    let source = Rectangle {
                        x: sx,
                        y: sy,
                        width: sw,
                        height: sh,
                    };
                    d.draw_texture_rec(tex, source, Vector2::new(dx.round(), dy.round()), tint);
                }
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "sspr",
        wrap(
            lua,
            sspr,
            "gfx.sspr",
            &["number", "number", "number", "number", "number", "number"],
        )?,
    )?;

    let spr_rc = Rc::clone(ctx.sprites);
    let sspr_ex = lua.create_function(
        move |_,
              (sx, sy, sw, sh, dx, dy, dw, dh, flip_x, flip_y, rotation, tint_idx, alpha): SsprExArgs| {
            let tint = tinted(tint_idx, alpha);
            with_draw(|d| {
                let sprites = spr_rc.borrow();
                if let Some(tex) = sprites.texture() {
                    let src_w = if flip_x { -sw } else { sw };
                    let src_h = if flip_y { -sh } else { sh };
                    let source = Rectangle { x: sx, y: sy, width: src_w, height: src_h };
                    let half_w = dw / 2.0;
                    let half_h = dh / 2.0;
                    let dest = Rectangle {
                        x: dx.round() + half_w,
                        y: dy.round() + half_h,
                        width: dw,
                        height: dh,
                    };
                    d.draw_texture_pro(
                        tex,
                        source,
                        dest,
                        Vector2::new(half_w, half_h),
                        rotation.to_degrees(),
                        tint,
                    );
                }
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "sspr_ex",
        wrap(
            lua,
            sspr_ex,
            "gfx.sspr_ex",
            &[
                "number", "number", "number", "number", "number", "number", "number", "number",
                "boolean", "boolean", "number", "number", "number",
            ],
        )?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let img = lua.create_function(
        move |_, (name, x, y, a): (LuaString, f32, f32, Option<f32>)| {
            let name = name.to_string_lossy();
            let tint = shape_color(0, a);
            with_draw(|d| {
                let images = img_rc.borrow();
                if let Some(asset) = images.get(&name) {
                    let source = Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: asset.texture.width as f32,
                        height: asset.texture.height as f32,
                    };
                    d.draw_texture_rec(
                        &asset.texture,
                        source,
                        Vector2::new(x.round(), y.round()),
                        tint,
                    );
                }
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "img",
        wrap(lua, img, "gfx.img", &["string", "number", "number"])?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let img_ex = lua.create_function(
        move |_,
              (name, x, y, flip_x, flip_y, rotation, tint_idx, alpha): (
            LuaString,
            f32,
            f32,
            bool,
            bool,
            f32,
            i32,
            f32,
        )| {
            let name = name.to_string_lossy();
            let tint = tinted(tint_idx, alpha);
            with_draw(|d| {
                let images = img_rc.borrow();
                if let Some(asset) = images.get(&name) {
                    let w = asset.texture.width as f32;
                    let h = asset.texture.height as f32;
                    let sw = if flip_x { -w } else { w };
                    let sh = if flip_y { -h } else { h };
                    let source = Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: sw,
                        height: sh,
                    };
                    let half_w = w / 2.0;
                    let half_h = h / 2.0;
                    let dest = Rectangle {
                        x: x.round() + half_w,
                        y: y.round() + half_h,
                        width: w,
                        height: h,
                    };
                    d.draw_texture_pro(
                        &asset.texture,
                        source,
                        dest,
                        Vector2::new(half_w, half_h),
                        rotation.to_degrees(),
                        tint,
                    );
                }
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "img_ex",
        wrap(
            lua,
            img_ex,
            "gfx.img_ex",
            &[
                "string", "number", "number", "boolean", "boolean", "number", "number", "number",
            ],
        )?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let img_sspr = lua.create_function(
        move |_,
              (name, sx, sy, sw, sh, dx, dy, a): (
            LuaString,
            f32,
            f32,
            f32,
            f32,
            f32,
            f32,
            Option<f32>,
        )| {
            let name = name.to_string_lossy();
            let tint = shape_color(0, a);
            with_draw(|d| {
                let images = img_rc.borrow();
                if let Some(asset) = images.get(&name) {
                    let source = Rectangle {
                        x: sx,
                        y: sy,
                        width: sw,
                        height: sh,
                    };
                    d.draw_texture_rec(
                        &asset.texture,
                        source,
                        Vector2::new(dx.round(), dy.round()),
                        tint,
                    );
                }
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "img_sspr",
        wrap(
            lua,
            img_sspr,
            "gfx.img_sspr",
            &[
                "string", "number", "number", "number", "number", "number", "number",
            ],
        )?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let img_sspr_ex =
        lua.create_function(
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
            )| {
                let name = name.to_string_lossy();
                let tint = tinted(tint_idx, alpha);
                with_draw(|d| {
                    let images = img_rc.borrow();
                    if let Some(asset) = images.get(&name) {
                        let src_w = if flip_x { -sw } else { sw };
                        let src_h = if flip_y { -sh } else { sh };
                        let source = Rectangle {
                            x: sx,
                            y: sy,
                            width: src_w,
                            height: src_h,
                        };
                        let half_w = dw / 2.0;
                        let half_h = dh / 2.0;
                        let dest = Rectangle {
                            x: dx.round() + half_w,
                            y: dy.round() + half_h,
                            width: dw,
                            height: dh,
                        };
                        d.draw_texture_pro(
                            &asset.texture,
                            source,
                            dest,
                            Vector2::new(half_w, half_h),
                            rotation.to_degrees(),
                            tint,
                        );
                    }
                    ()
                })?;
                Ok(())
            },
        )?;
    gfx_tbl.set(
        "img_sspr_ex",
        wrap(
            lua,
            img_sspr_ex,
            "gfx.img_sspr_ex",
            &[
                "string", "number", "number", "number", "number", "number", "number", "number",
                "number", "boolean", "boolean", "number", "number", "number",
            ],
        )?,
    )?;
    let spr_rc = Rc::clone(ctx.sprites);
    let sspr_batch = lua.create_function(
        move |_,
              (sx, sy, sw, sh, positions, dw, dh, flip_x, flip_y, rotation, tint_idx, alpha): (
            f32,
            f32,
            f32,
            f32,
            LuaTable,
            f32,
            f32,
            bool,
            bool,
            f32,
            i32,
            f32,
        )| {
            let tint = tinted(tint_idx, alpha);
            let len = positions.raw_len();
            with_draw(|d| -> LuaResult<()> {
                let sprites = spr_rc.borrow();
                if let Some(tex) = sprites.texture() {
                    let src_w = if flip_x { -sw } else { sw };
                    let src_h = if flip_y { -sh } else { sh };
                    let source = Rectangle {
                        x: sx,
                        y: sy,
                        width: src_w,
                        height: src_h,
                    };
                    let half_w = dw / 2.0;
                    let half_h = dh / 2.0;
                    let rot_deg = rotation.to_degrees();
                    let mut i = 1;
                    while i < len {
                        let x: f32 = positions.raw_get(i)?;
                        let y: f32 = positions.raw_get(i + 1)?;
                        let dest = Rectangle {
                            x: x.round() + half_w,
                            y: y.round() + half_h,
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
                Ok(())
            })??;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "sspr_batch",
        wrap(
            lua,
            sspr_batch,
            "gfx.sspr_batch",
            &[
                "number", "number", "number", "number", "table", "number", "number", "boolean",
                "boolean", "number", "number", "number",
            ],
        )?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let img_sspr_batch = lua.create_function(
        move |_,
              (
            name,
            sx,
            sy,
            sw,
            sh,
            positions,
            dw,
            dh,
            flip_x,
            flip_y,
            rotation,
            tint_idx,
            alpha,
        ): (
            LuaString,
            f32,
            f32,
            f32,
            f32,
            LuaTable,
            f32,
            f32,
            bool,
            bool,
            f32,
            i32,
            f32,
        )| {
            let name = name.to_string_lossy();
            let tint = tinted(tint_idx, alpha);
            let len = positions.raw_len();
            with_draw(|d| -> LuaResult<()> {
                let images = img_rc.borrow();
                if let Some(asset) = images.get(&name) {
                    let src_w = if flip_x { -sw } else { sw };
                    let src_h = if flip_y { -sh } else { sh };
                    let source = Rectangle {
                        x: sx,
                        y: sy,
                        width: src_w,
                        height: src_h,
                    };
                    let half_w = dw / 2.0;
                    let half_h = dh / 2.0;
                    let rot_deg = rotation.to_degrees();
                    let mut i = 1;
                    while i < len {
                        let x: f32 = positions.raw_get(i)?;
                        let y: f32 = positions.raw_get(i + 1)?;
                        let dest = Rectangle {
                            x: x.round() + half_w,
                            y: y.round() + half_h,
                            width: dw,
                            height: dh,
                        };
                        d.draw_texture_pro(
                            &asset.texture,
                            source,
                            dest,
                            Vector2::new(half_w, half_h),
                            rot_deg,
                            tint,
                        );
                        i += 2;
                    }
                }
                Ok(())
            })??;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "img_sspr_batch",
        wrap(
            lua,
            img_sspr_batch,
            "gfx.img_sspr_batch",
            &[
                "string", "number", "number", "number", "number", "table", "number", "number",
                "boolean", "boolean", "number", "number", "number",
            ],
        )?,
    )?;

    Ok(())
}
