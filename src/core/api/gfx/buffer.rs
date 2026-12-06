//! core/api/gfx/buffer.rs (v1.0) — LuaJIT-only FFI draw buffers.
//!
//! The table-backed batch functions pay one `lua_rawget` crossing per
//! position number. At 100k sprites that is ~200k crossings per frame —
//! the single largest CPU cost after the physics loop itself. This module
//! closes that gap for the LuaJIT flavor: the engine owns a pinned `f32`
//! buffer, hands its address to Lua once, and LuaJIT fills it through the
//! FFI (`ffi.cast("float*", gfx.buffer_addr(buf))`) with plain JIT-compiled
//! stores. The batch draw reads the memory directly — zero crossings per
//! sprite.
//!
//! Availability: registered only under the `luajit` feature. Lua 5.x games
//! have no FFI and keep the (already batched) table path.
//!
//! Safety model:
//! - The buffer is engine-owned userdata; its address stays valid for the
//!   lifetime of the userdata. The engine never grows it — capacity is
//!   fixed at creation, so a cached `float*` in Lua never dangles.
//! - `count` is validated against capacity on every call.
//! - Writes race nothing: Lua and the draw loop are the same thread; the
//!   draw borrows the buffer immutably only while emitting.
#![allow(clippy::unused_unit, clippy::type_complexity)]

use super::rlgl::emit_sprites;
use super::tinted;
use crate::core::draw_context::with_draw;
use crate::core::lua::wrap;
use mlua::prelude::*;
use std::cell::RefCell;

/// Engine-owned flat `f32` draw buffer. Two floats per sprite (x, y pairs),
/// written from LuaJIT through the FFI pointer, consumed by `*_batch_buf`.
pub(crate) struct DrawBuffer {
    data: RefCell<Vec<f32>>,
}

impl LuaUserData for DrawBuffer {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        methods.add_method("addr", |_, this, ()| {
            Ok(this.data.borrow().as_ptr() as usize)
        });
        methods.add_method("cap", |_, this, ()| Ok(this.data.borrow().len()));
    }
}

/// Validates a `(buf, count)` pair and runs `f` with the position slice.
/// Validation happens before any draw so bad calls error without touching
/// the render pass.
fn with_positions<R>(
    buf: &LuaAnyUserData,
    count: f32,
    fn_name: &str,
    f: impl FnOnce(&[f32]) -> LuaResult<R>,
) -> LuaResult<R> {
    let db = buf.borrow::<DrawBuffer>()?;
    let data = db.data.borrow();
    // `is_finite` covers NaN (so no negated-comparison subtlety); `< 0` is
    // the negative case.
    if !count.is_finite() || count < 0.0 {
        return Err(mlua::Error::external(format!(
            "{fn_name}: count must be a finite number >= 0"
        )));
    }
    let n = (count * 2.0) as usize;
    if n > data.len() {
        return Err(mlua::Error::external(format!(
            "{fn_name}: {count} sprites exceed the buffer capacity of {} sprites",
            data.len() / 2,
        )));
    }
    f(&data[..n])
}

