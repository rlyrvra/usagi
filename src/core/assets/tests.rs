//! core/assets/tests.rs (v2.1)
//!
//! Script loading, the require searcher contract, and library volume state.
//! Audio/GPU paths need a device, so only the headless halves are covered.
//! 16 tests.
//!
//! `every_example_script_parses` asserts `examples/` exists relative to cwd:
//! run `cargo test` from the repo root.

use super::*;
use crate::core::preprocess::preprocess;
use crate::core::vfs::{FsBacked, VirtualFs};
use mlua::prelude::*;
use std::fs;
use std::rc::Rc;
use tempfile::TempDir;

#[test]
fn load_script_executes_and_sets_globals() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("t.lua");
    fs::write(&path, "x = 42\nfunction _init() y = 99 end").unwrap();
    let vfs = FsBacked::from_script_path(&path);
    load_script(&lua, &vfs).unwrap();
    let x: i32 = lua.globals().get("x").unwrap();
    assert_eq!(x, 42);
    let init: LuaFunction = lua.globals().get("_init").unwrap();
    init.call::<()>(()).unwrap();
    let y: i32 = lua.globals().get("y").unwrap();
    assert_eq!(y, 99);
}

#[test]
fn load_script_applies_compound_op_preprocessor() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("ops.lua");
    fs::write(&path, "x = 0\nx += 1\nx += 2\ny = 10\ny *= 3\n").unwrap();
    let vfs = FsBacked::from_script_path(&path);
    load_script(&lua, &vfs).unwrap();
    assert_eq!(lua.globals().get::<i32>("x").unwrap(), 3);
    assert_eq!(lua.globals().get::<i32>("y").unwrap(), 30);
}

#[test]
fn require_loader_applies_compound_op_preprocessor() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(
        root.join("main.lua"),
        "local m = require 'mod'; result = m.go()",
    )
    .unwrap();
    fs::write(
        root.join("mod.lua"),
        "local M = {}\nfunction M.go()\n  local n = 5\n  n += 7\n  return n\nend\nreturn M\n",
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    assert_eq!(lua.globals().get::<i32>("result").unwrap(), 12);
}

/// Locks the searcher-side pre-compile in place. Returning the loader as a
/// Rust callback let a syntax error re-raise via `lua_error` across Rust
/// frames, which aborts on Windows MSVC. Passes on Mac/Linux either way, so
/// this test is the contract, not a platform-specific repro.
#[test]
fn require_with_syntax_error_in_module_returns_err_not_panic() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), "require 'broken'").unwrap();
    fs::write(root.join("broken.lua"), "local x = }").unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    let err = load_script(&lua, vfs.as_ref())
        .expect_err("syntax error in required module must propagate as Err");
    let s = err.to_string();
    assert!(
        s.contains("broken"),
        "expected error to mention the failing module, got: {s}"
    );
}

#[test]
fn load_script_returns_err_on_syntax_error() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let path = dir.path().join("broken.lua");
    fs::write(&path, "function _update(dt)").unwrap();
    let vfs = FsBacked::from_script_path(&path);
    assert!(load_script(&lua, &vfs).is_err());
}

#[test]
fn load_script_returns_err_on_missing_file() {
    let lua = Lua::new();
    let vfs = FsBacked::from_script_path(std::path::Path::new("/does/not/exist.lua"));
    assert!(load_script(&lua, &vfs).is_err());
}

#[test]
fn every_example_script_parses() {
    let lua = Lua::new();
    let examples_dir = std::path::Path::new("examples");
    assert!(
        examples_dir.is_dir(),
        "examples/ missing; test must run from repo root"
    );
    for entry in fs::read_dir(examples_dir).unwrap().flatten() {
        let path = entry.path();
        if path.is_dir() {
            let main = path.join("main.lua");
            if main.is_file() {
                parse_ok(&lua, &main);
            }
        } else if path.extension().and_then(|s| s.to_str()) == Some("lua") {
            parse_ok(&lua, &path);
        }
    }
}

fn parse_ok(lua: &Lua, path: &std::path::Path) {
    let src = fs::read(path).unwrap_or_else(|e| panic!("read {path:?}: {e}"));
    // Examples may use compound operators; mirror the runtime's preprocess.
    let prepared = preprocess(&src);
    lua.load(prepared.as_slice())
        .set_name(path.to_str().unwrap())
        .into_function()
        .unwrap_or_else(|e| panic!("parse {path:?}: {e}"));
}

