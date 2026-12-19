//! core/assets/script.rs (v2.1)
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
//! - Every Rust closure in the searcher returns `Ok`; the only Lua-visible
//!   errors are raised inside Lua frames (the error thunk, the reload
//!   wrapper) so the same Windows constraint holds for the reload path.
//!
//! Live reload identity (v2.1): a live reload clears `package.loaded` and
//! re-runs the entry chunk, so every module would come back as a NEW table —
//! objects created before the save kept pointing at the old one and silently
//! ignored edited methods. Now `clear_user_modules` stashes each dropped
//! module's table in a registry table, and the searcher wraps the loader of
//! any stashed module: when the chunk returns a table again, the new fields
//! are merged into the OLD table (shallow: nested tables are replaced, not
//! merged), keys missing from the new table are removed, the old table
//! adopts the new table's metatable, and require caches the old table. The
//! re-run graph, the surviving game state, and any objects all share one
//! module identity per name. Non-table modules (a function or a string
//! return) and modules that change shape reload exactly as they always did:
//! the fresh value replaces the old one. Stash entries a reload never
//! re-required stay put, so a lazy `require` much later still merges into
//! the old identity instead of breaking objects that held it.
//!
//! Rewiring (v2.1): merging alone splits a module in two. The re-run chunk
//! built a fresh table and its closures (the edited methods, plus every
//! chunk-local helper) still close over that orphan — `M.refresh()`-style
//! code wrote runtime fields to a table nobody reads while pre-reload
//! references kept reading the old identity, so fields populated after boot
//! came back nil forever (seen live as `[resolve] ... nil` spam in a
//! reload-heavy ECS game). Before the merge, the wrapper rewires every
//! closure reachable from the fresh return value — directly, through its
//! metatable, or through the upvalue graph, which is where chunk-local
//! helpers hide — that closes over the fresh table itself, so the whole
//! re-run generation writes the one merged identity the old references
//! already hold. Shared upvalue boxes make the first rebind stick for every
//! closure sharing the box. This needs the `debug` library, which the
//! engine VM opens; a failure here must not break require, so the walk is
//! plain reads/writes over `debug.getupvalue`/`setupvalue` and the merge
//! keeps its previous bypass-metamethod shape.

use crate::core::preprocess::preprocess;
use crate::core::vfs::VirtualFs;
use mlua::prelude::*;
use std::rc::Rc;

/// Registry key holding the stash of previous module tables
/// (`module name -> old table`) that `clear_user_modules` fills and the
/// searcher consumes. Lives for the VM's lifetime; a reset rebuilds the VM,
/// so stale entries cannot cross a hard reset.
const OLD_MODULES_REG: &str = "usagi.old_modules";

/// Registry key holding the Lua reload wrapper builder compiled once by
/// `install_require`.
const RELOAD_WRAPPER_REG: &str = "usagi.reload_wrapper";

/// Builder for the per-module reload wrapper: `call(loader, old, stash, name)`
/// returns a function require can use as the loader. On call it runs the real
/// loader, drops the stash entry, rewires the fresh chunk's module-table
/// closures onto the old identity (see the module header), and — when the
/// module returned a table — merges the new table into the old one and
/// returns the old identity.
///
/// Runs on the engine VM (`new_lua` opens the full stdlib, so `debug` is
/// available) and raises only inside Lua frames, keeping the searcher's Rust
/// closures infallible.
///
/// The merge must bypass metamethods: module tables can carry `__index`
/// defaults, `__pairs` shims (5.2+), or read-only `__newindex` guards, and a
/// plain `old[k] = v` merge would raise, redirect, or iterate phantom fields.
/// Both metatables are stripped for the merge so `pairs` walks the physical
/// hash parts, then `old` adopts `new`'s metatable and `new` gets its own
/// back. Module-table upvalues were rewired to `old` before the merge, so
/// nothing in the re-run generation still references `new` afterwards.
/// Mutating a table you are iterating is only legal for the
/// current key, and removing is exactly what the second loop does.
const RELOAD_WRAPPER_LUA: &str = r##"
return function(loader, old, stash, name)
  local function rewire_identity(res, old)
    local seen_t = { [res] = true }
    local seen_f = {}
    local function rewire_fn(f)
      if seen_f[f] then return end
      seen_f[f] = true
      local i = 1
      while true do
        local n, v = debug.getupvalue(f, i)
        if not n then break end
        if v == res then
          debug.setupvalue(f, i, old)
        elseif type(v) == "function" then
          rewire_fn(v)
        end
        i = i + 1
      end
    end
    local function walk_table(t)
      local k, v = nil, nil
      while true do
        k, v = next(t, k)
        if not k then break end
        if type(v) == "function" then
          rewire_fn(v)
        elseif type(v) == "table" and not seen_t[v] then
          seen_t[v] = true
          walk_table(v)
        end
      end
    end
    walk_table(res)
    local mt = debug.getmetatable(res)
    if type(mt) == "table" and not seen_t[mt] then
      seen_t[mt] = true
      walk_table(mt)
    end
  end
  local function merge_module(old_t, new_t)
    local mt = debug.getmetatable(new_t)
    debug.setmetatable(old_t, nil)
    debug.setmetatable(new_t, nil)
    for k, v in pairs(new_t) do rawset(old_t, k, v) end
    for k in pairs(old_t) do
      if rawget(new_t, k) == nil then rawset(old_t, k, nil) end
    end
    debug.setmetatable(new_t, mt)
    debug.setmetatable(old_t, mt)
  end
  return function(...)
    local res = loader(...)
    stash[name] = nil
    if type(res) == "table" then
      rewire_identity(res, old)
      merge_module(old, res)
      return old
    end
    return res
  end
