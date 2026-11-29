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
        s.contains("test.text_ex")
            && s.contains("argument #7")
            && s.contains("number expected"),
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