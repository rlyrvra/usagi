//! core/lua/wrap.rs (v1.0)
//!
//! Lua-side argument validation.
//!
//! Invariants:
//! - `types.len()` must equal the raw closure's arity. A short list lets nil
//!   reach mlua's converter and trip the Windows MSVC abort path.
//! - String parameters take `LuaString` + `to_string_lossy`, never `String`.
//! - `install_wrap_helper` runs before any registration; `setup_api` calls it.

use mlua::prelude::*;

/// Lua-side argument validator, exposed as the global `_usagi_wrap`.
const WRAP_HELPER_LUA: &str = r##"
return function(raw, name, ...)
  local n = select("#", ...)
  local types = {...}
  return function(...)
    local got_n = select("#", ...)
    for i = 1, n do
      local expected = types[i]
      -- Short-arg check before `type()` so the error names the missing
      -- index instead of complaining about `type()`'s own contract.
      if i > got_n then
        error(string.format(
          "bad argument #%d to '%s' (%s expected, got nil)",
          i, name, expected
        ), 2)
      end
      if expected ~= "any" then
        local got = type(select(i, ...))
        if got ~= expected then
          error(string.format(
            "bad argument #%d to '%s' (%s expected, got %s)",
            i, name, expected, got
          ), 2)
        end
      end
    end
    return raw(...)
  end
end
"##;

/// Raises a non-nil `err_message` via Lua `error()`, else returns the value.
const FALLIBLE_HELPER_LUA: &str = r##"
return function(raw)
  return function(...)
    local v, err = raw(...)
    if err ~= nil then error(err, 0) end
    return v
  end
end
"##;

/// Installs `_usagi_wrap` / `_usagi_fallible`. Call once before any API
/// registration so `wrap` and `fallible` can find them.
pub fn install_wrap_helper(lua: &Lua) -> LuaResult<()> {
    let wrap_fn: LuaFunction = lua
        .load(WRAP_HELPER_LUA)
        .set_name("=usagi/wrap.lua")
        .eval()?;
    lua.globals().set("_usagi_wrap", wrap_fn)?;
    let fallible_fn: LuaFunction = lua
        .load(FALLIBLE_HELPER_LUA)
        .set_name("=usagi/fallible.lua")
        .eval()?;
    lua.globals().set("_usagi_fallible", fallible_fn)?;
    Ok(())
}

/// Wraps a `(value, err_message)` callback so failures raise a Lua error
/// instead of a Rust `Err`. See `FALLIBLE_HELPER_LUA`.
pub(crate) fn fallible(lua: &Lua, raw: LuaFunction) -> LuaResult<LuaFunction> {
    let helper: LuaFunction = lua.globals().get("_usagi_fallible")?;
    helper.call(raw)
}

/// Wraps `raw` with Lua-side argument validation. `types` lists the expected
/// `type()` of each positional arg; `"any"` skips the check. `types.len()`
/// must equal `raw`'s tuple arity — see the module header.
pub fn wrap(lua: &Lua, raw: LuaFunction, name: &str, types: &[&str]) -> LuaResult<LuaFunction> {
    let wrap_fn: LuaFunction = lua.globals().get("_usagi_wrap")?;
    let mut args: Vec<LuaValue> = Vec::with_capacity(types.len() + 2);
    args.push(LuaValue::Function(raw));
    args.push(LuaValue::String(lua.create_string(name)?));
    for t in types {
        args.push(LuaValue::String(lua.create_string(*t)?));
    }
    wrap_fn.call(LuaMultiValue::from_vec(args))
}
