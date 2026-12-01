//! core/persistence/save/tests.rs (v2.0)
//!
//! JSON round-trips (nested, arrays), the shape-validator rejection paths,
//! parse-error surfacing, and game_id validation. 10 tests, moved verbatim
//! from the inline module.
use super::*;
use mlua::Lua;

#[test]
fn roundtrips_simple_table() {
    let lua = Lua::new();
    let t: mlua::Table = lua
        .load(r#"return { score = 200, name = "brett", alive = true }"#)
        .eval()
        .unwrap();
    let json = lua_to_json(&lua, Value::Table(t)).unwrap();
    let v = json_to_lua(&lua, &json).unwrap();
    let back = match v {
        Value::Table(t) => t,
        other => panic!("expected table, got {other:?}"),
    };
    assert_eq!(back.get::<i64>("score").unwrap(), 200);
    assert_eq!(back.get::<String>("name").unwrap(), "brett");
    assert!(back.get::<bool>("alive").unwrap());
}

#[test]
fn roundtrips_nested_table() {
    let lua = Lua::new();
    let t: mlua::Table = lua
        .load(
            r#"return {
                settings = { volume = 0.7, fullscreen = false },
                run = { score = 12, level = 3 },
            }"#,
        )
        .eval()
        .unwrap();
    let json = lua_to_json(&lua, Value::Table(t)).unwrap();
    let v = json_to_lua(&lua, &json).unwrap();
    let Value::Table(back) = v else { panic!() };
    let settings: mlua::Table = back.get("settings").unwrap();
    assert!((settings.get::<f64>("volume").unwrap() - 0.7).abs() < 1e-9);
    assert!(!settings.get::<bool>("fullscreen").unwrap());
}

#[test]
fn roundtrips_array_table() {
    let lua = Lua::new();
    let t: mlua::Table = lua.load(r#"return {10, 20, 30}"#).eval().unwrap();
    let json = lua_to_json(&lua, Value::Table(t)).unwrap();
    // 1..n integer keys should serialize as a JSON array, not an object.
    assert!(json.contains('['), "expected array, got: {json}");
    let Value::Table(back) = json_to_lua(&lua, &json).unwrap() else {
        panic!()
    };
    assert_eq!(back.get::<i64>(1).unwrap(), 10);
    assert_eq!(back.get::<i64>(3).unwrap(), 30);
}

#[test]
fn rejects_sparse_integer_keys() {
    // {[6]=1, [7]=2} used to surface as "invalid type: integer `6`,
    // expected a string key"; now we catch it up front with a
    // pointer at the workaround.
    let lua = Lua::new();
    let t: mlua::Table = lua.load(r#"return {[6]=1, [7]=2}"#).eval().unwrap();
    let err = lua_to_json(&lua, Value::Table(t)).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("1..n") && msg.contains("tostring"),
        "expected workaround hint, got: {msg}"
    );
}

#[test]
fn rejects_array_with_gap_instead_of_silently_truncating() {
    // {[1]=x, [3]=z} used to serialize as `[x]` (mlua stops at the
    // Lua "border" — silent data loss). Now it errors so the dev
    // sees the problem before shipping.
    let lua = Lua::new();
    let t: mlua::Table = lua.load(r#"return {[1]="x", [3]="z"}"#).eval().unwrap();
    let err = lua_to_json(&lua, Value::Table(t)).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("1..n"),
        "expected dense-array hint, got: {msg}"
    );
}

#[test]
fn rejects_mixed_string_and_integer_keys() {
    let lua = Lua::new();
    let t: mlua::Table = lua.load(r#"return {a=1, [1]="x"}"#).eval().unwrap();
    let err = lua_to_json(&lua, Value::Table(t)).unwrap_err();
    let msg = err.to_string();
    assert!(
        msg.contains("mixes string and integer"),
        "expected mixed-keys hint, got: {msg}"
    );
}

#[test]
fn rejects_sparse_keys_in_nested_table() {
    let lua = Lua::new();
    let t: mlua::Table = lua
        .load(r#"return { settings = { [6]=1, [7]=2 } }"#)
        .eval()
        .unwrap();
    let err = lua_to_json(&lua, Value::Table(t)).unwrap_err();
    assert!(err.to_string().contains("1..n"));
}

#[test]
fn rejects_function_values() {
    let lua = Lua::new();
    let t: mlua::Table = lua
        .load(r#"return { fn = function() return 1 end }"#)
        .eval()
        .unwrap();
    let err = lua_to_json(&lua, Value::Table(t)).unwrap_err();
    // Don't pin the exact text; just confirm we got a serialization
    // error rather than panicking or silently dropping the key.
    let msg = err.to_string();
    assert!(
        msg.to_lowercase().contains("function") || msg.to_lowercase().contains("serialize"),
        "unexpected error: {msg}"
    );
}

#[test]
fn parse_error_surfaces_as_lua_error() {
    let lua = Lua::new();
    let err = json_to_lua(&lua, "{not valid json").unwrap_err();
    assert!(err.to_string().to_lowercase().contains("load"));
}

#[test]
fn validate_game_id_rejects_bad_inputs() {
    assert!(validate_game_id("").is_err());
    assert!(validate_game_id("foo/bar").is_err());
    assert!(validate_game_id("..").is_err());
    assert!(validate_game_id("foo\\bar").is_err());
    assert!(validate_game_id("com..foo").is_err()); // consecutive dots
    // The reverse-DNS convention should pass cleanly. Single dots
    // are fine, only the parent-dir traversal pattern is rejected.
    assert!(validate_game_id("com.brettmakesgames.snake").is_ok());
    assert!(validate_game_id("brett_snake").is_ok());
    assert!(validate_game_id("Snake-2026").is_ok());
}
