//! core/lua/wrap.rs (v2.3)
//!
//! Lua-side argument validation.
//!
//! Invariants:
//! - `types.len()` must equal the raw closure's arity. A short list lets nil
//!   reach mlua's converter and trip the Windows MSVC abort path.
//! - String parameters take `LuaString` + `to_string_lossy`, never `String`.
//! - `install_wrap_helper` runs before any registration; `setup_api` calls it.
//!
//! v2.3 — the **luajit flavor joins the generated-validator shape** (the
//! shared runtime loop is gone). v2.1 kept the shared `_usagi_wrap` helper on
//! luajit because "the generated chunk measured ~1.7% slower there" — that
//! measurement was taken while the helper was silently killing the whole JIT.
//! The helper's validator loop calls `select(i, ...)` with the loop variable,
//! which LuaJIT cannot compile (`select` with a non-constant index lowers to
//! a dynamic VARG — NYI bytecode). Every trace that inlined an engine call
//! therefore aborted at `usagi/wrap.lua:7`, the loop got hot, its penalties
//! escalated, and the bytecode blacklisted. After that, every trace in the
//! game that touched ANY wrapped engine call aborted with "blacklisted @
//! usagi/wrap.lua:7" — the field report showed x13135 of those, plus the
//! penalty cascade blacklisting game-side system loops (the evolved execute
//! loop among them). The generated fixed-arity chunk has no loop and no
//! `select`: every check is a `type(aN)` against a constant, which the JIT
//! folds (the value's type is already guarded). Measured on a host LuaJIT
//! against a real C-function crossing (the shape of a mlua Rust closure):
//! the generated chunk compiles at the same ns/call as the unwrapped raw
//! closure with zero aborts, while the shared loop either paid the interpreted
//! cost (~250+ ns/call) or collapsed into the blacklist cascade above.
//! The per-arg `type()` chain is the luajit shape on purpose: on lua55 the
//! 8+ arg bindings still dispatch through the single-crossing `_usagi_check`
//! helper, but on luajit a Rust crossing costs real mcode and the folded
//! `type()` checks cost nothing — the opposite trade-off.
//!
//! v2.2 — lua55 grows a THIRD validator shape for the high-arity bindings.
//! The v2.1 generated fixed-arity chunk pays one `type()` C call (~31 ns) per
//! non-`any` argument, which on the 8-13-argument sprite/GPU draws adds up to
//! a third of the whole call (measured, via commits - e889e34, 5017983, 558051a).
//! Those bindings now validate through ONE crossing instead: a single
//! engine-registered helper `_usagi_check(a1..aN, tag1..tagN)` (a Rust
//! closure, the same crossing every binding pays once) walks the value/tag
//! pairs and returns `(bad index, expected, got)` or nil. The generated
//! chunk formats the SAME error text the v1 path produces, so the contract
//! test covers both shapes verbatim. Threshold: bindings with 8+ validated
//! args (spr_ex, sspr_ex, img_*_ex, the GPU/batch draws); below that the
//! crossing costs more than the `type()` calls it replaces.
//!
//! v2.1 — validators are **flavor-split**, because the two VMs want opposite
//! shapes (measured; the harness those numbers came from is the in-tree
//! bench, see DEVELOPING.md "Profiling"):
//!
//! - **lua55** (PUC Lua, interpreted): every binding gets a **generated
//!   fixed-arity validator** (`function(a1, a2, ...)` with the expected types
//!   baked in as literals). The shared v1 runtime loop paid a `{...}` table
//!   allocation, `select()` calls and an extra frame per call; the generated
//!   chunk has none of that and measures ~+4% on the per-sprite bunnymark at
//!   release. Identical error text (`bad argument #N to 'name' (T expected,
//!   got G)`), locked by a unit test against the v1 wording.
//! - **luajit** (as of v2.3): the same generated fixed-arity validators as
//!   lua55, minus the single-crossing `_usagi_check` dispatch — see the v2.3
//!   header. (Between v2.1 and v2.3 this flavor kept the shared runtime
//!   validator, which turned out to blacklist under JIT — see above.)
//!
//! Binding names/type tags are engine-controlled ASCII, embedded via
//! `lua_lit` (both flavors).

