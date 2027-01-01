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

use super::rlgl::emit_sprites;
use super::{GfxCtx, SprExArgs, SsprExArgs, cell_for, shape_color, tinted};
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use mlua::prelude::*;
use sola_raylib::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

// Reused flat read buffer for the table-backed sprite batches. Positions go
// through one `raw_get` crossing per number either way; staging them here
// lets the table path and the FFI-buffer path share `emit_sprites` without
// a per-frame allocation.
thread_local! {
    static BATCH_POSITIONS: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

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
                    let (ox, oy) = asset.src_origin();
                    let (w, h) = asset.src_size();
                    let source = Rectangle {
                        x: ox,
                        y: oy,
                        width: w,
                        height: h,
                    };
                    d.draw_texture_rec(
                        &*asset.texture,
                        source,
                        Vector2::new(x.round(), y.round()),
                        tint,
                    );
                }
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
                    // The native size and the page-space origin: an atlas
                    // member samples its rect inside the page texture, a
                    // standalone texture is the image itself.
                    let (ox, oy) = asset.src_origin();
                    let (w, h) = asset.src_size();
                    let sw = if flip_x { -w } else { w };
                    let sh = if flip_y { -h } else { h };
                    let source = Rectangle {
                        x: ox,
                        y: oy,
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
                        &*asset.texture,
                        source,
                        dest,
                        Vector2::new(half_w, half_h),
                        rotation.to_degrees(),
                        tint,
                    );
                }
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
                    let (ox, oy) = asset.src_origin();
                    let source = Rectangle {
                        x: ox + sx,
                        y: oy + sy,
                        width: sw,
                        height: sh,
                    };
                    d.draw_texture_rec(
                        &*asset.texture,
                        source,
                        Vector2::new(dx.round(), dy.round()),
                        tint,
                    );
                }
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
                        let (ox, oy) = asset.src_origin();
                        let src_w = if flip_x { -sw } else { sw };
                        let src_h = if flip_y { -sh } else { sh };
                        let source = Rectangle {
                            x: ox + sx,
                            y: oy + sy,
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
                            &*asset.texture,
                            source,
                            dest,
                            Vector2::new(half_w, half_h),
                            rotation.to_degrees(),
                            tint,
                        );
                    }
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
            BATCH_POSITIONS.with(|cell| -> LuaResult<()> {
                let mut buf = cell.borrow_mut();
                buf.clear();
                buf.reserve(len);
                let mut i = 1;
                while i < len {
                    let x: f32 = positions.raw_get(i)?;
                    let y: f32 = positions.raw_get(i + 1)?;
                    buf.push(x);
                    buf.push(y);
                    i += 2;
                }
                with_draw(|d| {
                    let sprites = spr_rc.borrow();
                    if let Some(tex) = sprites.texture() {
                        let src_w = if flip_x { -sw } else { sw };
                        let src_h = if flip_y { -sh } else { sh };
                        emit_sprites(tex, sx, sy, src_w, src_h, dw, dh, rotation, tint, &buf, d);
                    }
                })?;
                Ok(())
            })?;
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
            BATCH_POSITIONS.with(|cell| -> LuaResult<()> {
                let mut buf = cell.borrow_mut();
                buf.clear();
                buf.reserve(len);
                let mut i = 1;
                while i < len {
                    let x: f32 = positions.raw_get(i)?;
                    let y: f32 = positions.raw_get(i + 1)?;
                    buf.push(x);
                    buf.push(y);
                    i += 2;
                }
                with_draw(|d| {
                    let images = img_rc.borrow();
                    if let Some(asset) = images.get(&name) {
                        let (ox, oy) = asset.src_origin();
                        let src_w = if flip_x { -sw } else { sw };
                        let src_h = if flip_y { -sh } else { sh };
                        emit_sprites(
                            &*asset.texture,
                            ox + sx,
                            oy + sy,
                            src_w,
                            src_h,
                            dw,
                            dh,
                            rotation,
                            tint,
                            &buf,
                            d,
                        );
                    }
                })?;
                Ok(())
            })?;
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

    // -- image fx (usagi_shapes wave 2) -------------------------------------
    register_image_fx(lua, gfx_tbl, ctx)?;

    Ok(())
}

// ---------------------------------------------------------------------------
// Image fx: img_quad, img_outline, dissolve (docs/0112 wave 2)
// ---------------------------------------------------------------------------

