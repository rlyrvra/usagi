//! core/assets/script.rs (v1.0)
//!
//! Script execution and the `require` contract.
//!
//! Invariants:
//! - `install_require` replaces `package.searchers` with [preload, vfs] only.
//!   Path-based searchers are dropped so dev and fused builds fail identically.
//!   Both `searchers` and `loaders` are set for LuaJIT compatibility.
//! - The loader is pre-compiled in the searcher. A compile failure returns a
//!   Lua thunk that calls `error()`, never a Rust `Err` — the `lua_error`
//!   longjmp must not cross Rust frames (Windows MSVC aborts).

use crate::core::preprocess::preprocess;
use crate::core::vfs::VirtualFs;
use mlua::prelude::*;
use std::rc::Rc;

pub fn load_script(lua: &Lua, vfs: &dyn VirtualFs) -> LuaResult<()> {
    let bytes = vfs
        .read_script()
        .ok_or_else(|| LuaError::RuntimeError("script not found".to_string()))?;
    let prepared = preprocess(&bytes);
    lua.load(&prepared).set_name(vfs.script_name()).exec()
}

pub fn install_require(lua: &Lua, vfs: Rc<dyn VirtualFs>) -> LuaResult<()> {
    let package: LuaTable = lua.globals().get("package")?;
    // Lua 5.2+ uses `searchers`; LuaJIT (5.1) uses `loaders`. Probe both with
    // `Option<_>` so a nil key returns Ok(None) instead of erroring.
    let stock_searchers: LuaTable =
        if let Some(t) = package.raw_get::<Option<LuaTable>>("searchers")? {
            t
        } else if let Some(t) = package.raw_get::<Option<LuaTable>>("loaders")? {
            t
        } else {
            return Err(LuaError::RuntimeError(
                "install_require: package has neither 'searchers' nor 'loaders'".into(),
            ));
        };
    // searchers[1] is preload on every backend, 5.1 through 5.5.
    let preload_searcher: LuaValue = stock_searchers.get(1)?;
    let vfs_for_searcher = vfs.clone();
    let searcher =
        lua.create_function(move |lua, name: LuaString| -> LuaResult<LuaMultiValue> {
            let name = name.to_string_lossy();
            match vfs_for_searcher.read_module(&name) {
                Some((bytes, chunk_name)) => {
                    let prepared = preprocess(&bytes);
                    let loader: LuaFunction = match lua
                        .load(prepared.as_slice())
                        .set_name(chunk_name.as_str())
                        .into_function()
                    {
                        Ok(f) => f,
                        Err(e) => {
                            let msg = format!("error loading module '{name}':\n  {e}");
                            let msg_str = lua.create_string(&msg)?;
                            lua.load("local msg = ...; return function() error(msg, 0) end")
                                .set_name("=usagi require error thunk")
                                .call::<LuaFunction>(msg_str)?
                        }
                    };
                    Ok(LuaMultiValue::from_vec(vec![
                        LuaValue::Function(loader),
                        LuaValue::String(lua.create_string(&chunk_name)?),
                    ]))
                }
                None => {
                    let msg = format!("\n\tno module '{name}' in usagi vfs");
                    Ok(LuaMultiValue::from_vec(vec![LuaValue::String(
                        lua.create_string(&msg)?,
                    )]))
                }
            }
        })?;
    let new_searchers = lua.create_table()?;
    new_searchers.raw_push(preload_searcher)?;
    new_searchers.raw_push(searcher)?;
    package.set("searchers", new_searchers.clone())?;
    package.set("loaders", new_searchers)?;
    Ok(())
}

/// Drops every `package.loaded` entry that resolves through the VFS, leaving
/// built-in libraries alone. Uses `module_mtime` (a stat) rather than
/// `read_module` (a full read) for the membership test, since this fires on
/// potentially every saved keystroke.
pub fn clear_user_modules(lua: &Lua, vfs: &dyn VirtualFs) -> LuaResult<()> {
    let package: LuaTable = lua.globals().get("package")?;
    let loaded: LuaTable = package.get("loaded")?;
    let mut to_remove: Vec<String> = Vec::new();
    for pair in loaded.pairs::<String, LuaValue>() {
        let (key, _) = pair?;
        if vfs.module_mtime(&key).is_some() {
            to_remove.push(key);
        }
    }
    for key in to_remove {
        loaded.set(key, LuaValue::Nil)?;
    }
    Ok(())
}