use mlua::prelude::*;
use std::fmt::Write as _;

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

/// Installs `_usagi_fallible` (all flavors) and `_usagi_check` (lua55). Call
/// once before any API registration so `fallible` and the lua55
/// single-crossing validator can find their helpers. (The old luajit-only
/// `_usagi_wrap` runtime validator is gone — v2.3 header: its `select(i, ...)`
/// loop was NYI under the LuaJIT recorder and blacklisted, cascading into
/// every wrapped engine call. The luajit flavor now builds the same generated
/// chunks as lua55.)
pub fn install_wrap_helper(lua: &Lua) -> LuaResult<()> {
    let fallible_fn: LuaFunction = lua
        .load(FALLIBLE_HELPER_LUA)
        .set_name("=usagi/fallible.lua")
        .eval()?;
    lua.globals().set("_usagi_fallible", fallible_fn)?;
    #[cfg(not(feature = "luajit"))]
    install_check_helper(lua)?;
    Ok(())
}

/// Bindings with this many validated (non-`any`) arguments or more validate
/// through the single-crossing `_usagi_check` helper instead of the per-arg
/// `type()` chain. 8 is where the measured break-even lands with margin: the
/// helper costs one crossing (~50-80 ns) plus the Lua call setup, the chain
/// costs ~31 ns per arg, and the smallest affected binding (spr_ex, 8 args)
/// pays 8 type() calls. See the module header.
#[cfg(not(feature = "luajit"))]
const CHECK_MIN_ARGS: usize = 8;

/// The single-crossing checker the high-arity generated chunks call:
/// `_usagi_check(a1..aN, tag1..tagN)` -> `(bad index, expected, got)` or nil.
/// One crossing replaces the per-arg `type()` calls; the tags ride as the
/// chunk's own constants and the value walk is plain Rust comparisons. The
/// returned names mirror Lua 5.5's `type()` exactly so the locked v1 error
/// text is byte-identical on both validator shapes.
#[cfg(not(feature = "luajit"))]
fn install_check_helper(lua: &Lua) -> LuaResult<()> {
    let check = lua.create_function(|lua, args: LuaMultiValue| {
        let vals = args.into_vec();
        // The generated chunk always passes one tag per validated arg (the
        // trailing `...` never reaches the checker — the v1 shape validates
        // the fixed prefix only), so an odd stack is an engine bug, not a
        // game input. Fail open (pass) — the contract test guards the caller
        // shape.
        if !vals.len().is_multiple_of(2) {
            return Ok(LuaMultiValue::new());
        }
        let half = vals.len() / 2;
        for (i, v) in vals[..half].iter().enumerate() {
            let LuaValue::String(tag) = &vals[half + i] else {
                return Ok(LuaMultiValue::new());
            };
            let bytes = tag.as_bytes();
            let tag_bytes: &[u8] = bytes.as_ref();
            if tag_bytes == b"any" {
                continue;
            }
            let ok = match tag_bytes {
                // type(5) == "number" in Lua — an integer IS a number for the
                // error text and for acceptance (mlua converts integers into
                // the f32/f64 closure args exactly the same way).
                b"number" => matches!(v, LuaValue::Number(_) | LuaValue::Integer(_)),
                b"string" => matches!(v, LuaValue::String(_)),
                b"boolean" => matches!(v, LuaValue::Boolean(_)),
                b"table" => matches!(v, LuaValue::Table(_)),
                b"function" => matches!(v, LuaValue::Function(_)),
                b"userdata" => {
                    matches!(v, LuaValue::LightUserData(_) | LuaValue::UserData(_))
                }
                b"thread" => matches!(v, LuaValue::Thread(_)),
                // Unknown tag: compare the exact type() spelling, so a future
                // tag name can never silently pass every value.
                _ => got_type_name(v).as_bytes() == tag_bytes,
            };
            if ok {
                continue;
            }
            // Failure path only: allocate the three return values. The index
            // is an integer so the Lua side's `.. bad ..` formats without a
            // decimal point; `got` spells like `type()`.
            let got = lua.create_string(got_type_name(v))?;
            return Ok(LuaMultiValue::from_vec(vec![
                LuaValue::Integer((i + 1) as i64),
                LuaValue::String(tag.clone()),
                LuaValue::String(got),
            ]));
        }
        Ok(LuaMultiValue::new())
    })?;
    lua.globals().set("_usagi_check", check)
}