/// Registers the image-fx Draw kinds. All three read the image's CPU
/// mirror (`SpriteAsset::pixels`) or its texture; a missing image is the
/// usual silent no-op.
fn register_image_fx(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    const T: &str = "number";

    // img_quad: the image bent to four corners through one rlgl textured
    // quad (card flips, floors, walls). Corner order (x1,y1)..(x4,y4) maps
    // to UV (0,0), (1,0), (1,1), (0,1); the emission follows fill_polygon's
    // culling rule (reverse when the shoelace area is clockwise on screen).
    let img_rc = Rc::clone(ctx.images);
    let img_quad = lua.create_function(
        move |_,
              (name, x1, y1, x2, y2, x3, y3, x4, y4, a): (
            LuaString,
            f32,
            f32,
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
            with_draw(|_d| {
                // The handle keeps the draw-scope guard alive; the quad
                // itself emits through rlgl (rlSetTexture flushes the
                // pending 2D batch when the texture differs).
                let images = img_rc.borrow();
                if let Some(asset) = images.get(&name) {
                    // UV 0..1 spans the IMAGE; an atlas member remaps into
                    // its page rect (a standalone texture spans 0..1 already).
                    let (ox, oy) = asset.src_origin();
                    let (nw, nh) = asset.src_size();
                    let tw = asset.texture.width as f32;
                    let th = asset.texture.height as f32;
                    let uv = |u: f32, v: f32| -> (f32, f32) {
                        ((ox + u * nw) / tw, (oy + v * nh) / th)
                    };
                    let corners = [
                        (x1, y1, 0.0, 0.0),
                        (x2, y2, 1.0, 0.0),
                        (x3, y3, 1.0, 1.0),
                        (x4, y4, 0.0, 1.0),
                    ];
                    // Same shoelace + rule fill_polygon applies: signed area
                    // > 0 is clockwise on screen, and raylib's culling wants
                    // those verts reversed before emission.
                    let area = 0.5
                        * ((x1 * y2 - x2 * y1)
                            + (x2 * y3 - x3 * y2)
                            + (x3 * y4 - x4 * y3)
                            + (x4 * y1 - x1 * y4));
                    let ordered: &[(f32, f32, f32, f32)] = if area > 0.0 {
                        // Reverse the fan: p1, p4, p3, p2 keeps adjacency.
                        &[corners[0], corners[3], corners[2], corners[1]]
                    } else {
                        &corners
                    };
                    unsafe {
                        rl_set_texture(asset.texture.id);
                        rl_begin(RL_QUADS);
                        rl_color4ub(tint.r, tint.g, tint.b, tint.a);
                        for (px, py, u, v) in ordered {
                            let (u, v) = uv(*u, *v);
                            rl_tex_coord2f(u, v);
                            rl_vertex2f(*px, *py);
                        }
                        rl_end();
                    }
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "img_quad",
        wrap(
            lua,
            img_quad,
            "gfx.img_quad",
            &["string", T, T, T, T, T, T, T, T, "any"],
        )?,
    )?;

    // img_outline: a 1px silhouette hugging the image. Edge pixels (an
    // opaque pixel with a transparent 8-neighbor) stamp their color into
    // the empty neighbors, then the image draws on top — one pass, no
    // cached copies, palette-exact.
    let img_rc = Rc::clone(ctx.images);
    let img_outline = lua.create_function(
        move |_, (name, x, y, c, a): (LuaString, f32, f32, i32, Option<f32>)| {
            let name = name.to_string_lossy();
            let tint = shape_color(c, a);
            with_draw(|d| {
                let images = img_rc.borrow();
                if let Some(asset) = images.get(&name) {
                    let px = &asset.pixels;
                    let (w, h) = (asset.width(), asset.height());
                    let at = |u: i32, v: i32| -> Option<Color> {
                        if u < 0 || v < 0 || u >= w || v >= h {
                            None
                        } else {
                            px.get(u, v).filter(|c| c.a > 0)
                        }
                    };
                    for v in 0..h {
                        for u in 0..w {
                            if at(u, v).is_none() {
                                continue;
                            }
                            for (dx, dy) in NEIGHBORS_8 {
                                if at(u + dx, v + dy).is_none() {
                                    d.draw_rectangle(
                                        x.round() as i32 + u + dx,
                                        y.round() as i32 + v + dy,
                                        1,
                                        1,
                                        tint,
                                    );
                                }
                            }
                        }
                    }
                    let (ox, oy) = asset.src_origin();
                    d.draw_texture_rec(
                        &*asset.texture,
                        Rectangle {
                            x: ox,
                            y: oy,
                            width: w as f32,
                            height: h as f32,
                        },
                        Vector2::new(x.round(), y.round()),
                        shape_color(0, None),
                    );
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "img_outline",
        wrap(
            lua,
            img_outline,
            "gfx.img_outline",
            &["string", T, T, T, "any"],
        )?,
    )?;

    // dissolve: the image breaking into pixels. progress 0 = the plain
    // image (one draw), 1 = gone; between, every pixel whose deterministic
    // hash fell below the progress disappears. The keep-mask is a pure
    // function of (x, y, progress) — no RNG, reload-stable.
    let img_rc = Rc::clone(ctx.images);
    let dissolve = lua.create_function(
        move |_, (name, x, y, progress): (LuaString, f32, f32, f32)| {
            let name = name.to_string_lossy();
            let progress = progress.clamp(0.0, 1.0);
            with_draw(|d| {
                let images = img_rc.borrow();
                if let Some(asset) = images.get(&name) {
                    if progress <= 0.0 {
                        d.draw_texture_rec(
                            &*asset.texture,
                            Rectangle {
                                x: 0.0,
                                y: 0.0,
                                width: asset.texture.width as f32,
                                height: asset.texture.height as f32,
                            },
                            Vector2::new(x.round(), y.round()),
                            Color::new(255, 255, 255, 255),
                        );
                    } else if progress < 1.0 {
                        let px = &asset.pixels;
                        for v in 0..asset.height() {
                            for u in 0..asset.width() {
                                if pixel_hash(u, v) < progress {
                                    continue;
                                }
                                if let Some(c) = px.get(u, v)
                                    && c.a > 0
                                {
                                    d.draw_rectangle(
                                        x.round() as i32 + u,
                                        y.round() as i32 + v,
                                        1,
                                        1,
                                        c,
                                    );
                                }
                            }
                        }
                    }
                }
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "dissolve",
        wrap(lua, dissolve, "gfx.dissolve", &["string", T, T, T])?,
    )?;

    Ok(())
}

/// The 8-neighborhood for the outline stamp (diagonals included so the
/// outline hugs corners without pinching).
const NEIGHBORS_8: [(i32, i32); 8] = [
    (-1, -1),
    (0, -1),
    (1, -1),
    (-1, 0),
    (1, 0),
    (-1, 1),
    (0, 1),
    (1, 1),
];

/// Deterministic per-pixel hash in 0..1 (the dissolve keep-mask). A pure
/// integer mix — no RNG state, so a reload replays the same dissolve.
fn pixel_hash(u: i32, v: i32) -> f32 {
    let x = (u as u32).wrapping_mul(73856093) ^ (v as u32).wrapping_mul(19349663);
    ((x >> 8) & 0xFFFF) as f32 / 65535.0
}

// rlgl primitives for the img_quad emission (same declarations as
// rlgl.rs — resolved from the statically linked raylib library).
unsafe extern "C" {
    fn rlSetTexture(id: u32);
    fn rlBegin(mode: i32);
    fn rlEnd();
    fn rlColor4ub(r: u8, g: u8, b: u8, a: u8);
    fn rlTexCoord2f(u: f32, v: f32);
    fn rlVertex2f(x: f32, y: f32);
}

/// rlgl.h `RL_QUADS`.
const RL_QUADS: i32 = 0x0007;

// Thin wrappers so the unsafe externs stay private to this module's
// emission block without sprinkling `unsafe` over the closure body.
unsafe fn rl_set_texture(id: u32) {
    unsafe { rlSetTexture(id) }
}
unsafe fn rl_begin(mode: i32) {
    unsafe { rlBegin(mode) }
}
unsafe fn rl_end() {
    unsafe { rlEnd() }
}
unsafe fn rl_color4ub(r: u8, g: u8, b: u8, a: u8) {
    unsafe { rlColor4ub(r, g, b, a) }
}
unsafe fn rl_tex_coord2f(u: f32, v: f32) {
    unsafe { rlTexCoord2f(u, v) }
}
unsafe fn rl_vertex2f(x: f32, y: f32) {
    unsafe { rlVertex2f(x, y) }
}

/// The dissolve keep-mask hash, unit-tested for determinism and range.
#[cfg(test)]
mod image_fx_tests {
    use super::*;

    #[test]
    fn pixel_hash_is_deterministic_and_in_range() {
        for u in 0..64 {
            for v in 0..64 {
                let h = pixel_hash(u, v);
                assert!((0.0..=1.0).contains(&h), "hash out of range {h}");
                assert_eq!(h, pixel_hash(u, v), "hash not pure");
            }
        }
        // Different pixels hash differently (a degenerate all-same mask
        // would make dissolve pop in one frame).
        let spread: std::collections::HashSet<u32> = (0..16)
            .map(|i| (pixel_hash(i, 0) * 65535.0) as u32)
            .collect();
        assert!(spread.len() > 8, "hash too clustered: {spread:?}");
    }
}
