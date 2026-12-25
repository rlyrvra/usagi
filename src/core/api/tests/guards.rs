//! core/api/tests/guards.rs (v2.0)
//!
//! The FFI-boundary guards: wrong type, short arg, non-UTF-8 strings, and the
//! `"any"` opt-out. 4 tests, moved verbatim from core/api/tests.rs.

use crate::core::api::{install_wrap_helper, wrap};
use mlua::prelude::*;

#[test]
fn wrap_rejects_bad_arg_with_lua_error_not_panic() {
    // Callbacks must reject bad input via Lua-side
    // `error(...)` so the longjmp stays inside Lua/C frames. Returning
    // `Err` from a typed Rust callback would re-raise via `lua_error`
    // through Rust frames, which trips Windows MSVC's GS stack-cookie
    // check and aborts the process.
    //
    // This test exercises the wrap machinery on every platform; on
    // Mac/Linux longjmp-through-Rust happens to work, so this would
    // have passed pre-fix too — it locks the wrap contract in place.
    let lua = Lua::new();
    install_wrap_helper(&lua).unwrap();
    let raw = lua
        .create_function(|_, c: i32| Ok(c * 2))
        .expect("raw callback");
    let wrapped = wrap(&lua, raw, "test.double", &["number"]).expect("wrap");
    lua.globals().set("doublez", wrapped).unwrap();
    // Happy path: a number passes the validator and reaches the raw fn.
    let v: i32 = lua.load("return doublez(7)").eval().unwrap();
    assert_eq!(v, 14);
    // Sad path: nil is caught by the Lua wrapper before mlua's i32
    // conversion even runs. The error must propagate cleanly as Err,
    // not crash the process.
    let err = lua
        .load("doublez(nil)")
        .exec()
        .expect_err("nil arg must be rejected");
    let s = err.to_string();
    assert!(
        s.contains("test.double") && s.contains("number expected"),
        "expected friendly arg error, got: {s}"
    );
    // Sad path 2: wrong type (string) is also caught.
    let err = lua
        .load("doublez('hi')")
        .exec()
        .expect_err("string arg must be rejected");
    assert!(err.to_string().contains("test.double"));
}

/// A short-arg call must be rejected by wrap with a message naming
/// the missing index. If wrap lets it through, mlua's converter
/// raises Err mid-Rust and longjmps through Rust frames, which
/// process-aborts on Windows MSVC.
#[test]
fn wrap_rejects_short_arg_call_at_missing_index() {
    let lua = Lua::new();
    install_wrap_helper(&lua).unwrap();
    let raw = lua
        .create_function(|_, _a: (LuaString, f32, f32, f32, f32, i32, f32)| Ok(()))
        .unwrap();
    let wrapped = wrap(
        &lua,
        raw,
        "test.text_ex",
        &[
            "string", "number", "number", "number", "number", "number", "number",
        ],
    )
    .unwrap();
    lua.globals().set("text_ex", wrapped).unwrap();
    lua.load("text_ex('hi', 0, 0, 1, 0, 1, 1)").exec().unwrap();
    let err = lua
        .load("text_ex('hi', 0, 0, 1, 0, 1)")
        .exec()
        .expect_err("short-arg call must be rejected by wrap");
    let s = err.to_string();
    assert!(
        s.contains("test.text_ex") && s.contains("argument #7") && s.contains("number expected"),
        "expected wrap-style short-arg rejection, got: {s}"
    );
}

#[test]
fn lua_string_param_accepts_non_utf8_without_error() {
    // Regression: `string.char(127+)` passed to a Rust callback used
    // to fail mlua's `FromLua for String` conversion (invalid UTF-8),
    // and that Err propagated back through the C trampoline via
    // longjmp. On Windows MSVC the longjmp can't cross Rust frames
    // and the process aborts with "panic in a function that cannot
    // unwind". Accepting `LuaString` + `to_string_lossy` keeps the
    // conversion infallible, so the call returns Ok with U+FFFD
    // replacement chars instead.
    let lua = Lua::new();
    lua.globals()
        .set(
            "echo_len",
            lua.create_function(|_, s: LuaString| {
                let s = s.to_string_lossy();
                Ok(s.chars().count())
            })
            .unwrap(),
        )
        .unwrap();
    for code_point in [127u32, 128, 200, 255] {
        let code = format!("return echo_len(string.char({code_point}))");
        let len: usize = lua
            .load(&code)
            .eval()
            .unwrap_or_else(|e| panic!("string.char({code_point}) failed: {e}"));
        assert_eq!(
            len, 1,
            "every byte should produce exactly one char (replacement char counts as one)"
        );
    }
}

#[test]
fn wrap_with_any_skips_validation() {
    // The "any" placeholder lets a callback opt out of Lua-side type
    // checking for an arg whose conversion is best handled by mlua
    // (e.g. Option<String>, LuaValue serialization).
    let lua = Lua::new();
    install_wrap_helper(&lua).unwrap();
    let raw = lua
        .create_function(|_, _v: LuaValue| Ok(true))
        .expect("raw callback");
    let wrapped = wrap(&lua, raw, "test.any", &["any"]).expect("wrap");
    lua.globals().set("any_ok", wrapped).unwrap();
    let result: bool = lua.load("return any_ok(nil)").eval().unwrap();
    assert!(result);
    let result: bool = lua.load("return any_ok({1, 2, 3})").eval().unwrap();
    assert!(result);
}