end
"##;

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
                    // Live reload identity: if clear_user_modules stashed a
                    // previous table for this module, hand require a wrapper
                    // that merges the fresh chunk into the old table and
                    // returns the old identity. The stash lives in the
                    // registry, so built-in libraries (never stashed) and
                    // package.preload entries (never cleared) cannot reach
                    // this path. Every failure here degrades to the plain
                    // loader — the searcher must stay infallible.
                    if let Some(wrapped) = reload_wrapper(lua, &name, loader.clone()) {
                        return Ok(LuaMultiValue::from_vec(vec![
                            LuaValue::Function(wrapped),
                            LuaValue::String(lua.create_string(&chunk_name)?),
                        ]));
                    }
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
    let wrapper: LuaFunction = lua
        .load(RELOAD_WRAPPER_LUA)
        .set_name("=usagi/reload_wrapper.lua")
        .eval()?;
    lua.set_named_registry_value(RELOAD_WRAPPER_REG, wrapper)?;
    Ok(())
}

/// Drops every `package.loaded` entry that resolves through the VFS, leaving
/// built-in libraries alone. Uses `module_mtime` (a stat) rather than
/// `read_module` (a full read) for the membership test, since this fires on
/// potentially every saved keystroke.
///
/// Tables are stashed in the `OLD_MODULES_REG` registry table first so the
/// searcher can merge the re-run module into the old identity (see the
/// module header). Modules injected through `package.preload` are neither
/// dropped nor stashed: they are not file-backed even when a same-named
/// file exists in the VFS, and dropping them would re-run the preload
/// function on every save.
pub fn clear_user_modules(lua: &Lua, vfs: &dyn VirtualFs) -> LuaResult<()> {
    let package: LuaTable = lua.globals().get("package")?;
    let loaded: LuaTable = package.get("loaded")?;
    let preload: Option<LuaTable> = package.get("preload").ok();
    let stash: LuaTable = match lua.named_registry_value::<Option<LuaTable>>(OLD_MODULES_REG)? {
        Some(t) => t,
        None => {
            let t = lua.create_table()?;
            lua.set_named_registry_value(OLD_MODULES_REG, t.clone())?;
            t
        }
    };
    let mut to_remove: Vec<String> = Vec::new();
    for pair in loaded.pairs::<String, LuaValue>() {
        let (key, value) = pair?;
        if vfs.module_mtime(&key).is_none() {
            continue;
        }
        if preload
            .as_ref()
            .is_some_and(|p| p.contains_key(key.as_str()).unwrap_or(false))
        {
            continue;
        }
        if let LuaValue::Table(t) = value {
            stash.raw_set(key.as_str(), t)?;
        }
        to_remove.push(key);
    }
    for key in to_remove {
        loaded.set(key, LuaValue::Nil)?;
    }
    Ok(())
}

/// Builds the reload wrapper for `name` when the stash holds a previous
/// table for it: `Some(merged_loader)` for require to cache, `None` to keep
/// the plain loader (no stash entry, or a stash/registry hiccup — both
/// degrade to today's replace-on-reload behavior rather than an error).
fn reload_wrapper(lua: &Lua, name: &str, loader: LuaFunction) -> Option<LuaFunction> {
    let stash = lua
        .named_registry_value::<Option<LuaTable>>(OLD_MODULES_REG)
        .ok()
        .flatten()?;
    let old = stash.raw_get::<Option<LuaTable>>(name).ok().flatten()?;
    // The builder chunk never fails at call time (it only closes over its
    // arguments); a registry miss means install_require never ran on this VM,
    // which cannot happen for a VM that reached the searcher.
    let builder = lua
        .named_registry_value::<Option<LuaFunction>>(RELOAD_WRAPPER_REG)
        .ok()
        .flatten()?;
    builder.call::<LuaFunction>((loader, old, stash, name)).ok()
}

/// Compiles, but does not run, every changed `.lua` path. Used by the dev
/// reload seam before it clears `package.loaded`: if any changed file has a
/// syntax error, the reload is skipped entirely and the running game keeps
/// its previous callbacks, globals, and cached modules. Reads go through the
/// same VFS and the same preprocessor as a real load, and chunks are named
/// the way `read_module` names them, so a compile error points at the same
/// file and line a require-time error would.
pub fn compile_scripts(lua: &Lua, vfs: &dyn VirtualFs, paths: &[String]) -> Result<(), String> {
    for rel in paths {
        // Deleted files can't be compiled; if the re-run still requires them,
        // the runtime error surfaces there exactly as it does today.
        let Some(bytes) = vfs.read_file(rel) else {
            continue;
        };
        // Meta stubs never execute (see `is_meta_chunk`); they must not block.
        if crate::core::vfs::is_meta_chunk(&bytes) {
            continue;
        }
        let prepared = preprocess(&bytes);
        let chunk_name = vfs.chunk_name_for(rel);
        if let Err(e) = lua
            .load(prepared.as_slice())
            .set_name(chunk_name.as_str())
            .into_function()
        {
            return Err(format!("{rel}: {e}"));
        }
    }
    Ok(())
}
