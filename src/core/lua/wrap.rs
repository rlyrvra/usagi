//! core/lua/wrap.rs (v2.0)
//!
//! Lua-side argument validation.
//!
//! Invariants:
//! - `types.len()` must equal the raw closure's arity. A short list lets nil
//!   reach mlua's converter and trip the Windows MSVC abort path.
//! - String parameters take `LuaString` + `to_string_lossy`, never `String`.
//! - `install_wrap_helper` runs before any registration; `setup_api` calls it.
//!
//! v2.1 — validators are **flavor-split**, because the two VMs want opposite
//! shapes (measured, see USAGI_ENGINE_PERFORMANCE.md):
//!
//! - **lua55** (PUC Lua, interpreted): every binding gets a **generated
//!   fixed-arity validator** (`function(a1, a2, ...)` with the expected types
//!   baked in as literals). The shared v1 runtime loop paid a `{...}` table
//!   allocation, `select()` calls and an extra frame per call; the generated
//!   chunk has none of that and measures ~+4% on the per-sprite bunnymark at
//!   release. Identical error text (`bad argument #N to 'name' (T expected,
//!   got G)`), locked by a unit test against the v1 wording.
//! - **luajit**: the **shared v1 runtime validator stays**. Every wrapped
//!   call has to exit the JIT trace at the Rust closure either way, and the
//!   generated fixed-arity chunk measured ~1.7% SLOWER in release on the
//!   crossing-heavy workloads — so the flavor keeps the cheaper-to-trace v1
//!   helper instead.
//!
//! Binding names/type tags are engine-controlled ASCII, embedded via
//! `lua_lit` (lua55 path) or as helper call args (luajit path).

use mlua::prelude::*;
#[cfg(not(feature = "luajit"))]
use std::fmt::Write as _;

/// Lua-side argument validator shared by every binding, exposed as the
/// global `_usagi_wrap`. Installed on all flavors; only the luajit build's
/// `wrap` dispatches through it (see the module header for why lua55 does
/// not).
#[cfg(feature = "luajit")]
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

/// Installs `_usagi_fallible` (and, on luajit, `_usagi_wrap`). Call once
/// before any API registration so `fallible` and the luajit `wrap` dispatch
/// can find their helpers.
pub fn install_wrap_helper(lua: &Lua) -> LuaResult<()> {
    #[cfg(feature = "luajit")]
    {
        let wrap_fn: LuaFunction = lua
            .load(WRAP_HELPER_LUA)
            .set_name("=usagi/wrap.lua")
            .eval()?;
        lua.globals().set("_usagi_wrap", wrap_fn)?;
    }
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

/// Embeds `s` as a double-quoted Lua string literal. Binding names and type
/// tags are engine-controlled ASCII ("gfx.spr", "number") whose only quoting
/// hazard is the v1 message's literal single quotes around the name — those
/// pass through raw inside double quotes, and the two characters that could
/// break the literal (backslash, double quote) are escaped.
#[cfg(not(feature = "luajit"))]
fn lua_lit(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            _ => out.push(c),
        }
    }
    out.push('"');
    out
}

/// Wraps `raw` with a Lua-side argument validator. `types` lists the expected
/// `type()` of each positional arg; `"any"` skips the check.
/// `types.len()` must equal `raw`'s tuple arity — see the module header.
///
/// Dispatch is by flavor (module header): lua55 builds the per-binding
/// generated chunk; luajit builds through the shared `_usagi_wrap` helper.
///
/// The generated chunk (for `name = "gfx.spr"`, 3 `number` args) looks like:
/// ```lua
/// return function(raw)
///   return function(a1, a2, a3, ...)
///     if type(a1) ~= 'number' then
///       error(string.format('bad argument #' .. 1 .. ' to ' .. 'gfx.spr'
///         .. ' (' .. 'number' .. ' expected, got %s)', type(a1)), 2)
///     end
///     ... (one check per non-`any` arg)
///     return raw(a1, a2, a3, ...)
///   end
/// end
/// ```
/// Optional trailing args beyond the validated prefix ride through `...`
/// exactly as the shared validator did.
pub fn wrap(lua: &Lua, raw: LuaFunction, name: &str, types: &[&str]) -> LuaResult<LuaFunction> {
    #[cfg(feature = "luajit")]
    {
        let wrap_fn: LuaFunction = lua.globals().get("_usagi_wrap")?;
        let mut args: Vec<LuaValue> = Vec::with_capacity(types.len() + 2);
        args.push(LuaValue::Function(raw));
        args.push(LuaValue::String(lua.create_string(name)?));
        for t in types {
            args.push(LuaValue::String(lua.create_string(*t)?));
        }
        wrap_fn.call(LuaMultiValue::from_vec(args))
    }

    #[cfg(not(feature = "luajit"))]
    {
        wrap_generated(lua, raw, name, types)
    }
}