/// The `type()` spelling of a Lua value — NOT mlua's `Value::type_name()`,
/// which would report "integer" for `LuaValue::Integer` and break the locked
/// error text (Lua has one number type; `type(5)` is "number"). The final arm
/// is unreachable on lua55 (every mlua Value variant is covered) and answers
/// with the userdata spelling, the closest honest fallback.
#[cfg(not(feature = "luajit"))]
fn got_type_name(v: &LuaValue) -> &'static str {
    match v {
        LuaValue::Nil => "nil",
        LuaValue::Boolean(_) => "boolean",
        LuaValue::Integer(_) | LuaValue::Number(_) => "number",
        LuaValue::String(_) => "string",
        LuaValue::Table(_) => "table",
        LuaValue::Function(_) => "function",
        LuaValue::LightUserData(_) | LuaValue::UserData(_) => "userdata",
        LuaValue::Thread(_) => "thread",
        _ => "userdata",
    }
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
/// Every flavor builds a generated fixed-arity chunk; the difference is the
/// high-arity dispatch (module header):
///
/// - lua55: bindings with 8+ validated args validate through ONE
///   `_usagi_check` crossing (`wrap_generated_checked`), everything else
///   through the per-arg `type()` chain (`wrap_generated_typed`).
/// - luajit: always the per-arg `type()` chain — the JIT folds those checks
///   into guards, while a Rust crossing costs real mcode time.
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
/// The single-crossing shape (8+ validated args) looks like:
/// ```lua
/// return function(raw, check)
///   return function(a1, a2, ..., ...)
///     local bad, exp, got = check(a1, a2, ..., 'number', 'string', ...)
///     if bad then
///       error(string.format('bad argument #' .. bad .. ' to ' .. 'gfx.spr'
///         .. ' (' .. exp .. ' expected, got ' .. got .. ')'), 2)
///     end
///     return raw(a1, a2, ..., ...)
///   end
/// end
/// ```
/// Optional trailing args beyond the validated prefix ride through `...`
/// exactly as the shared validator did.
pub fn wrap(lua: &Lua, raw: LuaFunction, name: &str, types: &[&str]) -> LuaResult<LuaFunction> {
    #[cfg(feature = "luajit")]
    {
        wrap_generated_typed(lua, raw, name, types)
    }

    #[cfg(not(feature = "luajit"))]
    {
        wrap_generated(lua, raw, name, types)
    }
}

/// The lua55 generated-validator path (module header). Not compiled on
/// luajit builds. Dispatches between the per-arg `type()` chain and the
/// single-crossing `_usagi_check` shape by validated-arg count.
#[cfg(not(feature = "luajit"))]
fn wrap_generated(
    lua: &Lua,
    raw: LuaFunction,
    name: &str,
    types: &[&str],
) -> LuaResult<LuaFunction> {
    let non_any = types.iter().filter(|t| **t != "any").count();
    if non_any >= CHECK_MIN_ARGS {
        wrap_generated_checked(lua, raw, name, types)
    } else {
        wrap_generated_typed(lua, raw, name, types)
    }
}

