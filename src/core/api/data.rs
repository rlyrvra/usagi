//! core/api/data.rs (v1.0)
//!
//! `usagi.read_json` / `read_text` / `to_json`. Readers hit the vfs fresh on
//! every call so data-mtime reload works; `safe_rel_path` in vfs rejects
//! escapes. `to_json` shares the shape validator with `usagi.save`.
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

    let vfs_for_text = vfs;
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
    Ok(())
}

#[cfg(test)]
mod tests;
