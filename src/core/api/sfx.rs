//! core/api/sfx.rs (v1.0)
//!
//! Persistent `sfx.*` registration against a shared `SfxLibrary`. Closures
//! `borrow` the library per call, so they work from `_init`, `_update`, and
//! `_draw` without per-frame scope rebinding.

use crate::core::assets::SfxLibrary;
use crate::core::lua::wrap;
use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub fn register_sfx_api(lua: &Lua, sfx: &Rc<RefCell<SfxLibrary<'static>>>) -> LuaResult<()> {
    let sfx_tbl: LuaTable = lua.globals().get("sfx")?;

    let s = Rc::clone(sfx);
    let play = lua.create_function(move |_, name: LuaString| {
        s.borrow().play(&name.to_string_lossy());
        Ok(())
    })?;
    sfx_tbl.set("play", wrap(lua, play, "sfx.play", &["string"])?)?;

    let s = Rc::clone(sfx);
    let play_ex = lua.create_function(
        move |_, (name, volume, pitch, pan): (LuaString, f32, f32, f32)| {
            s.borrow()
                .play_with(&name.to_string_lossy(), volume, pitch, pan);
            Ok(())
        },
    )?;
    sfx_tbl.set(
        "play_ex",
        wrap(
            lua,
            play_ex,
            "sfx.play_ex",
            &["string", "number", "number", "number"],
        )?,
    )?;

    let s = Rc::clone(sfx);
    let stop = lua.create_function(move |_, name: LuaString| {
        s.borrow().stop(&name.to_string_lossy());
        Ok(())
    })?;
    sfx_tbl.set("stop", wrap(lua, stop, "sfx.stop", &["string"])?)?;

    let s = Rc::clone(sfx);
    let stop_all = lua.create_function(move |_, ()| {
        s.borrow().stop_all();
        Ok(())
    })?;
    sfx_tbl.set("stop_all", wrap(lua, stop_all, "sfx.stop_all", &[])?)?;

    let s = Rc::clone(sfx);
    let is_playing = lua.create_function(move |_, name: LuaString| {
        Ok(s.borrow().is_playing(&name.to_string_lossy()))
    })?;
    sfx_tbl.set(
        "is_playing",
        wrap(lua, is_playing, "sfx.is_playing", &["string"])?,
    )?;

    Ok(())
}