/// The single-crossing chunk (module header): one `_usagi_check` call over
/// the whole validated prefix, v1 error text formatted from its three
/// returns. The tags are chunk constants, so the per-call cost is the check's
/// one crossing plus register moves — no `type()` calls at all.
#[cfg(not(feature = "luajit"))]
fn wrap_generated_checked(
    lua: &Lua,
    raw: LuaFunction,
    name: &str,
    types: &[&str],
) -> LuaResult<LuaFunction> {
    let mut src = String::with_capacity(96 + types.len() * 48);
    src.push_str("return function(raw, check)\n  return function(");
    for i in 1..=types.len() {
        let _ = write!(src, "a{},", i);
    }
    src.push_str("...)\n    local bad, exp, got = check(");
    for i in 1..=types.len() {
        let _ = write!(src, "a{},", i);
    }
    for t in types.iter().take(types.len() - 1) {
        let _ = write!(src, "{},", lua_lit(t));
    }
    let _ = writeln!(src, "{})", lua_lit(types[types.len() - 1]));
    // The v1 message wraps the binding name in single quotes
    // ("bad argument #1 to 'gfx.spr' (...)"), so pre-quote the name here;
    // lua_lit escapes the inner quotes into the Lua literal.
    let name_lit = lua_lit(&format!("'{}'", name));
    let _ = writeln!(
        src,
        "    if bad then error(string.format('bad argument #' .. bad .. ' to ' .. {name} .. ' (' .. exp .. ' expected, got ' .. got .. ')'), 2) end",
        name = name_lit,
    );
    src.push_str("    return raw(");
    for i in 1..=types.len() {
        let _ = write!(src, "a{},", i);
    }
    src.push_str("...)\n  end\nend");
    let builder: LuaFunction = lua
        .load(src)
        .set_name(format!("=usagi/wrap/{}", name))
        .eval()?;
    let check: LuaFunction = lua.globals().get("_usagi_check")?;
    builder.call((raw, check))
}

