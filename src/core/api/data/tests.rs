//! core/api/data/tests.rs (v2.1)
//!
//! Top-level `usagi.read_json` must resolve when the chunk runs, so every
//! headless caller registers the data API before `load_script`. Pre-1.0
//! regressions in either path break tools silently. v2.1 adds the writers
//! (docs/0108 E2.2): round trips through the readers, parent-dir creation,
//! overwrite, shape/escape refusals, and the bundle backend's hard no.

use super::*;
use crate::core::api::setup_api;
use crate::core::assets::load_script;
use crate::core::vfs::{Bundle, BundleBacked, FsBacked, VirtualFs};
use std::fs;

#[test]
fn register_data_api_supports_top_level_read_json() {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path();
    fs::create_dir(root.join("data")).unwrap();
    fs::write(root.join("data").join("test.json"), r#"{"word":"bird"}"#).unwrap();
    let script = root.join("main.lua");
    fs::write(
        &script,
        "data = usagi.read_json(\"test.json\")\nfunction _config() return { game_id = \"t.t.t\" } end\n",
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&script));
    register_data_api(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    let data: LuaTable = lua.globals().get("data").unwrap();
    assert_eq!(data.get::<String>("word").unwrap(), "bird");
}

/// A temp project root with a `main.lua` (so `from_script_path` anchors the
/// root) and the data API registered; returns the Lua state plus the root.
fn writer_env() -> (Lua, std::path::PathBuf) {
    let lua = Lua::new();
    setup_api(&lua, false).unwrap();
    let dir = tempfile::TempDir::new().unwrap();
    let root = dir.path().to_path_buf();
    let script = root.join("main.lua");
    fs::write(
        &script,
        "function _config() return { game_id = \"t.t.w\" } end\n",
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&script));
    register_data_api(&lua, vfs).unwrap();
    (lua, root)
}

#[test]
fn write_json_round_trips_through_read_json() {
    let (lua, root) = writer_env();
    lua.load(
        r#"
        local ok = usagi.write_json("round.json",
          { word = "bird", n = 42, arr = { 1, 2, 3 }, nested = { ok = true } })
        assert(ok == true, "write_json must return true")
        local t = usagi.read_json("round.json")
        assert(t.word == "bird", "string lost")
        assert(t.n == 42, "number lost")
        assert(t.arr[3] == 3, "array lost")
        assert(t.nested.ok == true, "nested lost")
        "#,
    )
    .exec()
    .unwrap();
    let bytes = fs::read(root.join("data").join("round.json")).unwrap();
    let s = String::from_utf8(bytes).unwrap();
    assert!(s.contains("\"bird\""), "the file is JSON on disk");
}

#[test]
fn write_text_round_trips_through_read_text() {
    let (lua, root) = writer_env();
    lua.load(
        r#"
        assert(usagi.write_text("notes/intro.txt", "hello\nworld") == true)
        local s = usagi.read_text("notes/intro.txt")
        assert(s == "hello\nworld", "text lost")
        "#,
    )
    .exec()
    .unwrap();
    let bytes = fs::read(root.join("data").join("notes").join("intro.txt")).unwrap();
    assert_eq!(bytes, b"hello\nworld");
}

#[test]
fn write_json_creates_missing_parent_dirs() {
    let (lua, root) = writer_env();
    lua.load(r#"assert(usagi.write_json("a/b/c.json", { deep = true }))"#)
        .exec()
        .unwrap();
    assert!(root.join("data").join("a/b/c.json").is_file());
}

#[test]
fn write_json_overwrites_existing_file() {
    let (lua, _root) = writer_env();
    lua.load(
        r#"
        usagi.write_json("over.json", { v = 1 })
        usagi.write_json("over.json", { v = 2 })
        assert(usagi.read_json("over.json").v == 2, "second write must win")
        "#,
    )
    .exec()
    .unwrap();
}

#[test]
fn write_json_refuses_bad_table_shape() {
    let (lua, _root) = writer_env();
    let err = lua
        .load(r#"usagi.write_json("bad.json", { f = function() end })"#)
        .exec()
        .expect_err("a function value must raise through the shape validator");
    assert!(
        err.to_string().contains("usagi.write_json"),
        "the error names the call site: {err}"
    );
}

#[test]
fn write_json_rejects_path_escapes() {
    let (lua, root) = writer_env();
    for path in ["../evil.json", "/abs.json", "a\\b.json", "a/../b.json", ""] {
        let src = format!("usagi.write_json({path:?}, {{}})");
        let err = lua.load(&src).exec().expect_err("escape must raise");
        assert!(
            err.to_string().contains("write_json"),
            "path {path:?}: the error names the call site: {err}"
        );
    }
    assert!(
        !root.join("evil.json").exists(),
        "no file outside data/ may appear"
    );
}

#[test]
fn write_text_rejects_path_escapes() {
    let (lua, _root) = writer_env();
    let err = lua
        .load(r#"usagi.write_text("../evil.txt", "x")"#)
        .exec()
        .expect_err("escape must raise");
    assert!(err.to_string().contains("write_text"), "{err}");
}

#[test]
fn write_file_refused_on_bundle_backend() {
    let bundle = Bundle::new();
    let vfs = BundleBacked::new(bundle);
    let err = vfs
        .write_file("data/level.json", b"{}")
        .expect_err("bundles are immutable; the default impl refuses");
    assert!(err.contains("not supported"), "{err}");
}
