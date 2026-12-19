//! core/persistence/save/tests.rs (v2.1)
//!
//! JSON round-trips (nested, arrays), the shape-validator rejection paths,
//! parse-error surfacing, game_id validation, and the slot contract
//! (charset rule + file/key derivation). The disk functions stay
//! IO-free in tests: `save_dir` resolves the developer's real data dir,
//! so round-trips run through the example + android probe instead of
//! writing there.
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
fn validate_slot_accepts_the_documented_charset() {
    assert!(validate_slot("").is_ok(), "empty = the slotless base save");
    assert!(validate_slot("autosave").is_ok());
    assert!(validate_slot("slot-1").is_ok());
    assert!(validate_slot("slot_1").is_ok());
    assert!(validate_slot("a").is_ok());
    assert!(
        validate_slot(&"a".repeat(32)).is_ok(),
        "32 chars is the cap"
    );
}

#[test]
fn validate_slot_rejects_bad_inputs() {
    // Uppercase: keeps `save-<slot>.json` unambiguous against the base
    // `save.json` on case-insensitive filesystems.
    assert!(validate_slot("Autosave").is_err());
    assert!(validate_slot("slot 1").is_err(), "no spaces");
    assert!(validate_slot("../escape").is_err(), "no traversal");
    assert!(validate_slot("slot.json").is_err(), "no dots");
    assert!(validate_slot(&"a".repeat(33)).is_err(), "over the cap");
    assert!(validate_slot("").is_ok(), "empty stays legal (base save)");
}

#[test]
fn slot_files_derive_from_the_suffix() {
    // Path derivation, no IO: save_path only joins names under the
    // resolved dir.
    let game_id =
        crate::core::persistence::game_id::GameId::try_from_explicit("com.usagiengine.slottest")
            .expect("test game_id");
    let base = save_path(&game_id, None).unwrap();
    assert_eq!(base.file_name().unwrap().to_string_lossy(), "save.json");
    let slot = save_path(&game_id, Some("autosave")).unwrap();
    assert_eq!(
        slot.file_name().unwrap().to_string_lossy(),
        "save-autosave.json"
    );
    // Same dir for base and slots, so one scan lists them all.
    assert_eq!(base.parent(), slot.parent());
    // Empty string behaves like None (the API surface normalizes it).
    let empty = save_path(&game_id, Some("")).unwrap();
    assert_eq!(empty.file_name().unwrap().to_string_lossy(), "save.json");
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
