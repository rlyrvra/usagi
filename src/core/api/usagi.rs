//! core/api/usagi.rs (v1.1)
//!
//! Persistent registrations on the `usagi` table: `measure_text`, `save`/`load`,
//! `toggle_fullscreen`/`is_fullscreen`, and `quit`. Each shares its state with
//! the session through a `&'static Font`, a resolved `GameId`, or an `Rc<Cell>`.

use crate::core::lua::wrap;
use crate::core::persistence::game_id::GameId;
use crate::core::persistence::save;
use mlua::Value;
use mlua::prelude::*;
use sola_raylib::prelude::{Font, RaylibFont};
use std::cell::Cell;
use std::rc::Rc;

/// `usagi.measure_text(text) -> (w, h)`. Captures a `&'static Font` so it is
/// callable from `_init` for layout-time pre-measurement. `LuaString` +
/// `to_string_lossy` keeps non-UTF-8 bytes from erroring at the FFI boundary.
pub fn register_usagi_measure_text(lua: &Lua, font: &'static Font) -> LuaResult<()> {
    let usagi: LuaTable = lua.globals().get("usagi")?;
    let measure = lua.create_function(move |_, s: LuaString| {
        let s = s.to_string_lossy();
        let m = font.measure_text(&s, font.base_size() as f32, 0.0);
        Ok((m.x as i32, m.y as i32))
    })?;
    usagi.set(
        "measure_text",
        wrap(lua, measure, "usagi.measure_text", &["string"])?,
    )?;
    Ok(())
}

/// `usagi.save(t)` / `usagi.load()`. `game_id` is resolved once at session
/// creation; each closure takes its own clone because mlua requires `'static`
/// captures.
pub fn register_save_api(lua: &Lua, game_id: GameId) -> LuaResult<()> {
    let usagi: LuaTable = lua.globals().get("usagi")?;

    let id_for_save = game_id.clone();
    let save_fn = lua.create_function(move |lua, value: Value| {
        let json = save::lua_to_json(lua, value)?;
        save::write_save(&id_for_save, &json)
            .map_err(|e| LuaError::external(format!("usagi.save: write: {e}")))?;
        Ok(())
    })?;
    usagi.set("save", wrap(lua, save_fn, "usagi.save", &["table"])?)?;

    let id_for_load = game_id;
    let load = lua.create_function(move |lua, ()| match save::read_save(&id_for_load) {
        Ok(None) => Ok(Value::Nil),
        Ok(Some(s)) => save::json_to_lua(lua, &s),
        Err(e) => Err(LuaError::external(format!("usagi.load: read: {e}"))),
    })?;
    usagi.set("load", wrap(lua, load, "usagi.load", &[])?)?;
    Ok(())
}

/// `usagi.toggle_fullscreen` / `usagi.is_fullscreen`. The cell mirrors
/// `settings.fullscreen`; the session applies the real flip at frame start.
pub fn register_fullscreen_api(lua: &Lua, state: &Rc<Cell<bool>>) -> LuaResult<()> {
    let usagi: LuaTable = lua.globals().get("usagi")?;

    let s = Rc::clone(state);
    let toggle = lua.create_function(move |_, ()| {
        let next = !s.get();
        s.set(next);
        Ok(next)
    })?;
    usagi.set(
        "toggle_fullscreen",
        wrap(lua, toggle, "usagi.toggle_fullscreen", &[])?,
    )?;

    let s = Rc::clone(state);
    let is_fullscreen = lua.create_function(move |_, ()| Ok(s.get()))?;
    usagi.set(
        "is_fullscreen",
        wrap(lua, is_fullscreen, "usagi.is_fullscreen", &[])?,
    )?;
    Ok(())
}

/// `usagi.quit`. Flips a shared flag the frame guard ORs with `should_quit`. On
/// web the flag still flips but the emscripten loop owns lifetime, so the canvas
/// freezes on the last frame rather than tearing down the page.
pub fn register_quit_api(lua: &Lua, flag: &Rc<Cell<bool>>) -> LuaResult<()> {
    let usagi: LuaTable = lua.globals().get("usagi")?;
    let f = Rc::clone(flag);
    let quit = lua.create_function(move |_, ()| {
        f.set(true);
        Ok(())
    })?;
    usagi.set("quit", wrap(lua, quit, "usagi.quit", &[])?)?;
    Ok(())
}

#[cfg(test)]
mod tests;
