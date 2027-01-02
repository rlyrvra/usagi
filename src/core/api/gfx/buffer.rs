//! core/api/gfx/buffer.rs (v1.2) — engine-owned FFI draw buffers, both backends.
//!
//! The table-backed batch functions pay one `lua_rawget` crossing per
//! position number. At 100k sprites that is ~200k crossings per frame —
//! the single largest CPU cost after the physics loop itself. This module
//! closes that gap: the engine owns a pinned `f32` buffer, hands its
//! address to Lua once, and the game fills it without per-number table
//! traffic. The batch draw reads the memory directly — zero crossings per
//! sprite.
//!
//! Availability: both backends, one API shape (v1.2 — the fill mechanism is
//! the only per-backend difference, and it lives here, in the engine):
//! - **LuaJIT** fills through the FFI: `ffi.cast("float*",
//!   gfx.buffer_addr(buf))` with plain JIT-compiled stores — zero
//!   crossings per sprite.
//! - **Lua 5.5** has no FFI, so the engine carries the fill on the buffer
//!   userdata itself: `buf:put(slot, x, y)` writes one sprite (one
//!   crossing per sprite, no table traffic) and `buf:pack(bytes)` bulk
//!   fills from a `string.pack` blob (one crossing per frame). Both are
//!   registered under LuaJIT too, so a game can use one fill API across
//!   flavors when it wants.
//!
//! Safety model (v1.1 — Android 14 SIGSEGV fix, unchanged):
//! - `gfx.buffer_addr` returns a **lightuserdata**, not a number. On GC64
//!   LuaJIT stores lightuserdata in a full 64-bit slot, so `ffi.cast` moves
//!   the pointer verbatim. Round-tripping an address through a Lua number
//!   (double) is a fault class, not a style choice: every bit above 2^53
//!   silently truncates, MTE/TBI-tagged heap pointers lose their tag byte,
//!   and the DUALNUM number-handling paths were exactly what upstream
//!   LuaJIT kept patching. The cast in Lua is the one ABI-stable channel.
//! - The buffer is engine-owned userdata, **pinned for the session** in the
//!   Lua registry: its address stays valid even if the game drops its last
//!   Lua reference, so a cached `float*` in Lua can never dangle mid-frame.
//! - The engine never grows a buffer — capacity is fixed at creation.
//! - `count` is validated against capacity on every call.
//! - Writes race nothing: Lua and the draw loop are the same thread; the
//!   draw borrows the buffer immutably only while emitting.
#![allow(clippy::unused_unit, clippy::type_complexity)]

use super::rlgl::emit_sprites;
use super::tinted;
use crate::core::draw_context::with_draw_deferred;
use crate::core::lua::wrap;
use mlua::prelude::*;
use std::cell::RefCell;

/// Engine-owned flat `f32` draw buffer. Two floats per sprite (x, y pairs),
/// filled from LuaJIT through the FFI pointer or from Lua 5.5 through
/// `buf:put` / `buf:pack`, consumed by `*_batch_buf`.
pub(crate) struct DrawBuffer {
    data: RefCell<Vec<f32>>,
}

impl LuaUserData for DrawBuffer {
    fn add_methods<M: LuaUserDataMethods<Self>>(methods: &mut M) {
        // v1.1: a lightuserdata, matching `gfx.buffer_addr` (see the module
        // header — the address must never travel through a Lua number).
        methods.add_method("addr", |_, this, ()| {
            Ok(LuaLightUserData(
                this.data.borrow().as_ptr() as *mut std::ffi::c_void
            ))
        });
        methods.add_method("cap", |_, this, ()| Ok(this.data.borrow().len()));
        // v1.2: the Lua 5.5 fill path, one crossing per sprite. `slot` is a
        // 0-based sprite index; each sprite consumes two f32 slots (x, y).
        methods.add_method("put", |_, this, (slot, x, y): (i64, f32, f32)| {
            let mut data = this.data.borrow_mut();
            let slot = slot as i128;
            let cap_sprites = (data.len() / 2) as i128;
            if slot < 0 || slot >= cap_sprites {
                return Err(mlua::Error::external(format!(
                    "buf:put: slot {slot} out of capacity of {cap_sprites} sprites"
                )));
            }
            let i = slot as usize * 2;
            data[i] = x;
            data[i + 1] = y;
            Ok(())
        });
        // v1.2: the Lua 5.5 bulk fill, one crossing per frame. `bytes` is
        // the output of `string.pack` with little-endian `f` fields
        // (`"<" .. ("f"):rep(n)`) — plain VM work, no per-number engine
        // crossings. The blob overwrites the buffer from slot 0 and must
        // be a whole number of 4-byte floats that fits the capacity.
        methods.add_method("pack", |_, this, bytes: LuaString| {
            let src = bytes.as_bytes();
            if !src.len().is_multiple_of(4) {
                return Err(mlua::Error::external(format!(
                    "buf:pack: byte length {} is not a multiple of 4 (pack with 'f' fields)",
                    src.len()
                )));
            }
            let n = src.len() / 4;
            let mut data = this.data.borrow_mut();
            if n > data.len() {
                return Err(mlua::Error::external(format!(
                    "buf:pack: {} floats exceed the buffer capacity of {} floats",
                    n,
                    data.len()
                )));
            }
            for (dst, chunk) in data[..n].iter_mut().zip(src.as_chunks::<4>().0) {
                *dst = f32::from_le_bytes(*chunk);
            }
            Ok(())
        });
    }
}