#[test]
fn require_resolves_module_from_vfs() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(
        root.join("main.lua"),
        "local m = require 'enemies'; result = m.count()",
    )
    .unwrap();
    fs::write(
        root.join("enemies.lua"),
        "local M = {}\nfunction M.count() return 7 end\nreturn M",
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    load_script(&lua, vfs.as_ref()).unwrap();
    assert_eq!(lua.globals().get::<i32>("result").unwrap(), 7);
}

#[test]
fn require_caches_module_across_calls() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), "").unwrap();
    fs::write(
        root.join("counter.lua"),
        "load_count = (load_count or 0) + 1\nreturn { n = load_count }",
    )
    .unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    lua.load("local a = require 'counter'; local b = require 'counter'; same = a == b")
        .exec()
        .unwrap();
    assert!(lua.globals().get::<bool>("same").unwrap());
    assert_eq!(lua.globals().get::<i32>("load_count").unwrap(), 1);
}

#[test]
fn clear_user_modules_drops_vfs_entries_only() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    let root = dir.path();
    fs::write(root.join("main.lua"), "").unwrap();
    fs::write(root.join("data.lua"), "return { v = 1 }").unwrap();
    let vfs: Rc<dyn VirtualFs> = Rc::new(FsBacked::from_script_path(&root.join("main.lua")));
    install_require(&lua, vfs.clone()).unwrap();
    lua.load("require 'data'; require 'string'").exec().unwrap();
    clear_user_modules(&lua, vfs.as_ref()).unwrap();
    let loaded: LuaTable = lua
        .globals()
        .get::<LuaTable>("package")
        .unwrap()
        .get("loaded")
        .unwrap();
    assert!(loaded.get::<LuaValue>("data").unwrap().is_nil());
    assert!(!loaded.get::<LuaValue>("string").unwrap().is_nil());
}

#[test]
fn install_require_preserves_package_preload_searcher() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("main.lua"), "").unwrap();
    let vfs: Rc<dyn VirtualFs> =
        Rc::new(FsBacked::from_script_path(&dir.path().join("main.lua")));
    install_require(&lua, vfs).unwrap();
    lua.load(
        r#"
        package.preload["injected"] = function() return { tag = "preload" } end
        local m = require "injected"
        tag = m.tag
    "#,
    )
    .exec()
    .unwrap();
    assert_eq!(lua.globals().get::<String>("tag").unwrap(), "preload");
}

#[test]
fn require_unknown_module_errors_with_helpful_message() {
    let lua = Lua::new();
    let dir = TempDir::new().unwrap();
    fs::write(dir.path().join("main.lua"), "").unwrap();
    let vfs: Rc<dyn VirtualFs> =
        Rc::new(FsBacked::from_script_path(&dir.path().join("main.lua")));
    install_require(&lua, vfs).unwrap();
    let err = lua
        .load("require 'nope'")
        .exec()
        .expect_err("require of missing module must error");
    assert!(
        err.to_string().contains("nope"),
        "expected module name in error, got: {err}"
    );
}

#[test]
fn sfx_library_default_volume_is_unity() {
    let lib = SfxLibrary::empty();
    assert_eq!(lib.volume, 1.0);
}

#[test]
fn sfx_library_set_volume_clamps_and_stores() {
    let mut lib = SfxLibrary::empty();
    lib.set_volume(0.4);
    assert!((lib.volume - 0.4).abs() < 1e-6);
    lib.set_volume(2.0);
    assert_eq!(lib.volume, 1.0);
    lib.set_volume(-0.5);
    assert_eq!(lib.volume, 0.0);
}

#[test]
fn music_library_default_volume_is_unity() {
    let lib = MusicLibrary::empty();
    assert_eq!(lib.volume, 1.0);
}

#[test]
fn music_library_set_volume_clamps_and_stores() {
    let mut lib = MusicLibrary::empty();
    lib.set_volume(0.6);
    assert!((lib.volume - 0.6).abs() < 1e-6);
    lib.set_volume(2.0);
    assert_eq!(lib.volume, 1.0);
    lib.set_volume(-1.0);
    assert_eq!(lib.volume, 0.0);
}