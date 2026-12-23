//! core/api/data.rs (v1.1)
//!
//! `usagi.read_json` / `read_text` / `to_json` / `write_json` / `write_text`.
//! Readers hit the vfs fresh on every call so data-mtime reload works;
//! `safe_rel_path` in vfs rejects escapes. `to_json` shares the shape
//! validator with `usagi.save`; the writers are its dev-only counterpart
//! (docs/0108 E2.2) — the disk backend honors them, every other backend
//! (bundle/web) errors, so shipped builds can't write into themselves.
//!
//! Register between `install_require` and `load_script` so top-level
//! `usagi.read_json` resolves.

use crate::core::lua::{fallible, wrap};
use crate::core::persistence::save;
use crate::core::vfs::VirtualFs;
use mlua::prelude::*;
use std::rc::Rc;

pub fn register_data_api(lua: &Lua, vfs: Rc<dyn VirtualFs>) -> LuaResult<()> {
    let usagi: LuaTable = lua.globals().get("usagi")?;
    // `(value, err_message)` + `fallible` so a missing/invalid file raises via
    // Lua `error()`, not a Rust `Err`. `to_string_lossy` keeps a non-UTF-8 path
    // arg from erroring at the FFI boundary.
    let vfs_for_json = vfs.clone();
    let read_json = lua.create_function(
        move |lua, path: LuaString| -> LuaResult<(LuaValue, Option<String>)> {
            let path = path.to_string_lossy();
            let key = format!("data/{path}");
            let Some(bytes) = vfs_for_json.read_file(&key) else {
                return Ok((
                    LuaValue::Nil,
                    Some(format!(
                        "usagi.read_json: data/{path} not found (use forward slashes; no \\, no .., no leading /)"
                    )),
                ));
            };
            let Ok(s) = std::str::from_utf8(&bytes) else {
                return Ok((
                    LuaValue::Nil,
                    Some(format!("usagi.read_json: data/{path} is not UTF-8")),
                ));
            };
            match save::json_to_lua(lua, s) {
                Ok(v) => Ok((v, None)),
                Err(e) => Ok((LuaValue::Nil, Some(format!("usagi.read_json: data/{path}: {e}")))),
            }
        },
    )?;
    let read_json = fallible(lua, read_json)?;
    usagi.set(
        "read_json",
        wrap(lua, read_json, "usagi.read_json", &["string"])?,
    )?;

    let vfs_for_text = vfs.clone();
    let read_text = lua.create_function(
        move |lua, path: LuaString| -> LuaResult<(LuaValue, Option<String>)> {
            let path = path.to_string_lossy();
            let key = format!("data/{path}");
            let Some(bytes) = vfs_for_text.read_file(&key) else {
                return Ok((
                    LuaValue::Nil,
                    Some(format!(
                        "usagi.read_text: data/{path} not found (use forward slashes; no \\, no .., no leading /)"
                    )),
                ));
            };
            match std::str::from_utf8(&bytes) {
                Ok(s) => Ok((LuaValue::String(lua.create_string(s)?), None)),
                Err(e) => Ok((
                    LuaValue::Nil,
                    Some(format!("usagi.read_text: data/{path} is not UTF-8: {e}")),
                )),
            }
        },
    )?;
    let read_text = fallible(lua, read_text)?;
    usagi.set(
        "read_text",
        wrap(lua, read_text, "usagi.read_text", &["string"])?,
    )?;

    let to_json = lua.create_function(|lua, value: LuaValue| save::lua_to_json(lua, value))?;
    usagi.set("to_json", wrap(lua, to_json, "usagi.to_json", &["table"])?)?;

    // The writers (docs/0108 E2.2): same `(value, err)` + `fallible` shape
    // as the readers — a refused write raises a Lua error naming the path,
    // success returns `true`. Paths ride the `data/` prefix exactly like
    // the readers, so `usagi.write_json("levels/01.json", t)` and the
    // matching `usagi.read_json("levels/01.json")` agree on one location.
    let vfs_for_json_write = vfs.clone();
    let write_json = lua.create_function(
        move |lua, (path, value): (LuaString, LuaValue)| -> LuaResult<(bool, Option<String>)> {
            let path = path.to_string_lossy();
            let json = match save::lua_to_json(lua, value) {
                Ok(s) => s,
                Err(e) => return Ok((false, Some(format!("usagi.write_json: {e}")))),
            };
            match vfs_for_json_write.write_file(&format!("data/{path}"), json.as_bytes()) {
                Ok(()) => Ok((true, None)),
                Err(e) => Ok((false, Some(format!("usagi.write_json: data/{path}: {e}")))),
            }
        },
    )?;
    let write_json = fallible(lua, write_json)?;
    usagi.set(
        "write_json",
        wrap(lua, write_json, "usagi.write_json", &["string", "table"])?,
    )?;

    let vfs_for_text_write = vfs;
    let write_text = lua.create_function(
        move |_lua, (path, text): (LuaString, LuaString)| -> LuaResult<(bool, Option<String>)> {
            let path = path.to_string_lossy();
            let text = text.to_string_lossy();
            match vfs_for_text_write.write_file(&format!("data/{path}"), text.as_bytes()) {
                Ok(()) => Ok((true, None)),
                Err(e) => Ok((false, Some(format!("usagi.write_text: data/{path}: {e}")))),
            }
        },
    )?;
    let write_text = fallible(lua, write_text)?;
    usagi.set(
        "write_text",
        wrap(lua, write_text, "usagi.write_text", &["string", "string"])?,
    )?;
    Ok(())
}

#[cfg(test)]
mod tests;
