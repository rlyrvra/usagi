//! core/api/gfx/text.rs (v1.3)
//!
//! `gfx.text` and `gfx.text_ex` against the user font (bundled monogram when the
//! project ships no `font.png`). Both accept a string or number for the text.
//! `text_ex` rotates about the measured text center, so (x, y) stays the visual
//! top-left at rotation 0.
#![allow(clippy::unused_unit)]

use super::{GfxCtx, shape_color, tinted};
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use mlua::prelude::*;
use sola_raylib::prelude::*;

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    let font_ref = ctx.font;
    let text = lua.create_function(
        move |_, (s, x, y, c, a): (LuaValue, f32, f32, i32, Option<f32>)| {
            let s = s.to_string().unwrap_or_default();
            let tint = shape_color(c, a);
            with_draw(|d| {
                d.draw_text_ex(
                    font_ref,
                    &s,
                    Vector2::new(x.round(), y.round()),
                    font_ref.base_size() as f32,
                    0.0,
                    tint,
                );
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "text",
        wrap(
            lua,
            text,
            "gfx.text",
            &["any", "number", "number", "number"],
        )?,
    )?;

    let text_ex = lua.create_function(
        move |_,
              (s, x, y, scale, rotation, c, alpha, spacing): (
            LuaValue,
            f32,
            f32,
            f32,
            f32,
            i32,
            f32,
            Option<f32>,
        )| {
            let s = s.to_string().unwrap_or_default();
            let base = font_ref.base_size() as f32;
            let font_size = base * scale;
            // Bounds drive the pivot: shift position by half-bounds and pass
            // origin = half-bounds, so rotation centers on the unrotated box.
            let bounds = font_ref.measure_text(&s, font_size, 0.0);
            let half = Vector2::new(bounds.x / 2.0, bounds.y / 2.0);
            let position = Vector2::new(x.round() + half.x, y.round() + half.y);
            let spacing = spacing.unwrap_or(0.0);
            let tint = tinted(c, alpha);
            with_draw(|d| {
                d.draw_text_pro(
                    font_ref,
                    &s,
                    position,
                    half,
                    rotation.to_degrees(),
                    font_size,
                    spacing,
                    tint,
                );
                ()
            })?;
            Ok(())
        },
    )?;
    gfx_tbl.set(
        "text_ex",
        wrap(
            lua,
            text_ex,
            "gfx.text_ex",
            &[
                "any", "number", "number", "number", "number", "number", "number",
            ],
        )?,
    )?;
    let font_ref = ctx.font;
    let texts = lua.create_function(move |_, entries: LuaTable| {
        let mut items: Vec<(String, f32, f32, i32, Option<f32>)> = Vec::new();
        let len = entries.raw_len();
        let mut i = 1;
        while i <= len {
            let e: LuaTable = entries.raw_get(i)?;
            let s: LuaValue = e.raw_get(1)?;
            let s = s.to_string().unwrap_or_default();
            let x: f32 = e.raw_get(2)?;
            let y: f32 = e.raw_get(3)?;
            let c: i32 = e.raw_get(4)?;
            let a: Option<f32> = e.raw_get(5)?;
            items.push((s, x, y, c, a));
            i += 1;
        }
        let base = font_ref.base_size() as f32;
        with_draw(|d| {
            for (s, x, y, c, a) in items {
                let tint = shape_color(c, a);
                d.draw_text_ex(
                    font_ref,
                    &s,
                    Vector2::new(x.round(), y.round()),
                    base,
                    0.0,
                    tint,
                );
            }
            ()
        })?;
        Ok(())
    })?;
    gfx_tbl.set("texts", wrap(lua, texts, "gfx.texts", &["table"])?)?;

    Ok(())
}