#[test]
fn wrap_any_trailing_tags_accept_short_calls() {
    // The gfx.shader_uniform / gfx.sprite_shader_uniform shape: a 3-arity
    // wrap whose tags are all `any` (the 3-arg (pass, name, value) form is
    // optional), called with the 2-arg (name, value) form. The lua55
    // generated chunk never validates an `any` position, so the short call
    // reaches the raw closure and mlua's Option conversion fills the
    // missing slot with None. The luajit shared helper used to check the
    // count BEFORE skipping `any` tags and rejected exactly this call
    // ("bad argument #3 ... got nil") — the android probe's shader rows
    // were the first symptom (v3.0.0 regression, lua55 green / luajit
    // red). This test locks both shapes to the same behavior: a call
    // whose missing positions are all `any` is legal on every flavor.
    let lua = Lua::new();
    install_wrap_helper(&lua).unwrap();
    let raw = lua
        .create_function(|_, (a, b, c): (LuaValue, LuaValue, Option<LuaValue>)| {
            // Mirror the binding: the 2-arg form must land with c == None.
            Ok(format!(
                "{:?}|{:?}|{:?}",
                a.as_string().map(|s| s.to_string_lossy().to_string()),
                b,
                c.is_none()
            ))
        })
        .unwrap();
    let wrapped = wrap(&lua, raw, "test.uniform", &["any", "any", "any"]).unwrap();
    lua.globals().set("uniform", wrapped).unwrap();
    // The exact 2-arg call the probe and every game make.
    let got: String = lua
        .load("return uniform('u_time', 0.5)")
        .eval()
        .expect("a 2-arg call against a 3-any wrap must pass the validator");
    assert!(got.contains("u_time") && got.contains("true"), "got: {got}");
    // Even a zero-arg call passes (every position `any`): mlua turns all
    // three slots into None/nil.
    let got: String = lua.load("return uniform()").eval().unwrap();
    assert!(got.contains("true"), "got: {got}");
    // And the single-`any` clear form (gfx.shader_set(nil)) stays legal.
    let raw1 = lua
        .create_function(|_, v: Option<LuaString>| Ok(v.is_none()))
        .unwrap();
    let wrapped1 = wrap(&lua, raw1, "test.set", &["any"]).unwrap();
    lua.globals().set("setnil", wrapped1).unwrap();
    let got: bool = lua.load("return setnil(nil)").eval().unwrap();
    assert!(got);
}

#[test]
fn wrap_short_call_still_names_missing_nonany_index() {
    // The reorder's flip side: the `any` skip must not swallow the
    // short-arg guarantee for typed positions. A missing non-`any` arg
    // still errors with the index named — the contract
    // wrap_rejects_short_arg_call_at_missing_index locks from the other
    // side (here: the missing arg sits behind an `any`).
    let lua = Lua::new();
    install_wrap_helper(&lua).unwrap();
    let raw = lua
        .create_function(|_, _a: (LuaString, f32, f32)| Ok(()))
        .unwrap();
    let wrapped = wrap(&lua, raw, "test.mixed", &["any", "number", "number"]).unwrap();
    lua.globals().set("mixed", wrapped).unwrap();
    let err = lua
        .load("mixed('hi', 1)")
        .exec()
        .expect_err("missing #3 must be rejected");
    let s = err.to_string();
    assert!(
        s.contains("test.mixed") && s.contains("argument #3") && s.contains("number expected"),
        "expected the named-index short-arg rejection, got: {s}"
    );
}

#[test]
fn wrap_tags_cover_required_args_only_trailing_option_passes() {
    // The gfx.target_new / gfx.target_draw shape: a raw closure whose
    // trailing slot is an mlua Option (opts table / alpha), with tags that
    // cover only the REQUIRED prefix. The 3-arg call must pass the
    // validator on both flavors and land with the Option filled as None.
    // Both bindings used to carry a concrete tag for the optional slot,
    // which made it mandatory: every opts-less target_new died with
    // "bad argument #4 (table expected, got nil)" (the render_target
    // example, both flavors). Locks the wrap contract: tags.len() is the
    // REQUIRED arity; trailing Options ride the validator's trailing `...`.
    let lua = Lua::new();
    install_wrap_helper(&lua).unwrap();
    let raw = lua
        .create_function(
            |_, (a, b, c, opts): (LuaString, f32, f32, Option<LuaTable>)| {
                Ok(format!(
                    "{}|{}|{}|{}",
                    a.to_string_lossy(),
                    b,
                    c,
                    opts.is_none()
                ))
            },
        )
        .unwrap();
    let wrapped = wrap(
        &lua,
        raw,
        "test.target_new",
        &["string", "number", "number"],
    )
    .unwrap();
    lua.globals().set("tnew", wrapped).unwrap();
    let got: String = lua
        .load("return tnew('minimap', 64, 64)")
        .eval()
        .expect("the 3-arg form against a 3-tag/4-tuple wrap must pass");
    assert!(
        got.contains("minimap") && got.contains("true"),
        "got: {got}"
    );
    // The 4-arg form still validates its typed prefix.
    let got: String = lua
        .load("return tnew('soft', 64, 64, { filter = 'linear' })")
        .eval()
        .unwrap();
    assert!(got.contains("false"), "got: {got}");
    // And a bad REQUIRED arg still errors with the index named.
    let err = lua
        .load("tnew('x', 'not-a-number', 64)")
        .exec()
        .expect_err("bad #2 must be rejected");
    let s = err.to_string();
    assert!(
        s.contains("argument #2") && s.contains("number expected"),
        "expected the named-index type rejection, got: {s}"
    );
}