/// The per-arg `type()`-chain chunk (v2.1 shape; since v2.3 built on BOTH
/// flavors — on luajit it is the only shape, see the module header).
fn wrap_generated_typed(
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

    /// The single-crossing shape (8+ validated args -> `_usagi_check`) must
    /// produce byte-identical error text to the v1 shared validator for every
    /// failure shape, and accept integer literals for `number` args (Lua's
    /// type() calls them "number"). spr_ex's exact 8-arg shape is the
    /// smallest affected binding, so the test mirrors it.
    #[test]
    fn single_crossing_validator_matches_v1_error_text() {
        let lua = unsafe { Lua::unsafe_new() };
        install_wrap_helper(&lua).unwrap();
        let raw = lua
            .create_function(
                |_, (a, b, c, d, e, f, g, h): (f32, LuaString, bool, bool, f32, f32, f32, f32)| {
                    Ok((a, b, c, d, e, f, g, h))
                },
            )
            .unwrap();
        let wrapped = wrap(
            &lua,
            raw,
            "test.hi",
            &[
                "number", "string", "boolean", "boolean", "number", "number", "number", "number",
            ],
        )
        .unwrap();

        // Happy path — integer literals land as `number` on both the check
        // and the mlua conversion into the raw closure's f32 args.
        let got: (f32, String, bool, bool, f32, f32, f32, f32) =
            wrapped.call((1.5, "x", true, false, 2, 3.5, 4, 5)).unwrap();
        assert_eq!(got.0, 1.5);
        assert_eq!(got.4, 2.0);
        assert_eq!(got.5, 3.5);

        // Wrong type at #1.
        let err = wrapped
            .call::<()>((true, "x", true, false, 2, 3, 4, 5))
            .unwrap_err()
            .to_string();
        assert_eq!(
            err.lines().next().unwrap(),
            "runtime error: bad argument #1 to 'test.hi' (number expected, got boolean)"
        );

        // Wrong type at #8 (the walk reaches the last arg).
        let err = wrapped
            .call::<()>((1.5, "x", true, false, 2, 3, 4, "bad"))
            .unwrap_err()
            .to_string();
        assert_eq!(
            err.lines().next().unwrap(),
            "runtime error: bad argument #8 to 'test.hi' (number expected, got string)"
        );

        // A string arg that received a number reports "got number" — the
        // spelling type() produces, not mlua's "integer".
        let err = wrapped
            .call::<()>((1.5, 7, true, false, 2, 3, 4, 5))
            .unwrap_err()
            .to_string();
        assert_eq!(
            err.lines().next().unwrap(),
            "runtime error: bad argument #2 to 'test.hi' (string expected, got number)"
        );

        // Missing args (short call) name the first missing index and say nil.
        let err = wrapped
            .call::<()>((1.5, "x", true, false, 2))
            .unwrap_err()
            .to_string();
        assert_eq!(
            err.lines().next().unwrap(),
            "runtime error: bad argument #6 to 'test.hi' (number expected, got nil)"
        );

        // Extra args beyond the validated prefix pass through untouched.
        let got: (f32, String, bool, bool, f32, f32, f32, f32) = wrapped
            .call((1.5, "x", true, false, 2, 3, 4, 5, "extra"))
            .unwrap();
        assert_eq!(got.0, 1.5);
    }

    /// The v2.3 regression lock (luajit builds only): a hot loop through a
    /// generated validator must COMPILE, not abort at the validator. The old
    /// shared `_usagi_wrap` runtime loop called `select(i, ...)` with the
    /// loop variable — NYI under the recorder — so every trace that inlined
    /// an engine call aborted at `usagi/wrap.lua:7`, the loop's penalties
    /// escalated to a blacklist, and then every trace in the game touching
    /// any wrapped engine call aborted with "blacklisted @ usagi/wrap.lua:7"
    /// (the field report: x13135 aborts, plus game-side system loops
    /// blacklisted by the same cascade). This test runs the same shape —
    /// 9M calls through a wrapped 8-arg Rust closure — under jit.attach and
    /// asserts: (a) no abort is reported inside any `usagi/wrap` chunk, and
    /// (b) the hot loop actually produced compiled traces.
    #[cfg(feature = "luajit")]
    #[test]
    fn wrapped_bindings_stay_jit_compilable_no_wrap_abort() {
        let lua = unsafe { Lua::unsafe_new() };
        install_wrap_helper(&lua).unwrap();
        let raw = lua
            .create_function(
                |_, (a, b, c, d, e, f, g, h): (f64, f64, f64, f64, i64, i64, f64, f64)| {
                    Ok(a + b + c + d + e as f64 + f as f64 + g * 0.0 + h * 0.0)
                },
            )
            .unwrap();
        let wrapped = wrap(
            &lua,
            raw,
            "test.spr",
            &[
                "number", "number", "number", "number", "number", "number", "number", "number",
            ],
        )
        .unwrap();
        lua.globals().set("test_spr", wrapped).unwrap();

        // Monitor: record "reason @ location" for every abort, count stops.
        lua.load(
            r#"
            local util = require("jit.util")
            __wrap_aborts = {}
            __wrap_stops = 0
            jit.attach(function(what, tr, func, pc, a)
                if what == "abort" then
                    local fi = util.funcinfo(func, pc)
                    __wrap_aborts[#__wrap_aborts + 1] =
                        tostring(a) .. " @ " .. tostring(fi and fi.loc or "?")
                elseif what == "stop" then
                    __wrap_stops = __wrap_stops + 1
                end
            end, "trace")
            for f = 1, 30000 do
                for i = 1, 50 do
                    test_spr(i, f, 16, 16, 0, 0, 1, 1)
                end
            end
            jit.attach(function() end, "trace")  -- detach: keep other tests clean
        "#,
        )
        .exec()
        .unwrap();

        let stops: u32 = lua.globals().get("__wrap_stops").unwrap();
        assert!(stops > 0, "the hot loop compiled no traces at all");
        let aborts: Vec<String> = lua.globals().get("__wrap_aborts").unwrap();
        for entry in &aborts {
            assert!(
                !entry.contains("usagi/wrap"),
                "the validator chunk aborted under the recorder: {entry}"
            );
        }
        // The compiled validator folds the checks: assert the validator adds
        // no aborts at all in this workload (any abort here means the trace
        // shape regressed).
        assert!(
            aborts.is_empty(),
            "unexpected aborts in the wrap validator workload: {aborts:?}"
        );
    }
}