// Session-pinned buffers. `create_registry_value` anchors the userdata in
// the Lua registry; holding the key alive keeps the entry, so a created
// buffer outlives every Lua reference to it and a cached `float*` can never
// point at freed memory. Keys are kept for the process lifetime: buffers are
// created O(few) per game, and F5 hard resets replace the whole VM (the
// stale keys keep only the dead VM's tiny registry alive until exit).
thread_local! {
    static PINNED_BUFFERS: RefCell<Vec<mlua::RegistryKey>> = const { RefCell::new(Vec::new()) };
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
    with_floats(buf, (count * 2.0) as f64, fn_name, f)
}

/// Validates a raw float budget against a DrawBuffer and runs `f` with the
/// exact slice. The v1.3 GPU staging path (`gfx.gpu_pxs_draw(buf, count)` &
/// friends) fills a buffer with `count * stride` floats — not the 2-float
/// sprite pairs `with_positions` assumes — so the prim families validate
/// through this shared entry point. Validation happens before any draw so
/// bad calls error without touching the render pass.
pub(super) fn with_floats<R>(
    buf: &LuaAnyUserData,
    floats: f64,
    fn_name: &str,
    f: impl FnOnce(&[f32]) -> LuaResult<R>,
) -> LuaResult<R> {
    let db = buf.borrow::<DrawBuffer>()?;
    let data = db.data.borrow();
    // `is_finite` covers NaN (so no negated-comparison subtlety); `< 0` is
    // the negative case.
    if !floats.is_finite() || floats < 0.0 {
        return Err(mlua::Error::external(format!(
            "{fn_name}: float count must be a finite number >= 0"
        )));
    }
    let n = floats as usize;
    if n > data.len() {
        return Err(mlua::Error::external(format!(
            "{fn_name}: {n} floats exceed the buffer capacity of {} floats",
            data.len(),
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
        let ud = lua_.create_userdata(DrawBuffer {
            data: RefCell::new(vec![0.0; cap as usize]),
        })?;
        // Pin for the session (see PINNED_BUFFERS): the FFI pointer games
        // cache must stay valid for the whole run, not just until GC.
        let key = lua_.create_registry_value(ud.clone())?;
        PINNED_BUFFERS.with(|p| p.borrow_mut().push(key));
        Ok(ud)
    })?;
    gfx_tbl.set("buffer", wrap(lua, buffer, "gfx.buffer", &["number"])?)?;

    let buffer_addr = lua.create_function(|_, buf: LuaAnyUserData| {
        let db = buf.borrow::<DrawBuffer>()?;
        // Lightuserdata, not a number — see the module header.
        Ok(LuaLightUserData(
            db.data.borrow().as_ptr() as *mut std::ffi::c_void
        ))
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
                // deferred: the quads JOIN the vb accumulation window
                // (consecutive batch calls flush as one upload + draw).
                with_draw_deferred(|d| {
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
                // deferred: the quads JOIN the vb accumulation window
                // (consecutive batch calls flush as one upload + draw).
                with_draw_deferred(|d| {
                    let images = image_rc.borrow();
                    if let Some(asset) = images.get(&name) {
                        // Page-space source: an atlas member's origin offsets
                        // the shared page texture (a standalone is 0,0).
                        let (ox, oy) = asset.src_origin();
                        emit_sprites(
                            &asset.texture,
                            ox + sx,
                            oy + sy,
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

    /// A fresh 8-float buffer (4 sprites) shared by the fill-path tests.
    fn new_buffer(lua: &Lua, floats: usize) -> LuaAnyUserData {
        lua.create_userdata(DrawBuffer {
            data: RefCell::new(vec![0.0; floats]),
        })
        .unwrap()
    }

    /// Validation contract: valid counts produce an exact-length slice,
    /// over-capacity and negative counts error before any draw work, and
    /// the userdata methods expose stable capacity/address.
    #[test]
    fn buffer_validation() {
        let lua = unsafe { Lua::unsafe_new() };
        let ud = new_buffer(&lua, 8); // 4 sprites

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
        // The address travels as a lightuserdata (v1.1) and must be stable:
        // compare the raw pointers, exactly what `ffi.cast` receives in Lua.
        let a1: LuaLightUserData = ud.call_method("addr", ()).unwrap();
        let a2: LuaLightUserData = ud.call_method("addr", ()).unwrap();
        assert_eq!(a1.0, a2.0, "buffer address must be stable");
        assert!(!a1.0.is_null(), "addr must never be null");
    }

    /// The v1.2 fill paths (both registered, both backends): `put` writes
    /// one sprite per call at a validated slot, `pack` bulk-fills from a
    /// little-endian `string.pack` blob, and both surface the same
    /// validation errors as the draw path.
    #[test]
    fn buffer_fill_paths() {
        let lua = unsafe { Lua::unsafe_new() };
        let ud = new_buffer(&lua, 8); // 4 sprites

        // put: one sprite at a validated slot.
        ud.call_method::<()>("put", (0i64, 1.5f32, 2.5f32)).unwrap();
        ud.call_method::<()>("put", (3i64, 7.0f32, 8.0f32)).unwrap();
        let got = with_positions(&ud, 4.0, "t", |p| Ok(p.to_vec())).unwrap();
        assert_eq!(got[0], 1.5);
        assert_eq!(got[1], 2.5);
        assert_eq!(got[6], 7.0);
        assert_eq!(got[7], 8.0);

        // put: out-of-range slots error without writing.
        let err = ud
            .call_method::<()>("put", (4i64, 0.0f32, 0.0f32))
            .unwrap_err();
        assert!(err.to_string().contains("out of capacity"), "{err}");
        let err = ud
            .call_method::<()>("put", (-1i64, 0.0f32, 0.0f32))
            .unwrap_err();
        assert!(err.to_string().contains("out of capacity"), "{err}");

        // pack: one crossing fills the whole buffer, little-endian 'f'
        // fields, exactly what string.pack("<ff", x, y) produces.
        let mut blob = Vec::with_capacity(16);
        blob.extend_from_slice(&9.0f32.to_le_bytes());
        blob.extend_from_slice(&10.0f32.to_le_bytes());
        blob.extend_from_slice(&11.0f32.to_le_bytes());
        blob.extend_from_slice(&12.0f32.to_le_bytes());
        let s = lua.create_string(&blob).unwrap();
        ud.call_method::<()>("pack", s).unwrap();
        let got = with_positions(&ud, 2.0, "t", |p| Ok(p.to_vec())).unwrap();
        assert_eq!(got, vec![9.0, 10.0, 11.0, 12.0]);
        // Slots past the blob keep their previous values (pack overwrites
        // from slot 0, never clears the rest — the earlier put at slot 3
        // still holds 7.0/8.0).
        let got = with_positions(&ud, 4.0, "t", |p| Ok(p.to_vec())).unwrap();
        assert_eq!(&got[4..], &[0.0, 0.0, 7.0, 8.0]);

        // pack: non-multiple-of-4 and over-capacity blobs error.
        let s = lua.create_string([0u8, 1, 2, 3, 4, 5]).unwrap();
        let err = ud.call_method::<()>("pack", s).unwrap_err();
        assert!(err.to_string().contains("multiple of 4"), "{err}");
        let big = vec![0u8; 48]; // 48 bytes = 12 floats > the 8-float buffer
        let s = lua.create_string(&big).unwrap();
        let err = ud.call_method::<()>("pack", s).unwrap_err();
        assert!(
            err.to_string().contains("exceed the buffer capacity"),
            "{err}"
        );
    }
}
