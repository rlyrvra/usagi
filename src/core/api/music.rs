//! core/api/music.rs (v1.0)
//!
//! Persistent `music.*` registration against a shared `MusicLibrary`. Closures
//! `borrow_mut` per call, so a title track can start from `_init`. Lua is
//! single-threaded and no callback recurses into another, so the runtime borrow
//! check stays satisfied.

use crate::core::assets::MusicLibrary;
use crate::core::lua::wrap;
use mlua::prelude::*;
use std::cell::RefCell;
use std::rc::Rc;

pub fn register_music_api(lua: &Lua, music: &Rc<RefCell<MusicLibrary<'static>>>) -> LuaResult<()> {
    let music_tbl: LuaTable = lua.globals().get("music")?;

    let m = Rc::clone(music);
    let play = lua.create_function(move |_, name: LuaString| {
        m.borrow_mut().play(&name.to_string_lossy());
        Ok(())
    })?;
    music_tbl.set("play", wrap(lua, play, "music.play", &["string"])?)?;

    let m = Rc::clone(music);
    let loop_ = lua.create_function(move |_, name: LuaString| {
        m.borrow_mut().loop_(&name.to_string_lossy());
        Ok(())
    })?;
    music_tbl.set("loop", wrap(lua, loop_, "music.loop", &["string"])?)?;

    let m = Rc::clone(music);
    let stop = lua.create_function(move |_, ()| {
        m.borrow_mut().stop();
        Ok(())
    })?;
    music_tbl.set("stop", wrap(lua, stop, "music.stop", &[])?)?;

    let m = Rc::clone(music);
    let play_ex = lua.create_function(
        move |_, (name, volume, pitch, pan, looping): (LuaString, f32, f32, f32, bool)| {
            m.borrow_mut()
                .play_with(&name.to_string_lossy(), volume, pitch, pan, looping);
            Ok(())
        },
    )?;
    music_tbl.set(
        "play_ex",
        wrap(
            lua,
            play_ex,
            "music.play_ex",
            &["string", "number", "number", "number", "boolean"],
        )?,
    )?;

    let m = Rc::clone(music);
    let mutate = lua.create_function(move |_, (v, p, pan): (f32, f32, f32)| {
        m.borrow_mut().mutate(v, p, pan);
        Ok(())
    })?;
    music_tbl.set(
        "mutate",
        wrap(lua, mutate, "music.mutate", &["number", "number", "number"])?,
    )?;

    Ok(())
}
