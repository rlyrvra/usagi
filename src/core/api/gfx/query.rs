//! core/api/gfx/query.rs (v1.0)
//!
//! Persistent readers: CPU pixel mirrors and named-image metadata. No render
//! target, so these are callable from `_init`. `get_px` still returns nils until
//! the first completed frame, and latches the per-frame GPU readback on first
//! call so games that never read pixels don't pay for it.

use super::GfxCtx;
use crate::core::lua::wrap;
use crate::core::pixels::{read_image_px, read_screen, read_sprite};
use mlua::prelude::*;
use std::rc::Rc;

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &GfxCtx<'_>) -> LuaResult<()> {
    let sp = Rc::clone(ctx.screen_pixels);
    let spu = Rc::clone(ctx.screen_px_used);
    let get_px = lua.create_function(move |_, (x, y): (f32, f32)| {
        spu.set(true);
        Ok(read_screen(sp.borrow().as_ref(), x, y))
    })?;
    gfx_tbl.set(
        "get_px",
        wrap(lua, get_px, "gfx.get_px", &["number", "number"])?,
    )?;

    let spr_rc = Rc::clone(ctx.sprites);
    let cell = ctx.sprite_size;
    let get_spr_px = lua.create_function(move |_, (idx, x, y): (i32, f32, f32)| {
        let sprites = spr_rc.borrow();
        Ok(read_sprite(sprites.pixels(), cell, idx, x, y))
    })?;
    gfx_tbl.set(
        "get_spr_px",
        wrap(
            lua,
            get_spr_px,
            "gfx.get_spr_px",
            &["number", "number", "number"],
        )?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let get_img_px = lua.create_function(move |_, (name, x, y): (LuaString, f32, f32)| {
        let name = name.to_string_lossy();
        let images = img_rc.borrow();
        Ok(read_image_px(
            images.get(&name).map(|asset| &asset.pixels),
            x,
            y,
        ))
    })?;
    gfx_tbl.set(
        "get_img_px",
        wrap(
            lua,
            get_img_px,
            "gfx.get_img_px",
            &["string", "number", "number"],
        )?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let img_size = lua.create_function(move |_, name: LuaString| {
        let name = name.to_string_lossy();
        let images = img_rc.borrow();
        match images.get(&name) {
            Some(asset) => Ok((Some(asset.width()), Some(asset.height()))),
            None => Ok((None, None)),
        }
    })?;
    gfx_tbl.set(
        "img_size",
        wrap(lua, img_size, "gfx.img_size", &["string"])?,
    )?;

    let img_rc = Rc::clone(ctx.images);
    let has_img = lua.create_function(move |_, name: LuaString| {
        Ok(img_rc.borrow().contains(&name.to_string_lossy()))
    })?;
    gfx_tbl.set("has_img", wrap(lua, has_img, "gfx.has_img", &["string"])?)?;

    Ok(())
}