/// The lua55 generated-validator path (module header). Not compiled on
/// luajit builds.
#[cfg(not(feature = "luajit"))]
fn wrap_generated(
    lua: &Lua,
    raw: LuaFunction,
    name: &str,
    types: &[&str],
) -> LuaResult<LuaFunction> {
    let mut src = String::with_capacity(96 + types.len() * 128);
    src.push_str("return function(raw)\n  return function(");
    for i in 1..=types.len() {
        let _ = write!(src, "a{},", i);
    }
    src.push_str("...)\n");
    for (idx, t) in types.iter().enumerate() {
        if *t == "any" {
            continue;
        }
        let n = idx + 1;
        // The v1 message wraps the binding name in single quotes
        // ("bad argument #1 to 'gfx.spr' (...)"), so pre-quote the name here;
        // lua_lit escapes the inner quotes into the Lua literal.
        let name_lit = lua_lit(&format!("'{}'", name));
        // Built as literal concatenation so the engine-controlled strings
        // never have to nest inside each other's quotes.
        let _ = writeln!(
            src,
            "    if type(a{n}) ~= {t} then error(string.format('bad argument #' .. {n} .. ' to ' .. {name} .. ' (' .. {t} .. ' expected, got %s)', type(a{n})), 2) end",
            n = n,
            t = lua_lit(t),
            name = name_lit,
        );
    }
    src.push_str("    return raw(");
    for i in 1..=types.len() {
        let _ = write!(src, "a{},", i);
    }
    src.push_str("...)\n  end\nend");
    let builder: LuaFunction = lua
        .load(src)
        .set_name(format!("=usagi/wrap/{}", name))
        .eval()?;
    builder.call(raw)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The generated source must produce byte-identical error text to the v1
    /// shared validator for every failure shape: wrong type, missing arg.
    #[test]
    fn generated_validator_matches_v1_error_text() {
        let lua = unsafe { Lua::unsafe_new() };
        // The luajit flavor's `wrap` dispatch goes through the shared helper,
        // so it must be installed on this bare VM first (setup_api does this
        // in the real engine); harmless to call on the lua55 flavor too.
        install_wrap_helper(&lua).unwrap();
        let raw = lua
            .create_function(|_, (a, b): (f32, LuaString)| Ok((a, b)))
            .unwrap();
        let wrapped = wrap(&lua, raw, "test.fn", &["number", "string"]).unwrap();

        // Happy path.
        let got: (f32, String) = wrapped.call((1.5, "x")).unwrap();
        assert_eq!(got, (1.5, "x".into()));

        // Wrong type at #1. (mlua appends a stack traceback to the message
        // text, so compare the first line — the guards tests do the same.)
        let err = wrapped.call::<()>((true, "x")).unwrap_err().to_string();
        assert_eq!(
            err.lines().next().unwrap(),
            "runtime error: bad argument #1 to 'test.fn' (number expected, got boolean)"
        );

        // Missing arg at #2 (short call) must name the index and say nil.
        let err = wrapped.call::<()>((1.5,)).unwrap_err().to_string();
        assert_eq!(
            err.lines().next().unwrap(),
            "runtime error: bad argument #2 to 'test.fn' (string expected, got nil)"
        );

        // Extra args beyond the validated prefix pass through untouched
        // (mlua's fixed-tuple conversion drops them, same as v1).
        let got: (f32, String) = wrapped.call((1.5, "x", 9.0)).unwrap();
        assert_eq!(got, (1.5, "x".into()));
    }
}