pub(super) fn register(lua: &Lua, gfx_tbl: &LuaTable, ctx: &super::GfxCtx<'_>) -> LuaResult<()> {
    let spr_rc = std::rc::Rc::clone(ctx.sprites);
    let img_rc = std::rc::Rc::clone(ctx.images);

    let buffer = lua.create_function(|lua_, cap: i32| {
        if cap < 0 {
            return Err(mlua::Error::external("gfx.buffer: capacity must be >= 0"));
        }
        lua_.create_userdata(DrawBuffer {
            data: RefCell::new(vec![0.0; cap as usize]),
        })
    })?;
    gfx_tbl.set("buffer", wrap(lua, buffer, "gfx.buffer", &["number"])?)?;

    let buffer_addr = lua.create_function(|_, buf: LuaAnyUserData| {
        let db = buf.borrow::<DrawBuffer>()?;
        Ok(db.data.borrow().as_ptr() as usize)
    })?;
    gfx_tbl.set(
        "buffer_addr",
        wrap(lua, buffer_addr, "gfx.buffer_addr", &["userdata"])?,
    )?;

    let sheet_rc = std::rc::Rc::clone(&spr_rc);
    let sspr_batch_buf = lua.create_function(
        move |_,
              (buf, count, sx, sy, sw, sh, dw, dh, flip_x, flip_y, rotation, tint_idx, alpha): (
            LuaAnyUserData,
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
            let tint = tinted(tint_idx, alpha);
            let src_w = if flip_x { -sw } else { sw };
            let src_h = if flip_y { -sh } else { sh };
            with_positions(&buf, count, "gfx.sspr_batch_buf", |positions| {
                with_draw(|d| {
                    let sprites = sheet_rc.borrow();
                    if let Some(tex) = sprites.texture() {
                        emit_sprites(
                            tex, sx, sy, src_w, src_h, dw, dh, rotation, tint, positions, d,
                        );
                    }
                    ()
                })?;
                Ok(())
            })
        },
    )?;
    gfx_tbl.set(
        "sspr_batch_buf",
        wrap(
            lua,
            sspr_batch_buf,
            "gfx.sspr_batch_buf",
            &[
                "userdata", "number", "number", "number", "number", "number", "number", "number",
                "boolean", "boolean", "number", "number", "number",
            ],
        )?,
    )?;

    let image_rc = std::rc::Rc::clone(&img_rc);
    let img_sspr_batch_buf = lua.create_function(
        move |_,
              (
            name,
            buf,
            count,
            sx,
            sy,
            sw,
            sh,
            dw,
            dh,
            flip_x,
            flip_y,
            rotation,
            tint_idx,
            alpha,
        ): (
            LuaString,
            LuaAnyUserData,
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
            let src_w = if flip_x { -sw } else { sw };
            let src_h = if flip_y { -sh } else { sh };
            with_positions(&buf, count, "gfx.img_sspr_batch_buf", |positions| {
                with_draw(|d| {
                    let images = image_rc.borrow();
                    if let Some(asset) = images.get(&name) {
                        emit_sprites(
                            &asset.texture,
                            sx,
                            sy,
                            src_w,
                            src_h,
                            dw,
                            dh,
                            rotation,
                            tint,
                            positions,
                            d,
                        );
                    }
                    ()
                })?;
                Ok(())
            })
        },
    )?;
    gfx_tbl.set(
        "img_sspr_batch_buf",
        wrap(
            lua,
            img_sspr_batch_buf,
            "gfx.img_sspr_batch_buf",
            &[
                "string", "userdata", "number", "number", "number", "number", "number", "number",
                "number", "boolean", "boolean", "number", "number", "number",
            ],
        )?,
    )?;

    Ok(())
}

#[cfg(test)]
mod tests {
    use mlua::prelude::*;

    use super::{DrawBuffer, with_positions};
    use std::cell::RefCell;

    /// Validation contract: valid counts produce an exact-length slice,
    /// over-capacity and negative counts error before any draw work, and
    /// the userdata methods expose stable capacity/address.
    #[test]
    fn buffer_validation() {
        let lua = unsafe { Lua::unsafe_new() };
        let ud = lua
            .create_userdata(DrawBuffer {
                data: RefCell::new(vec![0.0; 8]), // 4 sprites
            })
            .unwrap();

        // Valid count: closure sees exactly 2*count slots.
        let seen = with_positions(&ud, 2.0, "t", |p| Ok(p.len())).unwrap();
        assert_eq!(seen, 4);
        // Fractional counts truncate to whole floats (odd tails are dropped
        // by the emitter's pair loop, same as the table path).
        let seen = with_positions(&ud, 1.9, "t", |p| Ok(p.len())).unwrap();
        assert_eq!(seen, 3);

        // Over capacity.
        let err = with_positions::<()>(&ud, 5.0, "t", |_| Ok(())).unwrap_err();
        assert!(
            err.to_string().contains("exceed the buffer capacity"),
            "unexpected error: {err}"
        );
        // Negative / non-finite.
        let err = with_positions::<()>(&ud, -1.0, "t", |_| Ok(())).unwrap_err();
        assert!(
            err.to_string().contains("count must be"),
            "unexpected error: {err}"
        );

        // Userdata surface.
        let cap: usize = ud.call_method("cap", ()).unwrap();
        assert_eq!(cap, 8);
        let a1: usize = ud.call_method("addr", ()).unwrap();
        let a2: usize = ud.call_method("addr", ()).unwrap();
        assert_eq!(a1, a2, "buffer address must be stable");
    }
}
